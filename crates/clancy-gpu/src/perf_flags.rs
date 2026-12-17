//! Environment-variable feature flags for GPU CPU-overhead optimizations.
//! Every optimization defaults to ON; set `<FLAG>=0` or `<FLAG>=off` to
//! disable it for A/B testing without rebuilding.

use std::sync::OnceLock;

#[inline]
pub(crate) fn env_bool(cell: &OnceLock<bool>, var: &str, label: &str) -> bool {
    *cell.get_or_init(|| {
        let on = flag_on(std::env::var_os(var).as_deref());
        tracing::info!(on, "perf: {label} ({var})");
        on
    })
}

/// Whether a flag's value leaves its optimization on: unset, or anything but
/// `0` / `off`. The value is trimmed first: `set CLANCY_OPT_COPY_BATCH=0 ` in a
/// `.cmd` keeps the space, and the switch must still turn the path off.
fn flag_on(value: Option<&std::ffi::OsStr>) -> bool {
    value
        .and_then(|v| v.to_str())
        .map(str::trim)
        .is_none_or(|v| v != "0" && !v.eq_ignore_ascii_case("off"))
}

/// Owned host copies placed together in 16 MiB heaps (`crate::ownedslab`)
/// rather than each committed on its own (`CLANCY_COPY_SLAB`, on by default,
/// `=0` commits each). The heaps keep room for copies to come, so off can
/// leave more of a small card's memory free; a switch to try where the card
/// runs short.
#[inline]
pub(crate) fn copy_slab() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_bool(&ON, "CLANCY_COPY_SLAB", "owned host copies placed together in shared heaps")
}

/// The shadow maps (16-bit depth textures) get no copies to and from their colour twins at the
/// title's barriers into and out of unordered access (`CLANCY_SHADOW_TWINS`, on by default, `=0`
/// copies them): no shader writes them there (`crate::host` `twin_copies_skipped`).
#[inline]
pub(crate) fn shadow_twins_left_out() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_bool(&ON, "CLANCY_SHADOW_TWINS", "no copies between the shadow maps (16-bit depth) and their colour twins")
}

/// An indirect dispatch the host runs in parts goes in as many parts of
/// 65,535 groups in x as the output size needs, up to eight (524,280
/// groups), in place of two (131,070) (`CLANCY_INDIRECT_PARTS`, on by
/// default, `=0` for two; `crate::indirect` `parts`). The title's final gather of indirect light asks 8 groups
/// for each 16x16 tile of its render size: 115,200 at 2560x1440, 154,800
/// at 3440x1440, 259,200 at 3840x2160; the screen probes' trace with Ultra
/// global illumination about twice that (520,355 at 3840x2160). Past two
/// parts the clamp ran 65,535 of them, and the tiles past those kept what
/// they showed before. A number from 2 to 8 gives the parts in place of the
/// output size's.
#[inline]
pub(crate) fn indirect_parts() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_bool(&ON, "CLANCY_INDIRECT_PARTS", "an indirect dispatch in parts: eight parts in place of two")
}

/// The title's threads that record command lists run at least at the
/// priority of its highest job threads (`CLANCY_RECORD_PRIORITY`, on by
/// default, `0` turns it off; `crate::list` `raise_recording_thread`). On the console the
/// title keeps them on cores of their own; here they share the host's
/// cores with the job threads, which the title runs a step higher and
/// which then take the processor from them while a frame's recording
/// waits. Never lowers a priority.
#[inline]
pub(crate) fn record_priority() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_bool(&ON, "CLANCY_RECORD_PRIORITY", "the title's recording threads run as high as its job threads")
}

#[inline]
pub(crate) fn fast_heap_tables() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_bool(&ON, "CLANCY_FAST_HEAP_TABLES", "fast heap table cache")
}

#[inline]
pub(crate) fn opt_copy_batch() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_bool(&ON, "CLANCY_OPT_COPY_BATCH", "copy-upload batching & coalescing")
}

#[inline]
pub(crate) fn opt_view_mirror() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_bool(&ON, "CLANCY_OPT_VIEW_MIRROR", "descriptor view mirror fast path")
}

#[inline]
pub(crate) fn opt_list_reuse() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_bool(&ON, "CLANCY_OPT_LIST_REUSE", "command-list reset/recycle fast path")
}

#[inline]
pub(crate) fn opt_release_held() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_bool(
        &ON,
        "CLANCY_OPT_RELEASE_HELD",
        "non-blocking release_held + bounded COM reaper",
    )
}

