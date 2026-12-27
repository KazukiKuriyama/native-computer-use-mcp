use std::collections::HashMap;
use std::hash::{BuildHasher, RandomState};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::core::DisplayInfo;

pub const FRAME_TTL: Duration = Duration::from_secs(60);
pub const SNAPSHOT_TTL: Duration = Duration::from_secs(60);
pub const MAX_UTF16_UNITS: usize = 4096;
pub const MAX_TREE_NODES: usize = 200;
pub const MAX_TREE_DEPTH: usize = 12;

#[derive(Debug, Clone)]
pub struct CapturedFrame {
    pub display_index: usize,
    pub display: DisplayInfo,
    pub width: u32,
    pub height: u32,
    pub captured_at: Instant,
}

impl CapturedFrame {
    pub fn is_fresh(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.captured_at) <= FRAME_TTL
    }

    pub fn map_point(&self, x: i32, y: i32) -> Result<(i32, i32), String> {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return Err("Outside screenshot".to_string());
        }
        let abs_x = self.display.left + (x as i64 * self.display.width as i64 / self.width as i64) as i32;
        let abs_y = self.display.top + (y as i64 * self.display.height as i64 / self.height as i64) as i32;
        Ok((abs_x, abs_y))
    }
}

/// Unpredictable, session-scoped identifier (window IDs, snapshot tokens).
pub fn random_id() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let a = RandomState::new().hash_one(n);
    let b = RandomState::new().hash_one(a ^ nanos);
    format!("{a:016x}{b:016x}")
}

#[derive(Debug, Default)]
pub struct SessionState {
    pub frame: Option<CapturedFrame>,
    /// Latest background capture per window ID, used to map window_mouse coordinates.
    pub window_frames: HashMap<String, CapturedFrame>,
    pub snapshot_token: Option<(String, Instant, usize)>,
    pub windows: HashMap<String, String>,
    pub apps: HashMap<String, String>,
}

impl SessionState {
    pub fn invalidate_frame(&mut self) {
        self.frame = None;
    }

    pub fn invalidate_snapshot(&mut self) {
        self.snapshot_token = None;
    }

    pub fn verify_snapshot(&self, token: &str, element: usize, now: Instant) -> Result<(), String> {
        let Some((current_token, created_at, len)) = &self.snapshot_token else {
            return Err("Read a fresh accessibility tree first.".to_string());
        };
        if current_token != token || now.saturating_duration_since(*created_at) > SNAPSHOT_TTL {
            return Err("Stale accessibility snapshot.".to_string());
        }
        if element >= *len {
            return Err("Unknown element ID.".to_string());
        }
        Ok(())
    }
}

pub fn validate_text_input(text: &str) -> Result<(), String> {
    if text.is_empty() || text.contains('\0') {
        return Err("Expected 1 to 4096 UTF-16 units without NUL".to_string());
    }
    if text.encode_utf16().count() > MAX_UTF16_UNITS {
        return Err("Expected 1 to 4096 UTF-16 units without NUL".to_string());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_coordinates_and_checks_bounds() {
        let frame = CapturedFrame {
            display_index: 1,
            display: DisplayInfo {
                left: 100,
                top: -50,
                width: 3200,
                height: 1800,
            },
            width: 1600,
            height: 900,
            captured_at: Instant::now(),
        };
        assert_eq!(frame.map_point(0, 0).unwrap(), (100, -50));
        assert_eq!(frame.map_point(800, 450).unwrap(), (1700, 850));
        assert!(frame.map_point(-1, 0).is_err());
        assert!(frame.map_point(1600, 0).is_err());
        assert!(frame.map_point(0, 900).is_err());
    }

    #[test]
    fn frame_expires_after_ttl() {
        let now = Instant::now();
        let frame = CapturedFrame {
            display_index: 1,
            display: DisplayInfo {
                left: 0,
                top: 0,
                width: 1920,
                height: 1080,
            },
            width: 1600,
            height: 900,
            captured_at: now,
        };
        assert!(frame.is_fresh(now + Duration::from_secs(60)));
        assert!(!frame.is_fresh(now + Duration::from_secs(61)));
    }

    #[test]
    fn random_ids_are_unique() {
        let a = random_id();
        let b = random_id();
        assert_eq!(a.len(), 32);
        assert_ne!(a, b);
    }

    #[test]
    fn validates_utf16_text() {
        assert!(validate_text_input("こんにちは").is_ok());
        assert!(validate_text_input("").is_err());
        assert!(validate_text_input("a\0b").is_err());
        let too_long = "あ".repeat(MAX_UTF16_UNITS + 1);
        assert!(validate_text_input(&too_long).is_err());
    }

    #[test]
    fn checks_snapshot_token_and_bounds() {
        let mut state = SessionState::default();
        let now = Instant::now();
        assert!(state.verify_snapshot("tok", 0, now).is_err());
        state.snapshot_token = Some(("tok".to_string(), now, 3));
        assert!(state.verify_snapshot("tok", 2, now).is_ok());
        assert!(state.verify_snapshot("tok", 3, now).is_err());
        assert!(state.verify_snapshot("bad", 0, now).is_err());
        assert!(state.verify_snapshot("tok", 0, now + Duration::from_secs(61)).is_err());
    }
}
