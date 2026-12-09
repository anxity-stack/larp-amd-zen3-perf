//! Profile-guided optimization, training build only (feature `pgo`, built
//! with `RUSTFLAGS=-Cprofile-generate=...`).
//!
//! The profiler runtime writes its counts when the process exits normally,
//! but larp always ends with `TerminateProcess` (the title's exit, a removed
//! device, a relaunch), which skips that. So a thread writes them every
//! 30 seconds instead and resets them after each write. The file name has
//! `%m`, so each write is merged into the counts already in the file.
//!
//! Only play is kept: a 30-second stretch is written only if every frame
//! report in it drew at least `LARP_PGO_MIN_DRAWS` a frame (3000 by
//! default); loading, menus and the start-up are dropped, so the optimized
//! build is laid out for the frames of play, not for the loading code.
//!
//! The directory is `LARP_PGO_DIR`, else `pgo-raw` next to `larp.exe`.

use std::ffi::CString;
use std::time::Duration;

unsafe extern "C" {
    fn __llvm_profile_set_filename(name: *const std::ffi::c_char);
    fn __llvm_profile_write_file() -> i32;
    fn __llvm_profile_reset_counters();
}

const EVERY: Duration = Duration::from_secs(30);

/// Draws a frame below which a report counts as not play.
fn min_draws() -> u32 {
    std::env::var("LARP_PGO_MIN_DRAWS").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(3000)
}

/// Points the profile at its directory and starts the writer thread.
pub fn start() {
    let dir = std::env::var_os("LARP_PGO_DIR").map(std::path::PathBuf::from).or_else(|| {
        std::env::current_exe().ok().and_then(|exe| exe.parent().map(|bin| bin.join("pgo-raw")))
    });
    let Some(dir) = dir else {
        tracing::warn!("pgo: no directory for the profile (set LARP_PGO_DIR): nothing is written");
        return;
    };
    if let Err(e) = std::fs::create_dir_all(&dir) {
        tracing::warn!(dir = %dir.display(), %e, "pgo: the profile's directory can't be made: nothing is written");
        return;
    }
    let file = dir.join("larp-%m.profraw");
    let Ok(name) = CString::new(file.to_string_lossy().into_owned()) else {
        return;
    };
    // The runtime keeps the pointer: the name lives for the whole run.
    let name: &'static CString = Box::leak(Box::new(name));
    // SAFETY: a NUL-terminated name that is never freed, set before any write.
    unsafe { __llvm_profile_set_filename(name.as_ptr()) };
    let min = min_draws();
    tracing::info!(file = %file.display(), min_draws = min, "pgo: training build, play is written every 30 s");
    let spawned = std::thread::Builder::new().name("larp-pgo".into()).spawn(move || {
        let (mut kept, mut dropped) = (0u32, 0u32);
        loop {
            std::thread::sleep(EVERY);
            match larp_gpu::least_draws() {
                Some(least) if least >= min => {
                    write();
                    kept += 1;
                }
                least => {
                    drop_counts();
                    dropped += 1;
                    tracing::info!(least_draws = least, kept, dropped, "pgo: 30 s that weren't all play: not kept");
                    continue;
                }
            }
            tracing::info!(kept, dropped, "pgo: 30 s of play kept");
        }
    });
    if let Err(e) = spawned {
        tracing::warn!(%e, "pgo: writer thread not started: nothing is written");
    }
}

/// Forgets the counts so far.
fn drop_counts() {
    // SAFETY: the profiler runtime's own entry point (see `write`).
    unsafe { __llvm_profile_reset_counters() };
}

/// Merges the counts so far into the file, then starts them again from zero
/// so the next write doesn't count them twice.
fn write() {
    // SAFETY: the profiler runtime's own entry points, linked in by
    // `-Cprofile-generate`; writing and resetting while other threads count
    // loses at most the few counts made in between.
    unsafe {
        if __llvm_profile_write_file() == 0 {
            __llvm_profile_reset_counters();
        } else {
            tracing::warn!("pgo: the profile could not be written");
        }
    }
}
