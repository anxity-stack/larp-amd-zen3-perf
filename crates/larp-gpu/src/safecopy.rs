//! Reads of title memory in place, without a call into the system (x86_64
//! builds), where we know the pages are readable before touching them.
//!
//! A refresh reads title memory through the kernel
//! (`crate::host::copy_mapped`, `ReadProcessMemory` of our own process) so
//! that a page that is not there (the runtime remapping it, a streamed
//! texture's missing mips) makes the read fail instead of faulting. That is
//! a system call per range: 19,592 a frame in the refresh phase of one run,
//! 75.9 ms with their bytes, and under Wine each one also takes the lock
//! over the process's memory map.
//!
//! Here the bytes are copied by a copy routine of ours (AVX2, or one
//! `rep movsb` without it), only where the source is
//! known readable from our own notes, decided before the copy
//! (`crate::watch::read_only_why`): every 64 KiB block of the range is
//! view memory we made read-only ourselves and the runtime has not remapped
//! since, and the copy runs while the runtime cannot remap it
//! (`crate::watch::title_memory_reading_now`). Only into memory of ours
//! (`crate::host::read_to`). Anything else (write-watched heaps, whose
//! protection is the title's; blocks open for writing; memory that is no
//! title memory, such as the thread stack beside title memory that one run
//! read through its guard page) goes through the kernel, as before.
//!
//! Two kinds of memory are read in place with the guards not asked:
//! - a range that lies whole in one of the title's heaps committed at their
//!   reservation, the write-combined heap and the coherent heaps
//!   (`crate::regions::in_committed_heap`), with nothing asked at all: the
//!   title makes each with one call that reserves and commits it readable
//!   and writable, the runtime answers the call with plain committed memory
//!   and maps no view into it (`larp_hle`, `XMemVirtualAlloc`), the
//!   title has no call that changes a protection, and it frees them only as
//!   it ends. Buffer objects' and taken buffers' bytes are read from them
//!   at every close of a lock;
//! - a range that views the runtime mapped show whole
//!   (`crate::titleviews::shown`), asked while the mapping holds still, for
//!   every reader ([`read`] says why such a view is readable).
//!
//! A vectored handler stays as a backstop: an access violation or in-page
//! error in one of the copy routines sends the thread to the
//! failure return, and the kernel then reads the range. The reads above
//! expect none; one reader relies on it ([`copy_known`] of memory that
//! may be gone). Guard pages and stack overflows are not taken.

