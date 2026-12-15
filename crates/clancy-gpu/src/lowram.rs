//! Keeping less of what the layer holds for speed on a PC with little
//! memory (`CLANCY_LOW_RAM`).
//!
//! The layer keeps memory it is done with for a while, so that the next ask
//! finds it made: host copies of title memory nothing asked for in the last
//! seconds (`crate::shadow` `let_go_idle`), an empty spare heap of each kind
//! of placed buffers (`crate::heaps`), the compiled pipelines held in the
//! process when there is no folder for them (`crate::pipeline` blobs). On a
//! PC with 16 GB of memory a long session runs close to what Windows lets
//! the processes commit (its memory and the page file): one run ended with
//! an allocation refused and 1.3 GB of commit left of 27 GB. There the mode
//! is on by itself, and those holders keep less:
//! - a host copy with a side in the PC's memory goes after 5 s with nothing
//!   asking for it, not 10 ([`idle_ms`]), and after 2 s while Windows'
//!   commit headroom is under [`TIGHT_HEADROOM`] ([`look`]);
//! - an empty spare heap of placed buffers in the PC's memory (upload,
//!   read-back, shared) goes once it has stayed empty for 5 s, as the card's
//!   spares go when the card is full;
//! - the compiled pipelines held in the process are capped at 256 MB, not
//!   1 GB.
//!
//! With the mode off (more than 16 GiB of memory, `CLANCY_LOW_RAM=0`, or a
//! PC whose memory cannot be asked) nothing changes and nothing is looked
//! at: no commit headroom is asked for.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};

/// The most physical memory, in whole GiB as `crate::pipeline`'s
/// `total_ram_gib` gives it (rounded down), with which the mode is on by
/// itself. A PC sold with 16 GB reports 15 (memory the firmware and the
/// graphics keep).
const SMALL_PC_GIB: u64 = 16;

/// Windows' commit headroom under which, with the mode on, a host copy goes
/// after the shortest wait: the floor under which the drawn pipelines stop
/// being kept as well (`crate::pipeline` make).
const TIGHT_HEADROOM: u64 = 4 << 30;

/// How often the commit headroom is asked for, in milliseconds, with the
/// mode on: the call also counts the system's processes, threads and
/// handles, so not every second.
const LOOK_EVERY_MS: u64 = 5_000;

/// How long a host copy with a side in the PC's memory is kept with nothing
/// asking for it, with the mode on, and while the commit headroom is tight.
const IDLE_MS: u64 = 5_000;
const TIGHT_IDLE_MS: u64 = 2_000;

/// Why the mode is on or off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Why {
    /// `CLANCY_LOW_RAM=1`.
    AskedOn,
    /// `CLANCY_LOW_RAM=0`.
    AskedOff,
    /// Unset: the PC has [`SMALL_PC_GIB`] or less.
    SmallPc,
    /// Unset: the PC has more.
    LargePc,
    /// Unset: the PC's memory could not be asked; off, as before.
    Unknown,
}

impl Why {
    /// The reason in the start line.
    fn text(self) -> &'static str {
        match self {
            Why::AskedOn => "asked (CLANCY_LOW_RAM=1)",
            Why::AskedOff => "asked off (CLANCY_LOW_RAM=0)",
            Why::SmallPc => "16 GiB of physical memory or less",
            Why::LargePc => "more than 16 GiB of physical memory",
            Why::Unknown => "the physical memory could not be read",
        }
    }
}

/// The mode for `CLANCY_LOW_RAM`'s value (`asked`) and the PC's physical
/// memory in whole GiB (`ram_gib`): `1` (also `on`, `true`, `yes`) on, `0`
/// (also `off`, `false`, `no`) off; unset, empty, `auto` or anything else
/// by the memory.
fn decide(asked: Option<&str>, ram_gib: Option<u64>) -> (bool, Why) {
    let asked = asked.map(|v| v.trim().to_ascii_lowercase());
    match asked.as_deref() {
        Some("1" | "on" | "true" | "yes") => (true, Why::AskedOn),
        Some("0" | "off" | "false" | "no") => (false, Why::AskedOff),
        _ => match ram_gib {
            Some(gib) if gib <= SMALL_PC_GIB => (true, Why::SmallPc),
            Some(_) => (false, Why::LargePc),
            None => (false, Why::Unknown),
        },
    }
}

/// Whether the mode is on: decided once, and said in the log (at the host
/// device's making, `crate::host`, or at the first holder that asks).
pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let asked = std::env::var("CLANCY_LOW_RAM").ok();
        let ram_gib = crate::pipeline::total_ram_gib();
        let (on, why) = decide(asked.as_deref(), ram_gib);
        tracing::info!(
            on,
            why = why.text(),
            ram_gib = ?ram_gib,
            "memory: low-RAM mode (CLANCY_LOW_RAM; on: idle host copies of title memory, spare heaps in the PC's \
             memory and pipelines held in the process are kept shorter or fewer)"
        );
        on
    })
}

/// Whether, with the mode on, Windows' commit headroom was under
/// [`TIGHT_HEADROOM`] at the last look; when that look was (ms of
/// `crate::host::now_ms`, 0: never); whether a tight look was said.
static TIGHT: AtomicBool = AtomicBool::new(false);
static LOOKED: AtomicU64 = AtomicU64::new(0);
static TIGHT_SAID: AtomicBool = AtomicBool::new(false);

