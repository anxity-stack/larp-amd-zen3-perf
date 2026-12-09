# larp-amd-zen3-perf: CPU performance changes

This repository is a fork of **[larp-amd](https://github.com/iceboerg00/larp-amd) 4.6.1** (iceboerg00 and contributors), which is built on **[larp](https://github.com/larpcity/larp)** (larpcity and contributors), **[gamingwithhomie/larp](https://github.com/gamingwithhomie/larp)** and **[VIctory](https://github.com/Marvisak/VIctory)**. Everything here is their work except the changes listed below. Like the original, it is distributed under **GPL-3.0-or-later** ([LICENSE](LICENSE)).

**Modified 8–9 December 2026** (GPL-3.0 section 5a). This fork:
- replaces the allocator;
- changes what the title's `Sleep(0)` does;
- adds a CPU-specific build profile;
- carries 31 performance commits from upstream larp.

All of it sits on top of the larp-amd 4.6.1 merge commit (`6b5c936`).

## Why

On a CPU-bound PC (Ryzen 5 5600 with 6 cores and 12 threads, RX 9070 XT), the game ran at about 19–23 fps with the GPU lightly loaded. A sampled CPU trace showed where the time goes. It was taken with Windows Performance Recorder over 20 seconds in the open world:

| Code | Share of all CPU time |
|---|---|
| The game's own code (`larp-image-*.dll`) | 27.8% |
| larp's own code (`larp.exe`, mostly on the game's threads) | 22.2% |
| Windows kernel / `ntdll` | 6.7% / 4.2% |
| AMD driver (`amdxc64`) | 3.1% |
| Idle | 23% |

- **The Windows heap is a real cost:** it took about **2.9% of all CPU time** (`RtlpLowFragHeapAllocFromContext`, `RtlFreeHeap`, …).
- **The threads mostly wait on each other:** no thread was at 100%.
- **Placement settings can't help on this CPU:** on a 6-core CPU, `cpu_cores = fast`, `free` and `title` all behave the same. `title` needs 14 host cores.

## The changes

### Ours

- **mimalloc** replaces the Windows heap as larp's allocator (`apps/larp/src/alloc.rs`).
  - `LARP_ALLOC=system` switches back to the Windows heap without a rebuild.
  - The diagnostics build keeps larp's counting allocator.
  - Upstream larp later added mimalloc too, in `feb3edc`.
- **`LARP_SLEEP0`** (`crates/larp-hle/src/modules/waits.rs`) sets what the game's `Sleep(0)` does.
  - **The problem:**
    - At the end of each frame, the game polls the GPU fence with `Sleep(0)`.
    - Windows' `Sleep(0)` only gives the core to threads of equal or higher priority.
    - On a host with fewer cores than the console's seven, a high-priority polling thread can keep a core away from the game's lower-priority workers.
  - **The values:**
    - `host` (default): unchanged.
    - `switch`: `SwitchToThread`, which gives the core to any ready thread.
    - `1`–`1000`: waits that many microseconds on a high-resolution timer.
- **The `zen3` build profile** (`Cargo.toml`) is release with `lto = "fat"` and `codegen-units = 1`.
  - Build it with `RUSTFLAGS=-C target-cpu=znver3`, or name your own CPU.
  - The executable then runs only on that CPU family or newer.

None of this touches the shader translator, so an existing shader cache stays valid.

### From upstream larp (31 commits, cherry-picked with their authors)

Only commits that apply cleanly to larp-amd 4.6.1 and don't touch the shader translator were taken. Each keeps its original author and a `cherry picked from commit` line.

