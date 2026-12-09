//! The process's allocator for the layer's own blocks: mimalloc, or the
//! system's heap with `LARP_ALLOC=system`.
//!
//! A sampled CPU trace of a play session (Ryzen 5 5600) put about 2.9% of
//! all CPU time in the Windows heap (`RtlpLowFragHeapAllocFromContext`,
//! `RtlFreeHeap`, `RtlpInsertFreeBlock`, ...) on the game's threads.
//! mimalloc keeps per-thread free lists and takes no lock on the fast
//! path. Not in the diagnostics build, whose counting allocator
//! (`larp-gpu` `copystat.rs`) is the process's.
//!
//! The choice is made once, at the first allocation (before any thread of
//! ours runs), from the environment read without allocating; every block
//! is then freed by the allocator that made it.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};

use mimalloc::MiMalloc;

const UNDECIDED: u8 = 0;
const MI: u8 = 1;
const SYSTEM: u8 = 2;

static CHOICE: AtomicU8 = AtomicU8::new(UNDECIDED);

/// Whether `LARP_ALLOC` is `system` (case ignored), read with the host's
/// call into a buffer on the stack: no allocation.
fn system_asked() -> bool {
    use windows_sys::Win32::System::Environment::GetEnvironmentVariableW;
    const NAME: [u16; 11] = [
        b'L' as u16, b'A' as u16, b'R' as u16, b'P' as u16, b'_' as u16, b'A' as u16, b'L' as u16, b'L' as u16,
        b'O' as u16, b'C' as u16, 0,
    ];
    let mut value = [0u16; 16];
    // SAFETY: a NUL-terminated name and a buffer of the length given.
    let len = unsafe { GetEnvironmentVariableW(NAME.as_ptr(), value.as_mut_ptr(), value.len() as u32) } as usize;
    is_system(value.get(..len).unwrap_or(&[]))
}

/// Whether `value` (UTF-16) reads `system`, case and surrounding spaces ignored.
fn is_system(value: &[u16]) -> bool {
    let mut start = 0;
    let mut end = value.len();
    while start < end && value[start] == u16::from(b' ') {
        start += 1;
    }
    while end > start && value[end - 1] == u16::from(b' ') {
        end -= 1;
    }
    let word = &value[start..end];
    word.len() == 6 && word.iter().zip(b"system").all(|(&c, &w)| c < 128 && (c as u8).eq_ignore_ascii_case(&w))
}

#[inline]
fn choice() -> u8 {
    match CHOICE.load(Relaxed) {
        UNDECIDED => {
            let chosen = if system_asked() { SYSTEM } else { MI };
            // The first allocation runs on the main thread before any
            // other: a race could only store the same value.
            CHOICE.store(chosen, Relaxed);
            chosen
        }
        chosen => chosen,
    }
}

/// Which allocator this run uses, for the log.
pub(crate) fn name() -> &'static str {
    if choice() == SYSTEM { "the system's heap (LARP_ALLOC=system)" } else { "mimalloc" }
}

pub(crate) struct Chosen;

// SAFETY: every call goes unchanged to one allocator, the same for the
// whole run.
unsafe impl GlobalAlloc for Chosen {
    #[inline]
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller's contract, passed on.
        unsafe { if choice() == SYSTEM { System.alloc(layout) } else { MiMalloc.alloc(layout) } }
    }

    #[inline]
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller's contract, passed on.
        unsafe { if choice() == SYSTEM { System.alloc_zeroed(layout) } else { MiMalloc.alloc_zeroed(layout) } }
    }

    #[inline]
    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        // SAFETY: the caller's contract, passed on; `at` came from this allocator.
        unsafe { if choice() == SYSTEM { System.dealloc(at, layout) } else { MiMalloc.dealloc(at, layout) } }
    }

    #[inline]
    unsafe fn realloc(&self, at: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        // SAFETY: the caller's contract, passed on; `at` came from this allocator.
        unsafe { if choice() == SYSTEM { System.realloc(at, layout, size) } else { MiMalloc.realloc(at, layout, size) } }
    }
}

#[cfg(test)]
mod tests {
    use super::is_system;

    fn w(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    #[test]
    fn reads_system() {
        assert!(is_system(&w("system")));
        assert!(is_system(&w(" SYSTEM ")));
        assert!(!is_system(&w("")));
        assert!(!is_system(&w("mimalloc")));
        assert!(!is_system(&w("systems")));
    }
}
