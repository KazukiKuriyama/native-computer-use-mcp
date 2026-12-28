#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
mod stub;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
pub use linux::{create_accessibility, create_desktop, ensure_idle};
#[cfg(target_os = "macos")]
pub use macos::{create_accessibility, create_desktop, ensure_idle};
#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
pub use stub::{create_accessibility, create_desktop, create_indicator};
#[cfg(windows)]
pub use windows::{create_accessibility, create_desktop, create_indicator};
pub mod helper;

#[cfg(any(target_os = "macos", target_os = "linux"))]
mod notification;
#[cfg(any(target_os = "macos", target_os = "linux"))]
pub use notification::{available as indicator_available, create_indicator};
