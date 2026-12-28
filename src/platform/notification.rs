//! Best-effort OS notifications. Never put window titles or user input on the lock screen.
use crate::core::IndicatorBackend;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[cfg(target_os = "macos")]
const PROGRAM: &str = "/usr/bin/osascript";
#[cfg(target_os = "linux")]
const PROGRAM: &str = "/usr/bin/notify-send";

pub fn available() -> bool {
    std::path::Path::new(PROGRAM).is_file()
}

struct Notification {
    enabled: bool,
    last: Option<Instant>,
}

impl IndicatorBackend for Notification {
    fn show(&mut self, _label: &str) {
        if !self.enabled
            || self
                .last
                .is_some_and(|t| t.elapsed() < Duration::from_secs(3))
        {
            return;
        }
        self.last = Some(Instant::now());
        let mut command = Command::new(PROGRAM);
        #[cfg(target_os = "macos")]
        command.args([
            "-e",
            r#"display notification "AI desktop activity" with title "Native Computer Use MCP""#,
        ]);
        #[cfg(target_os = "linux")]
        command.args([
            "-t",
            "3000",
            "Native Computer Use MCP",
            "AI desktop activity",
        ]);
        if let Ok(mut child) = command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            std::thread::spawn(move || {
                for _ in 0..50 {
                    if matches!(child.try_wait(), Ok(Some(_))) {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
                let _ = child.kill();
                let _ = child.wait();
            });
        }
    }

    fn idle(&mut self) {}
}

pub fn create_indicator(enabled: bool) -> Box<dyn IndicatorBackend> {
    Box::new(Notification {
        enabled,
        last: None,
    })
}