// Two copy routines whose faults stay recoverable:
// `larp_read_in_place_movsb`, one `rep movsb` (the routine as it was, for
// CPUs without AVX2 and `LARP_COPY=movsb`), and `larp_read_in_place_avx2`,
// 32-byte loads and stores four at a time with an overlapping last store
// and overlapping pairs for under 32 bytes. On a Ryzen 5 5600 the AVX2 copy
// took 25-40% of the time of `rep movsb` up to 8 KiB and about half from
// 1 MiB, and about the same in between (larp-amd-zen3-perf, copybench). The
// AVX2 routine touches no stack and only volatile registers (rax, r9, ymm0-
// ymm4), so a fault anywhere in it goes on at its failure return as is.
#[cfg(target_arch = "x86_64")]
std::arch::global_asm!(
    ".section .text,\"xr\"",
    ".p2align 4",
    ".globl larp_read_in_place_movsb",
    ".def larp_read_in_place_movsb; .scl 2; .type 32; .endef",
    ".seh_proc larp_read_in_place_movsb",
    "larp_read_in_place_movsb:",
    "push rdi",
    ".seh_pushreg rdi",
    "push rsi",
    ".seh_pushreg rsi",
    ".seh_endprologue",
    "mov rdi, rcx",
    "mov rsi, rdx",
    "mov rcx, r8",
    ".globl larp_read_in_place_at",
    "larp_read_in_place_at:",
    "rep movsb",
    "xor eax, eax",
    "pop rsi",
    "pop rdi",
    "ret",
    ".globl larp_read_in_place_fault",
    "larp_read_in_place_fault:",
    "mov eax, 1",
    "pop rsi",
    "pop rdi",
    "ret",
    ".seh_endproc",
    "",
    ".p2align 5",
    ".globl larp_read_in_place_avx2",
    ".def larp_read_in_place_avx2; .scl 2; .type 32; .endef",
    "larp_read_in_place_avx2:",
    "cmp r8, 32",
    "jb 2f",
    // 32 bytes or more: the last 32 now, stored at the end.
    "vmovdqu ymm4, ymmword ptr [rdx + r8 - 32]",
    "xor eax, eax",
    "cmp r8, 128",
    "jb 4f",
    "lea r9, [r8 - 128]",
    "3:",
    "vmovdqu ymm0, ymmword ptr [rdx + rax]",
    "vmovdqu ymm1, ymmword ptr [rdx + rax + 32]",
    "vmovdqu ymm2, ymmword ptr [rdx + rax + 64]",
    "vmovdqu ymm3, ymmword ptr [rdx + rax + 96]",
    "vmovdqu ymmword ptr [rcx + rax], ymm0",
    "vmovdqu ymmword ptr [rcx + rax + 32], ymm1",
    "vmovdqu ymmword ptr [rcx + rax + 64], ymm2",
    "vmovdqu ymmword ptr [rcx + rax + 96], ymm3",
    "add rax, 128",
    "cmp rax, r9",
    "jbe 3b",
    "4:",
    "lea r9, [r8 - 32]",
    "cmp rax, r9",
    "ja 5f",
    "6:",
    "vmovdqu ymm0, ymmword ptr [rdx + rax]",
    "vmovdqu ymmword ptr [rcx + rax], ymm0",
    "add rax, 32",
    "cmp rax, r9",
    "jbe 6b",
    "5:",
    "vmovdqu ymmword ptr [rcx + r8 - 32], ymm4",
    "jmp 9f",
    // Under 32 bytes: two overlapping loads and stores of 16, 8, 4 or 2
    // bytes, or one byte.
    "2:",
    "cmp r8, 16",
    "jb 7f",
    "vmovdqu xmm0, xmmword ptr [rdx]",
    "vmovdqu xmm1, xmmword ptr [rdx + r8 - 16]",
    "vmovdqu xmmword ptr [rcx], xmm0",
    "vmovdqu xmmword ptr [rcx + r8 - 16], xmm1",
    "jmp 9f",
    "7:",
    "cmp r8, 8",
    "jb 8f",
    "mov rax, qword ptr [rdx]",
    "mov r9, qword ptr [rdx + r8 - 8]",
    "mov qword ptr [rcx], rax",
    "mov qword ptr [rcx + r8 - 8], r9",
    "jmp 9f",
    "8:",
    "test r8, r8",
    "jz 9f",
    "cmp r8, 4",
    "jb 12f",
    "mov eax, dword ptr [rdx]",
    "mov r9d, dword ptr [rdx + r8 - 4]",
    "mov dword ptr [rcx], eax",
    "mov dword ptr [rcx + r8 - 4], r9d",
    "jmp 9f",
    "12:",
    "movzx eax, byte ptr [rdx]",
    "mov byte ptr [rcx], al",
    "cmp r8, 2",
    "jb 9f",
    "movzx eax, word ptr [rdx + r8 - 2]",
    "mov word ptr [rcx + r8 - 2], ax",
    "9:",
    "vzeroupper",
    "xor eax, eax",
    "ret",
    ".globl larp_read_in_place_avx2_fault",
    "larp_read_in_place_avx2_fault:",
    "vzeroupper",
    "mov eax, 1",
    "ret",
);

