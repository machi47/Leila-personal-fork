//! The crowd and traffic options: the parts of the title's own pedestrian and
//! vehicle densities it is asked to keep. `apps/clancy` `hooks::population`
//! detours the title's density getters, which multiply their result by these.

use std::sync::atomic::{AtomicU32, Ordering};

/// The parts asked, as `f32` bits (1.0 until an option says otherwise).
static CROWD: AtomicU32 = AtomicU32::new(0x3F80_0000);
static TRAFFIC: AtomicU32 = AtomicU32::new(0x3F80_0000);

/// A part kept within what the options offer: 0.25 to 1 (none of the title's
/// numbers raised, none taken to nothing).
fn kept(part: f32) -> f32 {
    if part.is_finite() { part.clamp(0.25, 1.0) } else { 1.0 }
}

pub fn set_crowd(part: f32) {
    CROWD.store(kept(part).to_bits(), Ordering::Relaxed);
}

pub fn set_traffic(part: f32) {
    TRAFFIC.store(kept(part).to_bits(), Ordering::Relaxed);
}

/// The part of the title's pedestrians asked for.
pub fn crowd() -> f32 {
    f32::from_bits(CROWD.load(Ordering::Relaxed))
}

/// The part of the title's vehicles asked for.
pub fn traffic() -> f32 {
    f32::from_bits(TRAFFIC.load(Ordering::Relaxed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_stay_within_what_the_options_offer() {
        assert_eq!(kept(0.5), 0.5);
        assert_eq!(kept(0.0), 0.25);
        assert_eq!(kept(3.0), 1.0);
        assert_eq!(kept(f32::NAN), 1.0);
    }
}
