use std::collections::HashMap;
use std::thread;

use serde_json::{Value, json};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED, CoCreateInstance,
    CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationInvokePattern,
    IUIAutomationRangeValuePattern, IUIAutomationSelectionItemPattern, IUIAutomationTogglePattern,
    IUIAutomationTreeWalker, IUIAutomationValuePattern, TreeScope_Children, UIA_InvokePatternId,
    UIA_RangeValuePatternId, UIA_SelectionItemPatternId, UIA_TogglePatternId, UIA_ValuePatternId,
};
use windows::Win32::UI::Shell::{
    BHID_EnumItems, IEnumShellItems, IShellItem, SHCreateItemFromParsingName, SIGDN,
    SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING, ShellExecuteW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{BSTR, HSTRING, PCWSTR, w};

use super::desktop::activate_window;
use crate::core::state::{MAX_TREE_DEPTH, MAX_TREE_NODES, random_id};
use crate::core::{AccessibilityBackend, AppInfo, TreeNode, WindowInfo};

struct NodeRef {
    element: IUIAutomationElement,
    protected: bool,
    actions: Vec<String>,
}

pub struct WindowsAccessibility {
    automation: IUIAutomation,
    walker: IUIAutomationTreeWalker,
    windows: HashMap<String, IUIAutomationElement>,
    refs: Vec<NodeRef>,
}

impl WindowsAccessibility {
    pub fn new() -> Result<Self, String> {
        unsafe {
            // S_FALSE / RPC_E_CHANGED_MODE are acceptable: COM is usable either way.
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let automation: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
                .map_err(|e| format!("UI Automation is unavailable: {e}"))?;
            let walker = automation
                .ControlViewWalker()
                .map_err(|e| format!("UI Automation walker is unavailable: {e}"))?;
            Ok(Self {
                automation,
                walker,
                windows: HashMap::new(),
                refs: Vec::new(),
            })
        }
    }

    fn list_windows(&self) -> Result<Vec<(IUIAutomationElement, String)>, String> {
        unsafe {
            let root = self
                .automation
                .GetRootElement()
                .map_err(|e| format!("UI Automation root unavailable: {e}"))?;
            let condition = self
                .automation
                .CreateTrueCondition()
                .map_err(|e| format!("UI Automation condition failed: {e}"))?;
            let found = root
                .FindAll(TreeScope_Children, &condition)
                .map_err(|e| format!("UI Automation window search failed: {e}"))?;
            let own_pid = std::process::id() as i32;
            let count = found.Length().unwrap_or(0);
            let mut out = Vec::new();
            for i in 0..count {
                let Ok(element) = found.GetElement(i) else { continue };
                let Ok(handle) = element.CurrentNativeWindowHandle() else { continue };
                if handle.0.is_null() {
                    continue;
                }
                if element.CurrentProcessId().unwrap_or(0) == own_pid {
                    continue;
                }
                let title = element.CurrentName().map(|b| String::from_utf16_lossy(&b)).unwrap_or_default();
                out.push((element, title));
            }
            Ok(out)
        }
    }

    fn children(&self, element: &IUIAutomationElement) -> Vec<IUIAutomationElement> {
        let mut out = Vec::new();
        unsafe {
            let mut next = self.walker.GetFirstChildElement(element).ok();
            while let Some(child) = next {
                if out.len() >= MAX_TREE_NODES {
                    break;
                }
                next = self.walker.GetNextSiblingElement(&child).ok();
                out.push(child);
            }
        }
        out
    }
}

fn describe(element: &IUIAutomationElement) -> Result<(String, String, Vec<String>, bool), String> {
    unsafe {
        let control = element
            .CurrentControlType()
            .map_err(|e| format!("Unable to read control: {e}"))?;
        let name = element.CurrentName().map(|b| String::from_utf16_lossy(&b)).unwrap_or_default();
        let protected = element.CurrentIsPassword().map(|b| b.as_bool()).unwrap_or(false);
        let mut actions = Vec::new();
        if element
            .GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
            .is_ok()
        {
            actions.push("invoke".to_string());
        }
        if element
            .GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId)
            .is_ok()
        {
            actions.push("toggle".to_string());
        }
        if element
            .GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId)
            .is_ok()
        {
            actions.push("select".to_string());
        }
        Ok((control_type_name(control.0).to_string(), name, actions, protected))
    }
}