#[cfg(target_arch = "x86_64")]
unsafe extern "C" {
    /// Copies `len` bytes from `src` to `dst` with `rep movsb`; 0 if done,
    /// 1 if a page faulted (part of `dst` may be written).
    fn larp_read_in_place_movsb(dst: *mut u8, src: *const u8, len: usize) -> u32;
    /// The copy instruction, and where a fault in it goes on.
    static larp_read_in_place_at: u8;
    static larp_read_in_place_fault: u8;
    /// As [`larp_read_in_place_movsb`] with AVX2 (only where the CPU has it).
    fn larp_read_in_place_avx2(dst: *mut u8, src: *const u8, len: usize) -> u32;
    /// Where a fault anywhere in the AVX2 routine goes on: its first byte
    /// past the copy.
    static larp_read_in_place_avx2_fault: u8;
}

/// Whether copies use the AVX2 routine: the CPU has AVX2 and `LARP_COPY`
/// is not `movsb`. Decided at the first copy (0 unknown, 1 no, 2 yes).
#[cfg(target_arch = "x86_64")]
static AVX2: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

#[cfg(target_arch = "x86_64")]
fn avx2() -> bool {
    use std::sync::atomic::Ordering;
    match AVX2.load(Ordering::Relaxed) {
        1 => false,
        2 => true,
        _ => {
            let movsb = std::env::var("LARP_COPY").is_ok_and(|v| v.trim().eq_ignore_ascii_case("movsb"));
            let on = !movsb && std::arch::is_x86_feature_detected!("avx2");
            AVX2.store(if on { 2 } else { 1 }, Ordering::Relaxed);
            tracing::info!(
                "reads in place: {} (LARP_COPY=movsb for rep movsb)",
                if on { "AVX2 copy" } else { "rep movsb" }
            );
            on
        }
    }
}

/// Copies `len` bytes from `src` to `dst` with the chosen routine; 0 if
/// done, 1 if a page faulted (part of `dst` may be written).
///
/// # Safety
/// `dst` is mapped writable memory of `len` bytes; a fault reading `src`
/// goes to the routine's failure return once [`install`] ran.
#[cfg(target_arch = "x86_64")]
unsafe fn larp_read_in_place(dst: *mut u8, src: *const u8, len: usize) -> u32 {
    // SAFETY: as the caller's; the AVX2 routine only where the CPU has AVX2.
    unsafe {
        if avx2() {
            larp_read_in_place_avx2(dst, src, len)
        } else {
            larp_read_in_place_movsb(dst, src, len)
        }
    }
}

#[cfg(target_arch = "x86_64")]
fn install() {
    use windows_sys::Win32::Foundation::{EXCEPTION_ACCESS_VIOLATION, EXCEPTION_IN_PAGE_ERROR, NTSTATUS};
    use windows_sys::Win32::System::Diagnostics::Debug::{
        AddVectoredExceptionHandler, EXCEPTION_CONTINUE_EXECUTION, EXCEPTION_CONTINUE_SEARCH, EXCEPTION_POINTERS,
    };
    unsafe extern "system" fn on_fault(info: *mut EXCEPTION_POINTERS) -> i32 {
        // SAFETY: the system passes the exception being dispatched and the
        // faulting thread's context.
        unsafe {
            let r = &*(*info).ExceptionRecord;
            let code = r.ExceptionCode;
            if code != EXCEPTION_ACCESS_VIOLATION as NTSTATUS && code != EXCEPTION_IN_PAGE_ERROR as NTSTATUS {
                return EXCEPTION_CONTINUE_SEARCH;
            }
            let context = &mut *(*info).ContextRecord;
            let rip = context.Rip as usize;
            let avx2 = larp_read_in_place_avx2 as *const () as usize;
            let avx2_fault = std::ptr::addr_of!(larp_read_in_place_avx2_fault) as usize;
            // Not expected (the source is known readable, the destination
            // is ours): the kernel reads the range, as it would have.
            context.Rip = if rip == std::ptr::addr_of!(larp_read_in_place_at) as usize {
                std::ptr::addr_of!(larp_read_in_place_fault) as u64
            } else if (avx2..avx2_fault).contains(&rip) {
                // Any instruction of the AVX2 routine: it keeps no stack,
                // so its failure return goes on as is.
                avx2_fault as u64
            } else {
                return EXCEPTION_CONTINUE_SEARCH;
            };
            EXCEPTION_CONTINUE_EXECUTION
        }
    }
    static ONCE: std::sync::Once = std::sync::Once::new();
    // SAFETY: the handler reads the exception and moves only a thread that
    // faulted in one of our copy routines to that routine's failure return.
    ONCE.call_once(|| unsafe {
        AddVectoredExceptionHandler(1, Some(on_fault));
    });
}

