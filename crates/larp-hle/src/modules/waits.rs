//! The title's `Sleep`, passed to the host with the call's place in the
//! title noted for the frame's waits (`larp_gpu::framewaits`): its
//! polls sleep where its render thread ends a frame and where one of its
//! pools has run out, and only the place tells those apart.
//!
//! `LARP_SLEEP0` says what the title's `Sleep(0)` does (its spin on the
//! fence's memory where its render thread ends a frame):
//! - `host`, the default: the host's `Sleep(0)`, which gives the processor
//!   only to a ready thread of the same priority or above. On the console
//!   the title had seven cores to itself; on a host with fewer, a spinning
//!   thread of high priority keeps the processor from the title's workers
//!   of lower priority that its frame waits for.
//! - `switch`: `SwitchToThread`, which gives the processor to any ready
//!   thread on it, of any priority; the spin goes on at once when none is.
//! - a number of microseconds from 1 to 1000: the thread waits that long on
//!   a high-resolution timer of its own (each `Sleep(0)` then gives up the
//!   processor for at least that long).
#![allow(non_snake_case)]

use std::cell::Cell;
use std::sync::OnceLock;

use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::System::Threading::{
    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, CreateWaitableTimerExW, INFINITE, SetWaitableTimer, SwitchToThread,
    TIMER_ALL_ACCESS, WaitForSingleObject,
};

use crate::{HleModule, hle_export, runtime};

/// What the title's `Sleep(0)` does (`LARP_SLEEP0`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Zero {
    Host,
    Switch,
    Micros(u32),
}

fn zero() -> Zero {
    static ZERO: OnceLock<Zero> = OnceLock::new();
    *ZERO.get_or_init(|| {
        let value = std::env::var("LARP_SLEEP0").unwrap_or_default();
        let zero = parse_zero(&value);
        if zero != Zero::Host || !value.trim().is_empty() {
            tracing::info!("title Sleep(0): LARP_SLEEP0={value:?} -> {zero:?}");
        }
        zero
    })
}

fn parse_zero(value: &str) -> Zero {
    match value.trim() {
        "" | "host" | "0" => Zero::Host,
        "switch" => Zero::Switch,
        other => match other.parse::<u32>() {
            Ok(us @ 1..=1000) => Zero::Micros(us),
            _ => {
                tracing::warn!("LARP_SLEEP0={other:?} is not host, switch or 1 to 1000 microseconds: host");
                Zero::Host
            }
        },
    }
}

thread_local! {
    /// This thread's high-resolution timer for [`Zero::Micros`] (0: not made yet or not available).
    static TIMER: Cell<HANDLE> = const { Cell::new(std::ptr::null_mut()) };
}

/// Waits `us` microseconds on this thread's high-resolution timer; the host's
/// `Sleep(0)` where the host has none.
fn wait_micros(us: u32) {
    TIMER.with(|timer| {
        let mut handle = timer.get();
        if handle.is_null() {
            // SAFETY: plain call; a null result is handled.
            handle = unsafe {
                CreateWaitableTimerExW(
                    std::ptr::null(),
                    std::ptr::null(),
                    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                    TIMER_ALL_ACCESS,
                )
            };
            if handle.is_null() {
                // SAFETY: plain wait.
                return unsafe { windows_sys::Win32::System::Threading::Sleep(0) };
            }
            timer.set(handle);
        }
        // Relative due time in 100 ns units.
        let due: i64 = -(i64::from(us) * 10);
        // SAFETY: the handle is this thread's live timer.
        unsafe {
            if SetWaitableTimer(handle, &due, 0, None, std::ptr::null(), 0) != 0 {
                WaitForSingleObject(handle, INFINITE);
            } else {
                windows_sys::Win32::System::Threading::Sleep(0);
            }
        }
    });
}

/// `Sleep(ms)`: the return address is the place, and it is on the stack
/// only here, before any frame of ours.
#[unsafe(naked)]
extern "system" fn Sleep(_ms: u32) {
    core::arch::naked_asm!("mov rdx, [rsp]", "jmp {from}", from = sym sleep_from)
}

/// `Sleep(ms)` called from `caller`.
extern "system" fn sleep_from(ms: u32, caller: usize) {
    // An offset past the image's end is a caller above the title, and
    // reads as one.
    let place = runtime::main_image().and_then(|base| caller.checked_sub(base)).unwrap_or(0);
    larp_gpu::framewaits::title_sleep(place, ms, || match (ms, zero()) {
        // SAFETY: plain yield.
        (0, Zero::Switch) => unsafe {
            SwitchToThread();
        },
        (0, Zero::Micros(us)) => wait_micros(us),
        // SAFETY: plain wait.
        _ => unsafe { windows_sys::Win32::System::Threading::Sleep(ms) },
    });
}

pub(crate) fn module() -> HleModule {
    HleModule {
        name: "waits",
        dlls: &["kernel32.dll", "kernelbase.dll", "api-ms-win-core-synch-*"],
        exports: vec![hle_export!(Sleep)],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sleep0_values() {
        assert_eq!(parse_zero(""), Zero::Host);
        assert_eq!(parse_zero("host"), Zero::Host);
        assert_eq!(parse_zero(" switch "), Zero::Switch);
        assert_eq!(parse_zero("50"), Zero::Micros(50));
        assert_eq!(parse_zero("1000"), Zero::Micros(1000));
        assert_eq!(parse_zero("5000"), Zero::Host);
        assert_eq!(parse_zero("fast"), Zero::Host);
    }
}
