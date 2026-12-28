use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, Command, Stdio};

pub struct Helper {
    child: Child,
    output: BufReader<std::process::ChildStdout>,
    pub portal: bool,
}

impl Helper {
    pub fn start() -> Result<Option<Self>, String> {
        let Some(path) = std::env::var_os("NCU_PLATFORM_PYTHON") else {
            return Ok(None);
        };
        if !std::path::Path::new(&path).is_absolute()
            || !cfg!(any(target_os = "linux", target_os = "macos"))
        {
            return Err(
                "NCU_PLATFORM_PYTHON requires an absolute Python path on macOS or Linux".into(),
            );
        }
        let portal = cfg!(target_os = "linux")
            && (std::env::var_os("WAYLAND_DISPLAY").is_some()
                || std::env::var("XDG_SESSION_TYPE").as_deref() == Ok("wayland"));
        let mut sources = json!({
            "core":include_str!("../../legacy/Sources/accessibility_core.py"),
            "access":if cfg!(target_os="macos"){include_str!("../../legacy/Sources/accessibility_mac.py")}else{include_str!("../../legacy/Sources/accessibility_linux.py")}
        });
        if portal {
            sources["desktop"] = json!(include_str!("../../legacy/Sources/desktop.py"));
            sources["portal"] = json!(include_str!("../../legacy/Sources/wayland_backend.py"));
        }
        let mut child = Command::new(path)
            .args(["-I", "-u", "-c", include_str!("helper.py")])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| e.to_string())?;
        let output = BufReader::new(child.stdout.take().unwrap());
        let mut helper = Self {
            child,
            output,
            portal,
        };
        if helper.exchange(sources)?["ready"] != true {
            return Err("Platform adapter initialization failed".into());
        }
        Ok(Some(helper))
    }

    fn exchange(&mut self, request: Value) -> Result<Value, String> {
        writeln!(self.child.stdin.as_mut().unwrap(), "{request}").map_err(|e| e.to_string())?;
        let mut line = String::new();
        self.output
            .read_line(&mut line)
            .map_err(|e| e.to_string())?;
        serde_json::from_str(&line).map_err(|_| {
            "Platform adapter unavailable. Check Python dependencies and restart.".into()
        })
    }

    pub fn call(&mut self, name: &str, args: &Value) -> Result<Value, String> {
        let reply = self.exchange(json!([name, args]))?;
        if let Some(msg) = reply["error"].as_str() {
            return Err(msg.into());
        }
        reply
            .get("result")
            .cloned()
            .ok_or_else(|| "Missing adapter result".into())
    }
}
impl Drop for Helper {
    fn drop(&mut self) {
        drop(self.child.stdin.take());
        for _ in 0..20 {
            if matches!(self.child.try_wait(), Ok(Some(_))) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
