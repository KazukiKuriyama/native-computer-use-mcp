use std::env;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

pub struct Recorder {
    ffmpeg: PathBuf,
    directory: PathBuf,
    output: Option<PathBuf>,
    child: Option<Child>,
}

impl Recorder {
    pub fn new(ffmpeg: PathBuf, directory: PathBuf) -> Self {
        Self {
            ffmpeg,
            directory,
            output: None,
            child: None,
        }
    }

    pub fn start(&mut self, consent: bool, fps: i64) -> Result<Value, String> {
        if !consent {
            return Err("Explicit consent is required before recording.".to_string());
        }
        if self.child.is_some() {
            return Err("Stop the previous recording first.".to_string());
        }
        if !(1..=60).contains(&fps) {
            return Err("fps must be an integer between 1 and 60.".to_string());
        }

        let input_args = platform_input_args(fps)?;
        let folder = create_recording_dir(&self.directory)?;
        let output = folder.join("capture.mp4");
        let log_path = folder.join("ffmpeg.log");
        let log_file = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&log_path)
            .map_err(|e| format!("Failed to create ffmpeg.log: {e}"))?;

        let mut cmd = Command::new(&self.ffmpeg);
        cmd.args(["-hide_banner", "-loglevel", "warning", "-n"])
            .args(&input_args)
            .args([
                "-an",
                "-vf",
                "pad=ceil(iw/2)*2:ceil(ih/2)*2",
                "-c:v",
                "libx264",
                "-preset",
                "veryfast",
                "-pix_fmt",
                "yuv420p",
            ])
            .arg(&output)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::from(log_file));

        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                let _ = fs::remove_dir_all(&folder);
                return Err(format!("Failed to start ffmpeg: {e}"));
            }
        };

        thread::sleep(Duration::from_millis(400));
        if let Ok(Some(_)) = child.try_wait() {
            let _ = child.wait();
            return Err("Recorder exited during startup; see ffmpeg.log in the capture folder.".to_string());
        }

        self.output = Some(output.clone());
        self.child = Some(child);
        Ok(json!({ "active": true, "path": output }))
    }

    pub fn status(&mut self) -> Value {
        let mut exit_code: Option<i32> = None;
        let active = match self.child.as_mut() {
            Some(child) => match child.try_wait() {
                Ok(None) => true,
                Ok(Some(status)) => {
                    exit_code = status.code();
                    false
                }
                Err(_) => false,
            },
            None => false,
        };
        json!({
            "active": active,
            "exit_code": exit_code,
            "path": self.output,
        })
    }

    pub fn stop(&mut self) -> Result<Value, String> {
        if self.child.is_none() {
            return Err("There is no active recording.".to_string());
        }
        let code = self.stop_inner();
        let output = self.output.clone();
        if code != Some(0) || output.as_ref().is_none_or(|p| !p.is_file()) {
            return Err("Recording failed; see ffmpeg.log in the capture folder.".to_string());
        }
        Ok(json!({ "active": false, "path": output }))
    }

    fn stop_inner(&mut self) -> Option<i32> {
        let mut child = self.child.take()?;
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(b"q\n");
            let _ = stdin.flush();
        }
        for _ in 0..100 {
            if let Ok(Some(status)) = child.try_wait() {
                return status.code();
            }
            thread::sleep(Duration::from_millis(100));
        }
        let _ = child.kill();
        child.wait().ok().and_then(|s| s.code())
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        if self.child.is_some() {
            let _ = self.stop_inner();
        }
    }
}

fn create_recording_dir(base: &Path) -> Result<PathBuf, String> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let path = base.join(format!("desktop-recording-{}-{nanos}", std::process::id()));
    fs::create_dir(&path).map_err(|e| format!("Failed to create recording folder: {e}"))?;
    Ok(path)
}

fn platform_input_args(fps: i64) -> Result<Vec<String>, String> {
    let fps_str = fps.to_string();
    #[cfg(target_os = "windows")]
    {
        Ok(vec![
            "-f".into(),
            "gdigrab".into(),
            "-framerate".into(),
            fps_str,
            "-i".into(),
            "desktop".into(),
        ])
    }
    #[cfg(target_os = "macos")]
    {
        let device = env::var("DESKTOP_CONTROL_SCREEN_DEVICE").unwrap_or_default();
        if device.is_empty() || !device.bytes().all(|b| b.is_ascii_digit()) {
            return Err("Set DESKTOP_CONTROL_SCREEN_DEVICE to the FFmpeg display device index.".to_string());
        }
        Ok(vec![
            "-f".into(),
            "avfoundation".into(),
            "-framerate".into(),
            fps_str,
            "-i".into(),
            format!("{device}:none"),
        ])
    }
    #[cfg(target_os = "linux")]
    {
        let display = env::var("DISPLAY").unwrap_or_default();
        if display.is_empty() {
            return Err("Recording requires a local X11 DISPLAY.".to_string());
        }
        Ok(vec![
            "-f".into(),
            "x11grab".into(),
            "-framerate".into(),
            fps_str,
            "-i".into(),
            display,
        ])
    }
}

pub fn find_ffmpeg() -> Option<PathBuf> {
    let name = if cfg!(target_os = "windows") {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    };
    let paths = env::var_os("PATH")?;
    for dir in env::split_paths(&paths) {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}
