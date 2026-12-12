//! Environment-variable feature flags for GPU CPU-overhead optimizations.
//! Every optimization defaults to ON; set `<FLAG>=0` or `<FLAG>=off` to
//! disable it for A/B testing without rebuilding.

use std::sync::OnceLock;

#[inline]
pub(crate) fn env_bool(cell: &OnceLock<bool>, var: &str, label: &str) -> bool {
    *cell.get_or_init(|| {
        let on = std::env::var_os(var)
            .is_none_or(|v| v != "0" && !v.eq_ignore_ascii_case("off"));
        tracing::info!(on, "perf: {label} ({var})");
        on
    })
}

#[inline]
pub(crate) fn fast_heap_tables() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_bool(&ON, "LARP_FAST_HEAP_TABLES", "fast heap table cache")
}

/// Upstream's sendprep (larp #3326): a large submission sent ahead goes as
/// closed groups, so the card starts on the first while the next is
/// prepared. On unless `LARP_SENDPREP=0`; read once.
#[inline]
pub(crate) fn sendprep() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var_os("LARP_SENDPREP").is_none_or(|v| v != "0" && !v.eq_ignore_ascii_case("off"));
        tracing::info!(on, "perf: large submissions sent as closed groups (LARP_SENDPREP)");
        on
    })
}

/// `LARP_STAGING_CARD`: arenas of upload memory ([`crate::staging`], 16 MiB
/// each) made in the card's memory the CPU maps through a large BAR (heap
/// type GPU_UPLOAD) instead of the PC's, at most this many: the copies out of
/// them (the fed heap's, about 1,250 a frame, and the buffer objects') then
/// read the card's memory, not the bus. `1` or `on` is 8; `0` or unset off,
/// or where the host has no such heaps. Read once.
pub(crate) fn staging_card_arenas() -> usize {
    static N: OnceLock<usize> = OnceLock::new();
    *N.get_or_init(|| {
        let n = match std::env::var("LARP_STAGING_CARD") {
            Ok(v) if v.eq_ignore_ascii_case("on") => 8,
            Ok(v) => v.trim().parse::<usize>().map(|n| if n == 1 { 8 } else { n.min(64) }).unwrap_or(0),
            Err(_) => 0,
        };
        tracing::info!(arenas = n, "perf: upload arenas in the card's memory through the BAR (LARP_STAGING_CARD)");
        n
    })
}

/// `LARP_COPIES_INLINE=1`: the copies the copy queue takes
/// (`crate::host::Host::copy_send`) go to the graphics queue instead, ahead
/// of the submission that needs them, so the graphics queue never waits for
/// the copy queue (a measured 0.13 ms of idle card a submission, about
/// eight a frame, for some 0.4 MB of copies). Off by default: an
/// experiment. Read once: the queues must not change in a run.
#[inline]
pub(crate) fn copies_inline() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var_os("LARP_COPIES_INLINE").is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("on"));
        tracing::info!(on, "perf: the copy queue's copies on the graphics queue (LARP_COPIES_INLINE)");
        on
    })
}

#[inline]
pub(crate) fn opt_copy_batch() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_bool(&ON, "LARP_OPT_COPY_BATCH", "copy-upload batching & coalescing")
}

#[inline]
pub(crate) fn opt_view_mirror() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_bool(&ON, "LARP_OPT_VIEW_MIRROR", "descriptor view mirror fast path")
}

#[inline]
pub(crate) fn opt_list_reuse() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_bool(&ON, "LARP_OPT_LIST_REUSE", "command-list reset/recycle fast path")
}

#[inline]
pub(crate) fn opt_release_held() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_bool(
        &ON,
        "LARP_OPT_RELEASE_HELD",
        "non-blocking release_held + bounded COM reaper",
    )
}

#[inline]
pub(crate) fn opt_skip_untouched_lists() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_bool(
        &ON,
        "LARP_OPT_SKIP_UNTOUCHED_LISTS",
        "skip submitting untouched title command lists",
    )
}