| Commit | Author | Upstream |
|---|---|---|
| perf(gpu): mark DLSS Super Resolution evaluation in LARP_CARD_TIMES (#934) | Logan | [2b83a972](https://github.com/larpcity/larp/commit/2b83a972fb780533e1d6fa3cdc07e70cdff93096) |
| perf(gpu): cache stencil-twin copyable footprints in Twin (#1188) | Logan | [77e48106](https://github.com/larpcity/larp/commit/77e481062df39e6dad96486b7aab0b537df20dae) |
| perf(gpu): hoist invariant D3D12 state setup out of depth-twin plane pass loop (#1041) | Logan | [dd93db68](https://github.com/larpcity/larp/commit/dd93db68adacb3874593a083c1113c92b3e90eb8) |
| perf(rt): use RwLock for RT structure map reads and cache immutable empty/counts GPU VAs (#1202) | eyyun | [da4376ef](https://github.com/larpcity/larp/commit/da4376ef65a87d1dfa7422bf5201ded736d87833) |
| perf(gpu): skip query mutex in query::drawn when idle and gate halves diagnostic atomics (#1200) | eyyun | [de3ab300](https://github.com/larpcity/larp/commit/de3ab30037a39bc060c0d3f6a41ae456eb1b4cb6) |
| perf(rt): hoist invariant 3x4 transform loads out of TRIANGLES loop (#1278) | Bud-Open | [8a847530](https://github.com/larpcity/larp/commit/8a84753019525ffe6e5739b1ef0482ac466fd353) |
| perf(gameinput): gate input stats collection on DEBUG logging | ExzoTikStyle | [ff772f36](https://github.com/larpcity/larp/commit/ff772f36e49d7f1cbcc013c2a1e8cc4f889e95e8) |
| perf(gpu): cap shadow snapshot pool at 64 MiB and drop outside lock (#1434) | Zeref | [ed3d31d0](https://github.com/larpcity/larp/commit/ed3d31d0a9971c0b06fc901f6d09ece6ad990ab6) |
| perf(gameinput): gate host packet stats counters behind DEBUG check | ExzoTikStyle | [297d8852](https://github.com/larpcity/larp/commit/297d8852c5de57bd21cf4850cdbf8b73aa9a67c7) |
| perf(gpu/slotfree): track stamped prefix cursor to eliminate O(N^2) queue rescan and combine defer lock (#1576) | eyyun | [419f724a](https://github.com/larpcity/larp/commit/419f724ad652a2e4ec8237100085d40c0ba06487) |
| perf(gpu/pager): reuse resting block vector capacity (#1683) | vanya890 | [c8cbcec7](https://github.com/larpcity/larp/commit/c8cbcec70d3a87fc649a541b78d100625b407093) |
| perf(formats): optimize 3D thick mip-chain tiling and cache block log2 (#1436) | Zeref | [e108d247](https://github.com/larpcity/larp/commit/e108d24787e4010a8d94029b39a600fe348ec87e) |
| perf(hle): lock-free drive mask and verbatim/UNC path fixes | SteamEngineAmur | [8d824aba](https://github.com/larpcity/larp/commit/8d824aba1bfa60a1d7a2bbf03916ca7b5b899fa8) |
| perf(gpu): count heap span bytes only for debug logs (#1481) | owsware | [56af558f](https://github.com/larpcity/larp/commit/56af558fff0aaaa00ba2ae46ff6c13260b030912) |
| perf(gpu/bufobj): lock-free per-heap bounds fast path, read-before-write releases, and zero-Arc in_one (#1537) | eyyun | [e81f3a05](https://github.com/larpcity/larp/commit/e81f3a05c64241e657baa64b210785cd05c05a86) |
| perf(gpu/regions): lock-free seqlock fast paths for owned, execute-read, and graphics-heap queries (#1526) | eyyun | [9a119007](https://github.com/larpcity/larp/commit/9a1190075625b60dc6505f54d2a26aec015ff590) |
| perf(gpu/indirect): eliminate per-thread global atomics and CAS retry loop in argument clamp shader (#1477) | eyyun | [81f6c0ec](https://github.com/larpcity/larp/commit/81f6c0ec4b54f03be6aede434bf9091d1eb9a1b8) |
| perf(gpu/heapfeed): coalesce contiguous copy-queue regions, stack-first outside(), and lock-free metadata (#1602) | eyyun | [73c684b9](https://github.com/larpcity/larp/commit/73c684b9d2a597eec34c5e2d924da863d6f5fdfc) |
| perf(gpu/finals): per-class live seqlock bounds, zero-alloc probes, and in-place interval merge (#1566) | eyyun | [0db921c3](https://github.com/larpcity/larp/commit/0db921c3d2290d9bf2271f219830b8dc6775780f) |
| perf(gpu): signal copy fence immediately after submission uploads to overlap with prep (#1161) | Logan | [04020574](https://github.com/larpcity/larp/commit/040205745bba4723a74d7e0bb5143d279289551b) |
| perf(gpu): look up a mapped view's aliases in one pass (#1926) | Thiago Diogo | [b217c7ea](https://github.com/larpcity/larp/commit/b217c7ea49904c8276462744cac09a6ebeb40ef4) |
| perf(gpu/rt): scan instance tables with sorted cursor (#2167) | vanya890 | [d30dae38](https://github.com/larpcity/larp/commit/d30dae38b128e4db6eca88af7ffeb300f1513630) |
| perf(gpu): retain closed query vector capacity (#2159) | vanya890 | [13e71fe8](https://github.com/larpcity/larp/commit/13e71fe84009bd3fe9a8832f9b9776dd4b3195c4) |
| perf(gpu): retain command allocator list capacity (#2158) | vanya890 | [09f94395](https://github.com/larpcity/larp/commit/09f9439590009464a3c537d03f5f523364d00abb) |
| perf(input): reuse PlayStation pad state buffer (#2152) | vanya890 | [ba76d6f5](https://github.com/larpcity/larp/commit/ba76d6f5834b5d01223cb3c6229a29cc643077a3) |
| perf(input): avoid temporary vectors when polling keyboard (#2151) | vanya890 | [56e98078](https://github.com/larpcity/larp/commit/56e98078542361fdad6ad720027d1f2ce35d0be1) |
| perf(gpu): compact joined ranges in place | vanya890 | [fbe7875b](https://github.com/larpcity/larp/commit/fbe7875b64c1f621ea2286a218da71f1acf8c1a7) |
| perf(formats/texture): macro-tile cache-line coalesced detile/tile and static swizzle LUTs (#1716) | Antoan Peychev | [bc0ba8de](https://github.com/larpcity/larp/commit/bc0ba8de6e0ee5f3995b715de5ebd3d7afca0a3b) |
| perf(gpu): place small GPU-owned host copies in shared heaps (#1717), **reverted** here because it needs upstream code that wasn't taken | Thiago Diogo | [45ea36ca](https://github.com/larpcity/larp/commit/45ea36cae6de9f1a48c7ef7fcd24aec7562e458e) |
| perf(gpu): deduplicate redundant fixed-function state calls and avoid depth-bounds QI (#1557) | Logan | [54bf91a7](https://github.com/larpcity/larp/commit/54bf91a70f6b550ae905125411ee8e2e38b347ef) |
| perf(gpu): deduplicate copyback sources without scratch Vec (#2226) | vanya890 | [3e6c00c0](https://github.com/larpcity/larp/commit/3e6c00c0ac806d8a910014dff6cb6ad297faf969) |
| perf(gpu): reuse buffer object range scratch (#2338) | vanya890 | [fdb35be7](https://github.com/larpcity/larp/commit/fdb35be7c1f42c9f47eaa3ba692e26111404b129) |

## Tuned for the Ryzen 5 5600 (Zen 3)

Everything here was measured on one system:

| Part | Model |
|---|---|
| CPU | AMD Ryzen 5 5600: Zen 3, 6 cores / 12 threads, one CCX sharing 32 MB of L3 |
| GPU | AMD Radeon RX 9070 XT, 16 GB |
| Memory | 32 GB DDR4 at 3466 MT/s (4 × 8 GB) |
| OS | Windows 11, High performance power plan |

### Why each change fits this CPU

| Change | Why it matters on a Ryzen 5 5600 | On other CPUs |
|---|---|---|
| `LARP_SLEEP0=switch` | The game was written for 7 dedicated console cores; the 5600 has 6. Its high-priority fence poller (`Sleep(0)`) competes with the game's own worker threads for those 6 cores, so giving the core to any ready thread keeps the frame moving. | Matters most on 4–8 core CPUs. Little to gain on 12+ cores, where the threads rarely compete. |
| mimalloc | The 5600 was CPU-bound, with about 2.9% of all CPU time in the Windows heap. | Helps any CPU-bound system; neutral where the GPU is the limit. |
| `zen3` build (`target-cpu=znver3`, fat LTO) | Lets the compiler use every instruction Zen 3 has (AVX2, BMI2, VAES and others) and inline across larp's crates. No measurable gain in these sessions, but no loss either. | **Runs only on AMD Zen 3 or newer** (Ryzen 5000, 7000, 9000 desktop). On older Ryzen or on Intel it can crash at start with an illegal instruction: use `cargo build --release -p larp`, or `target-cpu=native` built on that PC. |
| Upstream commits | Less lock contention and fewer allocations per frame. | Same on any CPU. |

### What doesn't help on a Ryzen 5 5600

- **`cpu_cores = fast`, `free` or `title`** (in `options.ini`) all behave the same:
  - the 5600's six cores share one CCX and one L3, so larp's log says the cores "are all alike" and binds nothing;
  - `title` needs 14 host cores, so it falls back to no placement.
- **Placement code changes** wouldn't help either, for the same reason. Ryzens with two CCDs (such as the 5900X, 5950X or 7950X3D) are different, because there `fast` picks the better cores.

### Recommended setup on a Ryzen 5 5600

- **Settings:**
  - `LARP_SLEEP0=switch`;
  - `cpu_cores` left at its default;
  - `compile_threads` left at its default.
- **Background apps:** close what competes for the 6 cores while playing. These measurably took CPU in the test sessions:
  - AMD Software's Instant Replay and metrics overlay (about a third of a core);
  - MSI Afterburner / RivaTuner;
  - duplicate DS4Windows instances. larp reads PlayStation pads itself.
- **BIOS, optional and at your own risk:**
  - Infinity Fabric (FCLK) at half the memory rate, 1:1 (1733 MHz for 3466 MT/s);
  - PBO with Curve Optimizer for higher all-core clocks.

  Neither was tested in these results.

## Results

**How these were measured:**
- **The setup:** one PC, one save, normal play.
- **The sessions:** about 15–25 minutes each.
- **Which frames count:** only frames with at least 3,000 draws.
- **Why frame times are grouped by draws:** scenes differ between sessions, so frame times are compared at matching draw counts.

Median ms per frame:

| Draws per frame | larp-amd 4.6.1 (2 sessions) | mimalloc + `LARP_SLEEP0=switch` | + upstream commits + `zen3` build |
|---|---|---|---|
| under 7,000 | 35.4–35.6 | 33.3 | 33.3 |
| 7,000–8,500 | 40.5–41.0 | 34.4 | 37.3 |
| 8,500–10,000 | 41.3–43.9 | 38.3 | 38.7 |
| 10,000 and up | 46.9–52.7 | 44.3 | 44.8 |

- **Faster than larp-amd 4.6.1:** about **5–10%** at the same load, consistently across draw counts.
- **The upstream commits and the `zen3` build add nothing measurable** on top of mimalloc + `LARP_SLEEP0=switch` in these sessions. They're kept because they ran without problems.
- **Limits:** these are a few sessions each on one PC, measured on an RX 9070 XT only. Treat the numbers as indicative, not as a benchmark.

## Using it

1. **Install the build tools:** Windows, Rust (the version in `rust-toolchain.toml`), Visual Studio 2022 C++ build tools and the Windows SDK.
2. **Build:**

   ```powershell
   $env:RUSTFLAGS = '-C target-cpu=znver3'; cargo build --profile zen3 -p larp
   ```

   That build is for AMD Zen 3 or newer only (see [Tuned for the Ryzen 5 5600](#tuned-for-the-ryzen-5-5600-zen-3)). For any other x86-64 CPU, use `cargo build --release -p larp` instead.
3. **Install it:** copy `larp.exe` into the `bin\` folder of a larp-amd 4.6.1 package, keeping a copy of the original. Copy `larp.pdb` too if you want symbols in CPU traces.
4. **Turn on `LARP_SLEEP0`:** the larp-amd package's `launch.ps1` clears `LARP_*` variables before starting, so set `LARP_SLEEP0=switch` in that script or in your own launcher.

## Credits

- **[larp](https://github.com/larpcity/larp):** larpcity and all contributors, including the authors of the upstream commits above.
- **[larp-amd](https://github.com/iceboerg00/larp-amd):** iceboerg00 and [contributors](https://github.com/iceboerg00/larp-amd/graphs/contributors).
- **[gamingwithhomie/larp](https://github.com/gamingwithhomie/larp), [VIctory](https://github.com/Marvisak/VIctory)** (Marvisak and contributors), **[Darner](https://github.com/tyr0nsur/Darner)** and **MrEikka/jaxe:** as credited in the original [README](README.md).
- **[mimalloc](https://github.com/microsoft/mimalloc)** (Microsoft, MIT), through the [mimalloc crate](https://crates.io/crates/mimalloc).
- The investigation and the changes in this fork were done with the help of Claude (Anthropic).