/// Since the last frame-rate line, reads of title memory that went through
/// the kernel, by why, as (reads, bytes): 0 into title memory (a title
/// buffer copy), 1 unused, 2 the runtime was changing the
/// range's mapping, 3 the guards' lock was held, 4 view memory the guards
/// know but do not hold read-only now, 5 memory the guards do not keep.
pub(crate) static NOT_IN_PLACE: [[std::sync::atomic::AtomicU64; 2]; 6] =
    [const { [const { std::sync::atomic::AtomicU64::new(0) }; 2] }; 6];

/// Counts a read the kernel does, `why` as in [`NOT_IN_PLACE`].
pub(crate) fn not_in_place(why: usize, len: usize) {
    NOT_IN_PLACE[why][0].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    NOT_IN_PLACE[why][1].fetch_add(len as u64, std::sync::atomic::Ordering::Relaxed);
}

/// How a copy or fill step's first read of title memory went
/// ([`step`]); the index of a row of [`STEPS`].
pub(crate) mod how {
    /// In place: views the runtime mapped show every byte ([`super::read`]).
    pub(crate) const VIEWS: u8 = 0;
    /// In place by the guards' rule (blocks read-only by our hand).
    pub(crate) const GUARDS: u8 = 1;
    /// Done on the card (`host::copy_late`, `host::fill_late`): no
    /// read on the CPU.
    #[cfg(feature = "diagnostics")]
    pub(crate) const CARD: u8 = 2;
    /// Through the kernel: the destination is title memory (a title buffer
    /// copy on the CPU), which is only written through it.
    pub(crate) const TITLE_DST: u8 = 3;
    /// Through the kernel: views do not show every byte and the guards'
    /// rule says no.
    pub(crate) const NOT_SHOWN: u8 = 4;
    /// Through the kernel: the runtime was changing the range's mapping.
    pub(crate) const CHANGING: u8 = 5;
    /// Through the kernel: the copy in place faulted (expected never).
    pub(crate) const FAULTED: u8 = 6;
    /// In place: the source lies whole in a heap of the title's committed
    /// at its reservation, for the run ([`super::read`]).
    pub(crate) const HEAPS: u8 = 7;
    /// No read of title memory (nothing to copy, or a diagnostics copy
    /// mode).
    pub(crate) const NONE: u8 = 8;
    #[cfg(feature = "diagnostics")]
    pub(crate) const N: usize = 9;
}

/// Outside a step.
const NOT_STEP: u8 = u8::MAX;

thread_local! {
    /// In a copy or fill step: [`how::NONE`] until its first read says how
    /// it went; [`NOT_STEP`] outside one.
    static STEP: std::cell::Cell<u8> = const { std::cell::Cell::new(NOT_STEP) };
}

/// While it lives, reads of title memory on this thread are a copy or
/// fill step's ([`step`]).
pub(crate) struct Step(());

impl Step {
    /// How the step's first read went ([`how`]).
    #[cfg(feature = "diagnostics")]
    pub(crate) fn how(&self) -> u8 {
        STEP.with(|s| s.get())
    }
}