/// Whether a look `headroom` (bytes; `None`: not to be had) finds the
/// commit headroom tight, the mode `on` or not.
fn tight_for(on: bool, headroom: Option<u64>) -> bool {
    on && headroom.is_some_and(|h| h < TIGHT_HEADROOM)
}

/// From the host's sweep, once a second, before the holders are swept:
/// with the mode on, asks Windows for the commit headroom every
/// [`LOOK_EVERY_MS`] (`crate::pipeline`'s `SystemCommit`, the check the
/// drawn pipelines' retention uses). Off, nothing is asked.
pub(crate) fn look() {
    if !on() {
        return;
    }
    let now = crate::host::now_ms();
    let last = LOOKED.load(Relaxed);
    if last != 0 && now < last + LOOK_EVERY_MS {
        return;
    }
    if LOOKED.compare_exchange(last, now.max(1), Relaxed, Relaxed).is_err() {
        return;
    }
    let commit = crate::pipeline::SystemCommit::sample();
    let tight = tight_for(true, commit.as_ref().map(|c| c.headroom()));
    let was = TIGHT.swap(tight, Relaxed);
    if tight && !was {
        let headroom_mib = commit.as_ref().map_or(0, |c| c.headroom() >> 20);
        if !TIGHT_SAID.swap(true, Relaxed) {
            tracing::info!(
                headroom_mib,
                floor_mib = TIGHT_HEADROOM >> 20,
                "memory: Windows commit headroom is low (CLANCY_LOW_RAM); idle host copies of title memory let go after 2 s"
            );
        } else {
            tracing::debug!(headroom_mib, "memory: Windows commit headroom is low again (CLANCY_LOW_RAM)");
        }
    }
}

/// How long a host copy with a side in the PC's memory is kept with nothing
/// asking for it, for `ms`, what the PC's free memory gives
/// (`crate::host::ram_idle_ms`): at most [`IDLE_MS`] with the mode on, at
/// most [`TIGHT_IDLE_MS`] while the commit headroom is `tight`; `ms` with
/// the mode off.
fn idle_ms_for(ms: u64, on: bool, tight: bool) -> u64 {
    match (on, tight) {
        (false, _) => ms,
        (true, false) => ms.min(IDLE_MS),
        (true, true) => ms.min(TIGHT_IDLE_MS),
    }
}

/// [`idle_ms_for`] with the mode and the last look.
pub(crate) fn idle_ms(ms: u64) -> u64 {
    let mode = on();
    idle_ms_for(ms, mode, mode && TIGHT.load(Relaxed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unset_the_mode_follows_the_physical_memory() {
        // A PC sold with 16 GB reports 15 whole GiB.
        assert_eq!(decide(None, Some(15)), (true, Why::SmallPc));
        assert_eq!(decide(None, Some(16)), (true, Why::SmallPc));
        assert_eq!(decide(None, Some(8)), (true, Why::SmallPc));
        assert_eq!(decide(None, Some(17)), (false, Why::LargePc));
        assert_eq!(decide(None, Some(31)), (false, Why::LargePc));
        assert_eq!(decide(None, None), (false, Why::Unknown));
    }

    #[test]
    fn the_switch_wins_over_the_physical_memory() {
        assert_eq!(decide(Some("1"), Some(64)), (true, Why::AskedOn));
        assert_eq!(decide(Some(" on "), None), (true, Why::AskedOn));
        assert_eq!(decide(Some("0"), Some(8)), (false, Why::AskedOff));
        assert_eq!(decide(Some("OFF"), Some(15)), (false, Why::AskedOff));
    }

    #[test]
    fn an_empty_auto_or_unknown_switch_reads_as_unset() {
        for asked in ["", " ", "auto", "maybe", "2"] {
            assert_eq!(decide(Some(asked), Some(15)), (true, Why::SmallPc), "{asked:?}");
            assert_eq!(decide(Some(asked), Some(32)), (false, Why::LargePc), "{asked:?}");
        }
    }

    #[test]
    fn the_commit_headroom_is_tight_only_with_the_mode_on_and_under_the_floor() {
        assert!(tight_for(true, Some(TIGHT_HEADROOM - 1)));
        assert!(tight_for(true, Some(0)));
        assert!(!tight_for(true, Some(TIGHT_HEADROOM)));
        assert!(!tight_for(true, None));
        assert!(!tight_for(false, Some(0)));
    }

    #[test]
    fn with_the_mode_off_the_idle_time_is_as_before() {
        for ms in [2_000, 5_000, 10_000] {
            assert_eq!(idle_ms_for(ms, false, false), ms);
            assert_eq!(idle_ms_for(ms, false, true), ms);
        }
    }

    #[test]
    fn with_the_mode_on_idle_copies_go_sooner_and_sooner_still_when_tight() {
        assert_eq!(idle_ms_for(10_000, true, false), 5_000);
        assert_eq!(idle_ms_for(10_000, true, true), 2_000);
        // What the PC's free memory already shortened stays as short.
        assert_eq!(idle_ms_for(2_000, true, false), 2_000);
        assert_eq!(idle_ms_for(5_000, true, true), 2_000);
    }
}