fn control_type_name(id: i32) -> &'static str {
    const NAMES: [&str; 41] = [
        "Button", "Calendar", "CheckBox", "ComboBox", "Edit", "Hyperlink", "Image", "ListItem",
        "List", "Menu", "MenuBar", "MenuItem", "ProgressBar", "RadioButton", "ScrollBar", "Slider",
        "Spinner", "StatusBar", "Tab", "TabItem", "Text", "ToolBar", "ToolTip", "Tree", "TreeItem",
        "Custom", "Group", "Thumb", "DataGrid", "DataItem", "Document", "SplitButton", "Window",
        "Pane", "Header", "HeaderItem", "Table", "TitleBar", "Separator", "SemanticZoom", "AppBar",
    ];
    usize::try_from(id - 50000)
        .ok()
        .and_then(|i| NAMES.get(i).copied())
        .unwrap_or("Unknown")
}

/// Run shell work on a short-lived single-threaded apartment, as the Shell requires.
fn run_sta<T: Send + 'static>(work: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    thread::spawn(move || unsafe {
        let init = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let result = work();
        if init.is_ok() {
            CoUninitialize();
        }
        result
    })
    .join()
    .map_err(|_| "Shell worker thread panicked".to_string())?
}

fn shell_name(item: &IShellItem, kind: SIGDN) -> Option<String> {
    unsafe {
        let raw = item.GetDisplayName(kind).ok()?;
        let text = raw.to_string().ok();
        CoTaskMemFree(Some(raw.0 as *const _));
        text
    }
}

fn installed_apps() -> Result<Vec<(String, String)>, String> {
    run_sta(|| unsafe {
        let folder: IShellItem = SHCreateItemFromParsingName(w!("shell:AppsFolder"), None)
            .map_err(|e| format!("Unable to open the Apps folder: {e}"))?;
        let items: IEnumShellItems = folder
            .BindToHandler(None, &BHID_EnumItems)
            .map_err(|e| format!("Unable to enumerate apps: {e}"))?;
        let mut apps = Vec::new();
        loop {
            let mut batch: [Option<IShellItem>; 1] = [None];
            let mut fetched = 0u32;
            if items.Next(&mut batch, Some(&mut fetched)).is_err() || fetched == 0 {
                break;
            }
            let Some(item) = batch[0].take() else { break };
            let (Some(name), Some(id)) = (
                shell_name(&item, SIGDN_NORMALDISPLAY),
                shell_name(&item, SIGDN_PARENTRELATIVEPARSING),
            ) else {
                continue;
            };
            if !name.is_empty() && !id.is_empty() {
                apps.push((id, name));
            }
        }
        Ok(apps)
    })
}

impl AccessibilityBackend for WindowsAccessibility {
    fn status(&mut self) -> Result<Value, String> {
        Ok(json!({ "api": "UI Automation", "windows": self.list_windows()?.len() }))
    }

    fn windows(&mut self) -> Result<Vec<WindowInfo>, String> {
        let listed = self.list_windows()?;
        self.windows.clear();
        let mut out = Vec::with_capacity(listed.len());
        for (element, title) in listed {
            let id = random_id();
            self.windows.insert(id.clone(), element);
            out.push(WindowInfo { id, title });
        }
        Ok(out)
    }

    fn activate(&mut self, window_id: &str) -> Result<(), String> {
        let element = self
            .windows
            .get(window_id)
            .ok_or_else(|| "Window unavailable. List windows again.".to_string())?;
        let handle = unsafe { element.CurrentNativeWindowHandle() }
            .map_err(|_| "Window unavailable. List windows again.".to_string())?;
        activate_window(HWND(handle.0), "Windows declined the focus change.")
    }

    fn apps(&mut self, query: &str) -> Result<Vec<AppInfo>, String> {
        let needle = query.to_lowercase();
        Ok(installed_apps()?
            .into_iter()
            .filter(|(_, name)| name.to_lowercase().contains(&needle))
            .take(100)
            .map(|(id, name)| AppInfo { id, name })
            .collect())
    }