impl Drop for Step {
    fn drop(&mut self) {
        STEP.with(|s| s.set(NOT_STEP));
    }
}

/// Reads of title memory on this thread are a copy or fill step's until
/// what it returns is dropped.
pub(crate) fn step() -> Step {
    STEP.with(|s| s.set(how::NONE));
    Step(())
}

/// Notes how a read went, if it is a step's first.
pub(crate) fn step_read(how: u8) {
    STEP.with(|s| {
        if s.get() == how::NONE {
            s.set(how);
        }
    });
}

/// Diagnostics: copy and fill steps since the last line, by producer
/// (`crate::host::StepFrom`) and [`how`] their first read went, as
/// (steps, bytes).
#[cfg(feature = "diagnostics")]
static STEPS: [[[std::sync::atomic::AtomicU64; 2]; how::N]; crate::host::StepFrom::N] =
    [const { [const { [const { std::sync::atomic::AtomicU64::new(0) }; 2] }; how::N] }; crate::host::StepFrom::N];

/// Diagnostics: counts a step of `from` of `len` bytes that went `how`.
#[cfg(feature = "diagnostics")]
pub(crate) fn count_step(from: crate::host::StepFrom, how: u8, len: usize) {
    use std::sync::atomic::Ordering::Relaxed;
    let row = &STEPS[from as usize][usize::from(how).min(how::N - 1)];
    row[0].fetch_add(1, Relaxed);
    row[1].fetch_add(len as u64, Relaxed);
}

/// Diagnostics: the steps' lines, one per producer that made steps, per
/// frame.
#[cfg(feature = "diagnostics")]
pub(crate) fn steps_line(frames: f64) {
    use std::sync::atomic::Ordering::Relaxed;
    for from in crate::host::StepFrom::ALL {
        let r: Vec<[f64; 2]> = STEPS[from as usize]
            .iter()
            .map(|r| [r[0].swap(0, Relaxed) as f64 / frames, r[1].swap(0, Relaxed) as f64 / 1e6 / frames])
            .collect();
        let (steps, mb) = r.iter().fold((0.0, 0.0), |(n, b), r| (n + r[0], b + r[1]));
        if steps == 0.0 {
            continue;
        }
        let kernel: f64 = [how::TITLE_DST, how::NOT_SHOWN, how::CHANGING, how::FAULTED]
            .iter()
            .map(|&h| r[usize::from(h)][0])
            .sum();
        let f = |h: u8| {
            let r = r[usize::from(h)];
            format!("{:.0} ({:.2} MB)", r[0], r[1])
        };
        tracing::debug!(
            "  copy and fill steps per frame, {}: {steps:.0} steps, {mb:.2} MB; in place by the runtime's views {}, \
             by the guards' rule {}, in a heap committed at its reservation {}; on the card {}; through the kernel {kernel:.0}: the destination title memory {}, \
             views not showing every byte {}, the runtime changing the mapping {}, the copy in place faulted {}; \
             no read {}",
            from.name(),
            f(how::VIEWS),
            f(how::GUARDS),
            f(how::HEAPS),
            f(how::CARD),
            f(how::TITLE_DST),
            f(how::NOT_SHOWN),
            f(how::CHANGING),
            f(how::FAULTED),
            f(how::NONE),
        );
    }
}

/// Copies `len` bytes of title memory at `src` to `dst` with the routine's
/// one instruction and nothing asked first: for a source the caller knows
/// committed (the fed heap's memory, `crate::heapfeed`, shown whole by the
/// runtime's views when its card buffer was made, and reserved for the
/// run), or for one that may be gone, where a failed read is the answer
/// (a piece's system copy in the streaming allocator's arena, read by the
/// rectangle expansion at submission: `crate::draw`). False if a page
/// faulted (the vectored handler's backstop; part of `dst` may be
/// written): the caller then reads through the kernel or gives up. `dst`
/// is mapped writable memory of ours of `len` bytes.
pub(crate) fn copy_known(src: *const u8, dst: *mut u8, len: usize) -> bool {
    #[cfg(target_arch = "x86_64")]
    {
        install();
        // SAFETY: `dst` is the caller's mapped writable memory of `len`
        // bytes; a fault reading the source goes to the failure return.
        unsafe { larp_read_in_place(dst, src, len) == 0 }
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        let _ = (src, dst, len);
        false
    }
}

