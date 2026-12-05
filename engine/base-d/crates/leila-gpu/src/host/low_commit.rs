use std::time::{Duration, Instant};

use super::panel::Notice;

const EVERY: Duration = Duration::from_secs(5);
const FLOOR_MB: u64 = 2048;

const LINES: [&str; 4] = [
    "Windows is almost out of memory (commit)",
    "the game may crash, or menus and the map break",
    "make the page file larger (48-64 GB) or",
    "lower texture quality in F1",
];

fn floor() -> u64 {
    static FLOOR: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *FLOOR.get_or_init(|| floor_of(std::env::var("LEILA_LOW_COMMIT_MB").ok().as_deref()))
}

fn floor_of(mb: Option<&str>) -> u64 {
    mb.and_then(|v| v.trim().parse::<u64>().ok()).unwrap_or(FLOOR_MB).saturating_mul(1 << 20)
}

fn low(free_commit: u64, floor: u64) -> bool {
    floor > 0 && free_commit < floor
}

#[derive(Default)]
pub(super) struct Watch {
    last: Option<Instant>,
    said: bool,
    notice: Option<Notice>,
}

impl Watch {
    pub(super) fn due(&mut self) -> Option<&mut Notice> {
        if !self.said {
            let now = Instant::now();
            if self.last.is_none_or(|t| now.duration_since(t) >= EVERY) {
                self.last = Some(now);
                let floor = floor();
                if floor == 0 {
                    self.said = true;
                } else if let Some(f) = crate::memguard::figures_now()
                    && low(f.free_commit, floor)
                {
                    self.said = true;
                    tracing::warn!(
                        free_commit_mb = f.free_commit >> 20,
                        free_physical_mb = f.free_physical >> 20,
                        floor_mb = floor >> 20,
                        "Windows is almost out of commit: allocations may fail and the process end; make the page file larger (LEILA_LOW_COMMIT_MB; 0 off)"
                    );
                    self.notice = Some(Notice::of(&LINES));
                }
            }
        }
        self.notice.as_mut().filter(|n| n.showing())
    }
}

#[cfg(test)]
mod tests {
    use super::{FLOOR_MB, LINES, floor_of, low};

    #[test]
    fn the_floor_is_the_switch_or_the_default() {
        assert_eq!(floor_of(None), FLOOR_MB << 20);
        assert_eq!(floor_of(Some("x")), FLOOR_MB << 20);
        assert_eq!(floor_of(Some(" 512 ")), 512 << 20);
        assert_eq!(floor_of(Some("0")), 0);
    }

    #[test]
    fn under_the_floor_is_low_and_zero_is_off() {
        assert!(low(1 << 30, 2 << 30));
        assert!(!low(3 << 30, 2 << 30));
        assert!(!low(0, 0));
    }

    #[test]
    fn the_lines_fit() {
        assert!(LINES.iter().all(|l| l.len() <= 52));
    }
}
