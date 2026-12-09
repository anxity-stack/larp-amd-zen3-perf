//! Profile-guided optimization, training build only (feature `pgo`, built
//! with `RUSTFLAGS=-Cprofile-generate=...`).
//!
//! The profiler runtime writes its counts when the process exits normally,
//! but larp always ends with `TerminateProcess` (the title's exit, a removed
//! device, a relaunch), which skips that. So a thread writes them every
//! 30 seconds instead and resets them after each write. The file name has
//! `%m`, so each write is merged into the counts already in the file.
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
    tracing::info!(file = %file.display(), "pgo: training build, the profile is written every 30 s");
    let spawned = std::thread::Builder::new().name("larp-pgo".into()).spawn(|| loop {
        std::thread::sleep(EVERY);
        write();
    });
    if let Err(e) = spawned {
        tracing::warn!(%e, "pgo: writer thread not started: nothing is written");
    }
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