/// Copies `len` bytes of title memory at `src` to `dst` in place; false if
/// it did not (the source is not known readable, the runtime is changing
/// the range's mapping, or reads in place are off): the caller then reads
/// through the kernel. `dst` is mapped writable memory of ours of `len`
/// bytes.
///
/// A source that views the runtime mapped show whole is read in place,
/// whoever reads it. The guards' rule
/// ([`crate::watch::read_only_why`]) knows readable only what they made
/// read-only themselves; memory nothing guards would go to the kernel. A
/// view the runtime mapped and told of (`crate::titleviews::title_memory_view`) is
/// committed (`xmem` commits a reserved section's pages before it tells;
/// under Wine the section is committed whole) and read-write, or read-only
/// by the guards' hand; it stays so until the runtime changes the mapping,
/// which it does only under [`crate::watch::title_memory_remapping`] and
/// after taking the view out of the table
/// ([`crate::watch::title_memory_remapped`]). The read holds
/// [`crate::watch::title_memory_reading_now`] across the question and the
/// copy, so a view found there stays mapped until the bytes are read.
///
/// What it assumes, as the guards do: the title changes view memory's
/// mapping and protection only through the runtime. If not, the copy
/// faults, the vectored handler sends it to the failure return, and the
/// kernel reads the range (counted as "the copy faulted").
pub(crate) fn read(src: *const u8, dst: *mut u8, len: usize) -> bool {
    #[cfg(target_arch = "x86_64")]
    {
        install();
        // A heap the title committed at its reservation: no view of the
        // runtime's, so nothing there is remapped or guarded and neither is
        // asked.
        if crate::regions::in_committed_heap(src as usize, len) {
            // SAFETY: `dst` is the caller's mapped writable memory of `len`
            // bytes; the source is committed readable memory of the
            // title's for the run (a fault goes to the failure return).
            let done = crate::vmcalls::timed(
                || unsafe { larp_read_in_place(dst, src, len) } == 0,
                |_| crate::vmcalls::Vm::ReadInPlace,
            );
            step_read(if done { how::HEAPS } else { how::FAULTED });
            return done;
        }
        // While the runtime cannot change what the range shows; if it is
        // changing it now, the kernel reads it (and waits for it there).
        let Some(_held) = crate::watch::title_memory_reading_now(src as usize, len) else {
            not_in_place(2, len);
            step_read(how::CHANGING);
            return false;
        };
        // A source that views the runtime mapped show whole, asked while
        // the mapping holds still: a step's or any other reader's.
        let shown = crate::titleviews::shown(src as usize, len);
        let taken = if shown {
            how::VIEWS
        } else {
            // Known readable, asked while the mapping holds still.
            let why = crate::watch::read_only_why(src as usize, len);
            if why != 0 {
                not_in_place(2 + usize::from(why), len);
                step_read(how::NOT_SHOWN);
                return false;
            }
            how::GUARDS
        };
        // SAFETY: `dst` is the caller's mapped writable memory of `len`
        // bytes; the source's pages are committed and read-only by our
        // hand, or shown by views the runtime mapped committed, and stay
        // committed while `_held` is held.
        let done = crate::vmcalls::timed(
            || unsafe { larp_read_in_place(dst, src, len) } == 0,
            |_| crate::vmcalls::Vm::ReadInPlace,
        );
        step_read(if done { taken } else { how::FAULTED });
        done
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        let _ = (src, dst, len);
        false
    }
}

