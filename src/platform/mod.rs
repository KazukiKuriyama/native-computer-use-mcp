#[cfg(not(windows))]
mod stub;
#[cfg(windows)]
mod windows;

#[cfg(not(windows))]
pub use stub::{create_accessibility, create_desktop, create_indicator};
#[cfg(windows)]
pub use windows::{create_accessibility, create_desktop, create_indicator};
