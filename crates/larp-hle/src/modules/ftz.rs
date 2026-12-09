//! Flush-to-zero for the layer's own audio maths (Opus decoding in `apu`,
//! the reverb's convolution in `dsp`), on the title's threads that call them.
//!
//! A reverb tail or a decoder's filter state fading out reaches denormal
//! floats, which x86 processors compute many times slower than normal ones.
//! The title's threads keep the console's float mode: [`Audio::enter`] sets
//! flush-to-zero and denormals-are-zero (MXCSR FTZ | DAZ) for the call alone
//! and puts the thread's mode back when the guard drops, on every return.
//! What changes is only that values below about 1e-38 read and come out as
//! zero in the layer's audio, far below anything audible.
//!
//! On by default; `LARP_OPT_AUDIO_FTZ=0` turns it off.

use std::sync::OnceLock;

/// MXCSR's flush-to-zero (bit 15) and denormals-are-zero (bit 6).
const FTZ_DAZ: u32 = 0x8000 | 0x0040;

fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var("LARP_OPT_AUDIO_FTZ").map_or(true, |v| v.trim() != "0");
        tracing::info!(on, "audio: flush-to-zero in the layer's Opus and reverb maths (LARP_OPT_AUDIO_FTZ)");
        on
    })
}

#[cfg(target_arch = "x86_64")]
fn get() -> u32 {
    let mut csr = 0u32;
    // SAFETY: stores this thread's MXCSR into a local.
    unsafe { std::arch::asm!("stmxcsr [{}]", in(reg) &raw mut csr, options(nostack, preserves_flags)) };
    csr
}

#[cfg(target_arch = "x86_64")]
fn set(csr: u32) {
    // SAFETY: loads a value read from MXCSR, with at most FTZ and DAZ added:
    // valid bits only.
    unsafe { std::arch::asm!("ldmxcsr [{}]", in(reg) &raw const csr, options(nostack, readonly, preserves_flags)) };
}

/// While it lives, this thread flushes denormals to zero; dropped, the
/// thread's float mode is as it was.
pub(crate) struct Audio {
    #[cfg(target_arch = "x86_64")]
    was: Option<u32>,
}

impl Audio {
    #[inline]
    pub(crate) fn enter() -> Self {
        #[cfg(target_arch = "x86_64")]
        {
            if !on() {
                return Audio { was: None };
            }
            let was = get();
            if was & FTZ_DAZ == FTZ_DAZ {
                return Audio { was: None };
            }
            set(was | FTZ_DAZ);
            Audio { was: Some(was) }
        }
        #[cfg(not(target_arch = "x86_64"))]
        Audio {}
    }
}

impl Drop for Audio {
    #[inline]
    fn drop(&mut self) {
        #[cfg(target_arch = "x86_64")]
        if let Some(was) = self.was {
            set(was);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_arch = "x86_64")]
    #[test]
    fn mode_is_set_inside_and_restored_after() {
        let before = get();
        {
            let _guard = Audio::enter();
            assert_eq!(get() & FTZ_DAZ, FTZ_DAZ);
            // A denormal input reads as zero (doubled, it would be normal).
            let tiny = std::hint::black_box(f32::from_bits(0x0040_0000));
            assert_eq!(std::hint::black_box(tiny * std::hint::black_box(2.0)), 0.0);
        }
        assert_eq!(get(), before);
    }
}