#[cfg(all(test, target_arch = "x86_64"))]
mod tests {
    use super::*;

    type Copy = unsafe extern "C" fn(*mut u8, *const u8, usize) -> u32;

    fn routines() -> Vec<(&'static str, Copy)> {
        let mut r: Vec<(&'static str, Copy)> = vec![("movsb", larp_read_in_place_movsb)];
        if std::arch::is_x86_feature_detected!("avx2") {
            r.push(("avx2", larp_read_in_place_avx2));
        }
        r
    }

    fn check(name: &str, copy: Copy, len: usize, src_off: usize, dst_off: usize) {
        let src: Vec<u8> = (0..len + 64).map(|i| (i * 7 + 3) as u8).collect();
        // Guard bytes around the destination: nothing outside it is written.
        let mut dst = vec![0xA5u8; len + 128];
        // SAFETY: both ranges lie in the vectors.
        let r = unsafe { copy(dst.as_mut_ptr().add(32 + dst_off), src.as_ptr().add(src_off), len) };
        assert_eq!(r, 0, "{name} len {len}");
        assert_eq!(&dst[32 + dst_off..32 + dst_off + len], &src[src_off..src_off + len], "{name} len {len} src+{src_off} dst+{dst_off}");
        assert!(dst[..32 + dst_off].iter().all(|&b| b == 0xA5), "{name} len {len}: wrote before dst");
        assert!(dst[32 + dst_off + len..].iter().all(|&b| b == 0xA5), "{name} len {len}: wrote past dst");
    }

    #[test]
    fn every_small_size_and_alignment_copies_exactly() {
        for (name, copy) in routines() {
            for len in 0..=300 {
                for src_off in 0..8 {
                    for dst_off in [0, 1, 5, 31] {
                        check(name, copy, len, src_off, dst_off);
                    }
                }
            }
        }
    }

    #[test]
    fn large_sizes_copy_exactly() {
        for (name, copy) in routines() {
            for len in [511, 512, 4096 + 7, 65_536, (1 << 20) + 5] {
                check(name, copy, len, 3, 1);
                check(name, copy, len, 0, 0);
            }
        }
    }

    #[test]
    fn a_fault_in_either_routine_returns_failure() {
        use windows_sys::Win32::System::Memory::{
            MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_NOACCESS, PAGE_READWRITE, VirtualAlloc, VirtualFree,
        };
        install();
        const PAGE: usize = 4096;
        // SAFETY: a fresh reservation of two pages: the first readable, the
        // second not, freed at the end.
        unsafe {
            let base = VirtualAlloc(std::ptr::null(), 2 * PAGE, MEM_RESERVE, PAGE_NOACCESS) as *mut u8;
            assert!(!base.is_null());
            assert!(!VirtualAlloc(base as *const _, PAGE, MEM_COMMIT, PAGE_READWRITE).is_null());
            std::ptr::write_bytes(base, 7, PAGE);
            let mut dst = vec![0u8; 4 * PAGE];
            for (name, copy) in routines() {
                // Within the readable page: done.
                assert_eq!(copy(dst.as_mut_ptr(), base, PAGE), 0, "{name}");
                // Into the unreadable page, from a small to a long copy, so
                // each part of the routine meets the fault.
                for (from, len) in [(PAGE - 3, 8), (PAGE - 20, 40), (PAGE - 100, 200), (PAGE - 1000, 3000), (0, 2 * PAGE)] {
                    assert_eq!(copy(dst.as_mut_ptr(), base.add(from), len), 1, "{name}: {len} bytes from +{from} did not fail");
                }
            }
            // And through the API callers use.
            assert!(copy_known(base, dst.as_mut_ptr(), PAGE));
            assert!(!copy_known(base.add(PAGE - 64), dst.as_mut_ptr(), 128));
            VirtualFree(base.cast(), 0, MEM_RELEASE);
        }
    }
}