    fn launch(&mut self, app_id: &str) -> Result<(), String> {
        if app_id.is_empty() || app_id.contains(['\r', '\n', '"', '\0']) {
            return Err("Invalid application identifier.".to_string());
        }
        let target = HSTRING::from(format!("shell:AppsFolder\\{app_id}"));
        run_sta(move || unsafe {
            let result = ShellExecuteW(None, w!("open"), &target, PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
            if result.0 as isize <= 32 {
                return Err("Windows could not launch the application.".to_string());
            }
            Ok(())
        })
    }

    fn tree(&mut self, window_id: &str) -> Result<Vec<TreeNode>, String> {
        self.refs.clear();
        let root = self
            .windows
            .get(window_id)
            .cloned()
            .ok_or_else(|| "Window unavailable. List windows again.".to_string())?;
        let mut nodes = Vec::new();
        let mut refs = Vec::new();
        let mut pending: Vec<(IUIAutomationElement, Option<usize>, usize)> = vec![(root, None, 0)];
        while let Some((element, parent, depth)) = pending.pop() {
            if nodes.len() >= MAX_TREE_NODES {
                break;
            }
            let (role, label, actions, protected) = match describe(&element) {
                Ok(d) => d,
                Err(e) if parent.is_none() => return Err(e),
                Err(_) => continue,
            };
            let index = nodes.len();
            nodes.push(TreeNode {
                id: index,
                parent,
                role,
                name: if protected { String::new() } else { label.chars().take(240).collect() },
                actions: if protected { Vec::new() } else { actions.clone() },
            });
            if depth < MAX_TREE_DEPTH && !protected {
                let children = self.children(&element);
                pending.extend(children.into_iter().rev().map(|c| (c, Some(index), depth + 1)));
            }
            refs.push(NodeRef { element, protected, actions });
        }
        self.refs = refs;
        Ok(nodes)
    }

    fn invoke(&mut self, node_id: usize, action: &str) -> Result<(), String> {
        let node = self.refs.get(node_id).ok_or_else(|| "Unknown element ID.".to_string())?;
        ensure_unprotected(node)?;
        if !node.actions.iter().any(|a| a == action) {
            return Err(format!("Unsupported UI Automation action: {action}"));
        }
        unsafe {
            let result = match action {
                "invoke" => node
                    .element
                    .GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
                    .and_then(|p| p.Invoke()),
                "toggle" => node
                    .element
                    .GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId)
                    .and_then(|p| p.Toggle()),
                "select" => node
                    .element
                    .GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId)
                    .and_then(|p| p.Select()),
                _ => return Err(format!("Unsupported UI Automation action: {action}")),
            };
            result.map_err(|e| format!("UI Automation action failed: {e}"))
        }
    }

    fn set_value(&mut self, node_id: usize, value: &Value) -> Result<(), String> {
        let node = self.refs.get(node_id).ok_or_else(|| "Unknown element ID.".to_string())?;
        ensure_unprotected(node)?;
        unsafe {
            if let Some(number) = value.as_f64().filter(|_| value.is_number()) {
                if let Ok(range) = node
                    .element
                    .GetCurrentPatternAs::<IUIAutomationRangeValuePattern>(UIA_RangeValuePatternId)
                {
                    if range.SetValue(number).is_ok() {
                        return Ok(());
                    }
                }
            }
            let text = match value {
                Value::String(s) => s.clone(),
                other => other.to_string(),
            };
            node.element
                .GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
                .and_then(|p| p.SetValue(&BSTR::from(text)))
                .map_err(|e| format!("This control does not accept a value: {e}"))
        }
    }
}

fn ensure_unprotected(node: &NodeRef) -> Result<(), String> {
    let now_protected = unsafe { node.element.CurrentIsPassword() }
        .map(|b| b.as_bool())
        .unwrap_or(true);
    if node.protected || now_protected {
        return Err("Protected controls cannot be modified.".to_string());
    }
    Ok(())
}