/// The title's graphics heap fed straight into card memory the CPU maps
/// (`CLANCY_FED_MAPPED`, on unless `0` / `off`): where the host has
/// CPU-visible card heaps (`GPUUploadHeapSupported`, a large BAR), the fed
/// heap's card buffer lies in one, and an announcement's bytes go from
/// title memory into it at once (`crate::heapfeed`), with no copy on the
/// copy queue and no host queue waiting for one. Elsewhere the copies stay.
/// Measured on an RX 7800 XT, the first two minutes in the world, three
/// runs without and two with, same scene: median the same (29.7-29.95 ms
/// against 29.55-29.77), P95 37.3-39.2 against 36.6 ms, P99 45.7-53.6
/// against 43.3-44.4 ms, frames over 50 ms 15-23 against 14; preparing
/// 2.4 against 1.4 ms a frame; working set 0.4 GB less, card memory
/// 70 MB more; captures the same.
#[inline]
pub(crate) fn fed_mapped() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = flag_on(std::env::var_os("CLANCY_FED_MAPPED").as_deref());
        tracing::info!(on, "perf: the fed graphics heap in card memory the CPU maps (CLANCY_FED_MAPPED)");
        on
    })
}

/// Whether to install the title's native fence wait detour on supported builds.
pub fn opt_fence_wait() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_bool(&ON, "CLANCY_OPT_FENCE_WAIT", "title fence wait")
}

/// Buffer objects' and taken buffers' copies in card memory the CPU maps,
/// written at the title's events (`CLANCY_BUFOBJ_MAPPED`, on unless `0` /
/// `off`; `crate::shadow` `upload_mapped_for`): no upload memory, no copy
/// on the copy queue, no host queue waiting for one. Where the host has no
/// such memory the copies stay. Measured on an RX 7800 XT, the first two
/// minutes in the world (10/12): the card idle behind the copy queue 0.33
/// -> 0.003 ms a frame, preparing 1.65 -> 1.22 ms a frame; at 1280x720 fps
/// 37.70-38.22 against 38.66-39.83, P99 41.6-42.3 against 37.9-39.9; at
/// 2560x1440 median 34.1-34.9 against 33.5-33.6 ms; debug layer clean,
/// captures the same; ~700 MB of card memory.
#[inline]
pub(crate) fn bufobj_mapped() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = flag_on(std::env::var_os("CLANCY_BUFOBJ_MAPPED").as_deref());
        tracing::info!(
            on,
            "perf: buffer objects' and taken buffers' copies in card memory the CPU maps (CLANCY_BUFOBJ_MAPPED)"
        );
        on
    })
}

/// Off by default (`CLANCY_OPT_SKIP_UNTOUCHED_LISTS=1` turns it on): on the
/// standard script on an RX 7800 XT, the first two minutes in the world ran at
/// 39.1 to 40.6 ms a frame with it and 35.5 to 36.4 ms without, in the same
/// scene (6,200 to 6,900 draws a frame); 1.3.2 ran at 36.0 to 38.4 ms there.
#[inline]
pub(crate) fn opt_skip_untouched_lists() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = skip_untouched_asked(std::env::var_os("CLANCY_OPT_SKIP_UNTOUCHED_LISTS").as_deref());
        tracing::info!(on, "perf: skip submitting untouched title command lists (CLANCY_OPT_SKIP_UNTOUCHED_LISTS)");
        on
    })
}

/// `CLANCY_OPT_SKIP_UNTOUCHED_LISTS`: on only with `1` or `on`.
fn skip_untouched_asked(value: Option<&std::ffi::OsStr>) -> bool {
    value.and_then(|v| v.to_str()).map(str::trim).is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("on"))
}

#[cfg(test)]
mod tests {
    #[test]
    fn skipping_untouched_lists_is_off_unless_asked() {
        use super::skip_untouched_asked;
        use std::ffi::OsStr;
        assert!(!skip_untouched_asked(None));
        for v in ["", "0", "off", "yes", "2"] {
            assert!(!skip_untouched_asked(Some(OsStr::new(v))), "{v:?}");
        }
        for v in ["1", " on ", "ON"] {
            assert!(skip_untouched_asked(Some(OsStr::new(v))), "{v:?}");
        }
    }

    use super::flag_on;
    use std::ffi::OsStr;

    #[test]
    fn unset_or_other_values_leave_the_optimization_on() {
        assert!(flag_on(None));
        assert!(flag_on(Some(OsStr::new("1"))));
        assert!(flag_on(Some(OsStr::new("on"))));
        assert!(flag_on(Some(OsStr::new(""))));
    }

    #[test]
    fn zero_or_off_turn_it_off_even_with_spaces() {
        for v in ["0", "off", "OFF", "Off", "0 ", " 0", "off ", "\t0\r\n"] {
            assert!(
                !flag_on(Some(OsStr::new(v))),
                "{v:?} should turn the flag off"
            );
        }
    }
}
