# larp-amd-zen3-perf: CPU performance changes

This repository is a fork of **[larp-amd](https://github.com/iceboerg00/larp-amd) 4.6.1** (iceboerg00 and contributors), which is built on **[larp](https://github.com/larpcity/larp)** (larpcity and contributors), **[gamingwithhomie/larp](https://github.com/gamingwithhomie/larp)** and **[VIctory](https://github.com/Marvisak/VIctory)**. Everything here is their work except the changes listed below. Like the original, it is distributed under **GPL-3.0-or-later** ([LICENSE](LICENSE)).

**Modified 8–9 December 2026** (GPL-3.0 section 5a). This fork:
- replaces the allocator;
- changes what the title's `Sleep(0)` does;
- adds a CPU-specific build profile;
- carries 32 performance commits from upstream larp;
- ports upstream's crowd and traffic density hooks, set at start (**the biggest gain: about +26% fps in a dense area at 0.6**);
- adds optional Discord Rich Presence;
- ships a live performance monitor (`tools/zen3-perf/`);
- supports a **profile-guided (PGO) build**, trained on real play (larp needs about 8.5% less CPU; heavy scenes 5–12% faster);
- trains that profile **on play only** (no loading or menus): heavy scenes of 10–14k draws take 35.8–38.5 ms per frame, a modest gain over the first profile.

**Modified 10–11 December 2026** (releases `.4` to `.6`). This fork also:
- reads the mouse on a thread of its own and maps GTA V's PC keys onto GTA VI's buttons (sensitivities per situation, the mouse wheel and side buttons, keys for the driver's seat, wheels steered with the mouse, plane keys, the mouse as the right stick in minigames; see [docs/controls-and-input.md](docs/controls-and-input.md));
- ships the whole package with a new launcher that updates itself from this repository's releases;
- builds a second `larp.exe` for every CPU with AVX2 (`x86-64-v3`) next to the Zen 3 one;
- carries 13 more upstream commits (`.6`, [below](#from-upstream-larp-for-v461-zen3perf6-13-commits)): less CPU work per draw, memory fixes, and a smaller sun-shadow shader;
- adds a CPU load row to the F9 panel;
- adds an experiment, `LARP_COPIES_INLINE=1` (off by default), that sends larp's small uploads to the graphics queue so the card doesn't wait for the copy queue.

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

- **Crowd and traffic density** (`crates/larp-hle/src/population.rs`, `apps/larp/src/hooks.rs`): a port of upstream's unmerged live sliders by Zeref (see the next section). The game's five density getters (pedestrians, pedestrian cap, scenario pedestrians, road traffic, parked cars) are detoured and their result scaled.
  - **In the F10 menu** as *Crowd density* and *Traffic density* (`crowd_density`, `traffic_density` in `settings.ini`), from `0` to `1.5` (`1` = the game's own), applied live: the change shows as new people and cars spawn. upstream's sliders don't fit larp-amd's menu, so these are two of its usual options.
  - **`LARP_CROWD_DENSITY`** and **`LARP_TRAFFIC_DENSITY`** set the same and win over `settings.ini` at start (as every option's variable does): leave them out of `extra-env.txt` to keep what the menu sets.
  - The pedestrian cap never goes above the game's own, so pools can't overflow.
  - Each hook checks the game's bytes before patching. If any hook of a group fails, that group stays at the game's own density, and the log says so.
  - The log confirms the values at start: `population: crowd density x0.60 …`.
- **Gameplay-only PGO training** (`apps/larp/src/pgo.rs`, `crates/larp-gpu/src/host.rs`): the training build writes a 30-second stretch only if every frame report in it drew at least `LARP_PGO_MIN_DRAWS` a frame (3000 by default). Start-up, loading screens and menus are reset away, so the profile, and the optimized build's code layout, are play only. The log says `pgo: 30 s of play kept` or `… not kept` for each stretch.
- **A prefetch in descriptor staging** (`crates/larp-gpu/src/descriptor/stage.rs`, `draw.rs`): while building a list's views, it prefetches the staged-view table entry four entries ahead, to shorten the chain of cache misses there. `LARP_OPT_PREFETCH_TABLES=0` turns it off.
- **Flush-to-zero in larp's audio maths** (`crates/larp-hle/src/modules/ftz.rs`): the Opus decoder (`XApuEnqueueCommand`) and the reverb (`XDspSubmitCommand`) run with denormals flushed to zero, and the calling thread's float mode is restored on return, so the game's own maths are untouched. `LARP_OPT_AUDIO_FTZ=0` turns it off.
  - The prefetch and flush-to-zero showed **no measurable effect** in an on/off pair of sessions (see the review below). They are kept on because they are cheap and isolated, and can be switched off.
- **Discord Rich Presence** (`apps/larp/src/discord.rs`), off unless `LARP_DISCORD_APP_ID` is set to your own Discord application's ID. It shows the fps every 15 seconds over Discord's local pipe; `LARP_DISCORD_DETAILS`, `LARP_DISCORD_STATE` (`{fps}` is replaced) and `LARP_DISCORD_IMAGE` change the text and image. If Discord isn't running it retries quietly every 30 seconds.

None of this touches the shader translator, so an existing shader cache stays valid.

### From upstream larp (32 commits cherry-picked with their authors, plus one port)

The crowd/traffic density hooks come from Zeref's unmerged branch `feat-crowd-traffic-draw-sliders`: [a55161f6](https://github.com/larpcity/larp/commit/a55161f6895c560280819fc912d181fe9f3c38eb) (the hooks) and the partial-hook-readiness fix in [c5cf4a38](https://github.com/larpcity/larp/commit/c5cf4a389aa8f80453231d062ba53ac0d3d230cc). The hook code is theirs; only the start-up switches are ours.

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
| perf(gpu): skip submitting untouched empty command lists to ExecuteCommandLists (#1230), ported by hand; `LARP_OPT_SKIP_UNTOUCHED_LISTS=0` turns it off | Logan | [d9645637](https://github.com/larpcity/larp/commit/d964563723d1cf918d080f8afd31179817e9037c) |

### From upstream larp for v4.6.1-zen3perf.6 (13 commits)

Twelve cherry-picked with their authors and a `cherry picked from commit` line; the conflict in f558d4a7 was resolved by hand. The 13th is a port of one file: the sun-shadow replacement shader `191ecaed66eea3b1` from [9e7b1c3c](https://github.com/larpcity/larp/commit/9e7b1c3c) by jstBRA (#5603), a structured rewrite that compiles to 41 KB instead of 173 KB.

| Commit | Author | Upstream |
|---|---|---|
| perf(gpu): batch the region checks of a list's table constant fills at its close (#5409) | SnakeD (G. Corrêa) | [ce8bda10](https://github.com/larpcity/larp/commit/ce8bda1018c8f4a6655b108a421006ce4c7499fa) |
| perf(subrender): zero-lock TLS cache and 64-way sharded fallback for track_cell and shadow_view (#2697) | Bryan Valverde | [c726e095](https://github.com/larpcity/larp/commit/c726e0958fc6d6dce3f3e4c33dbc4ef5f3982edd) |
| perf(gpu): release the mip lock before reading upload memory (#4448) | o w s | [13d9b4f1](https://github.com/larpcity/larp/commit/13d9b4f15cddf61d6b15223659be3e281bcf361f) |
| fix(gpu/descriptor): let typed buffer views reach 4 KiB past their last element (#5522) | Ortomanic | [e9ff69c1](https://github.com/larpcity/larp/commit/e9ff69c1e94ce9c42f7ba9d024fb3f8c19b5d1a2) |
| gpu: find a free dynamic descriptor run that lies across the search start (#5930) | Yahia Kemari | [a06698e2](https://github.com/larpcity/larp/commit/a06698e2f21e19ee8da0e53b73104a71f8c28d03) |
| gpu: record pending descriptor work while rebuilding table entries (#2891) | 0nezer0 | [f558d4a7](https://github.com/larpcity/larp/commit/f558d4a7da4dfc468f91a119468974fba089b92f) |
| xmem: count the title's own memory (opt-in `LARP_TITLE_MEMORY=title`) (#1491) | smacket | [de9b9cd8](https://github.com/larpcity/larp/commit/de9b9cd86eb4ed750ab682f4b8d9a572b9120f92) |
| perf(xmem): join placeholders without splitting an end known to be one (#2392) | Thiago Diogo | [6e5e6785](https://github.com/larpcity/larp/commit/6e5e67854f600d4c2bf67c6790b7f786eb1a04e1) |
| fix(hle): saturate XMem byte counters instead of wrapping | s3lverd | [7bd9f525](https://github.com/larpcity/larp/commit/7bd9f525aba5062f12c4048152b095471906ae74) |
| fix(xmem): reject overflowing physical map sizes (#3944) | Assaf112 | [6d3cdb61](https://github.com/larpcity/larp/commit/6d3cdb61c935e9f1eccdbc8753f7309b13c345b8) |
| perf(xmem): reuse title-memory walk buffers (#3091) | vanya890 | [fda23670](https://github.com/larpcity/larp/commit/fda236700f56448ab413c0d86668033d6125b9f9) |
| fix(hle/xmem): validate the block header before freeing it (#4929) | Saurabh Bhoir | [39ae98e6](https://github.com/larpcity/larp/commit/39ae98e64debb521dbac7503a7a62957930d3217) |

Upstream's shader-translator fixes from the same range were not taken: they mostly fix NVIDIA and 32-lane cards, and each would make every player rebuild the shader cache.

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

| Crowd/traffic density | The game's own simulation (AI, physics, animation of pedestrians and cars) is the largest CPU cost, and the 5600 has fewer cores than the console. Fewer of them is the most direct way to cut it. | Helps any CPU-bound system. On a fast CPU, leave it at 1. |

### What doesn't help on a Ryzen 5 5600

- **`cpu_cores = fast`, `free` or `title`** (in `options.ini`) all behave the same:
  - the 5600's six cores share one CCX and one L3, so larp's log says the cores "are all alike" and binds nothing;
  - `title` needs 14 host cores, so it falls back to no placement.
- **Placement code changes** wouldn't help either, for the same reason. Ryzens with two CCDs (such as the 5900X, 5950X or 7950X3D) are different, because there `fast` picks the better cores.

### Recommended setup on a Ryzen 5 5600

- **Settings:**
  - `LARP_SLEEP0=switch`;
  - `LARP_CROWD_DENSITY=0.6` and `LARP_TRAFFIC_DENSITY=0.6` if you can live with emptier streets (0.75 is a middle ground);
  - lower resolution does **not** help: the GPU isn't the limit. Use the sharper upscaler setting for free;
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

### Performance review, 9 December 2026: crowd and traffic density

The latest build (all of the above plus skip-untouched-lists and the density hooks) was played in **Leonida Keys**, one of the densest areas on the map, first at normal density and then at `0.6` for both. Measured live with `tools/zen3-perf/live-perf.ps1`; about 12 minutes of gameplay each (166 and 139 five-second samples).

| Leonida Keys | Normal density | Density 0.6 | Change |
|---|---|---|---|
| fps | 21.9 | **27.6** | **+26%** |
| Median frame time | 45.6 ms | **36.2 ms** | −21% |
| Slowest quarter (p75) | 54.6 ms | **39.5 ms** | −28% |
| Draws per frame | ~10,000 | ~8,900 | −11% |

By draws per frame (median ms; same area):

| Draws per frame | Normal density | Density 0.6 |
|---|---|---|
| under 7,000 | 36.3 | 33.3 |
| 7,000–8,500 | 45.1 | 34.1 |
| 8,500–10,000 | 43.2 | 37.0 |
| 10,000 and up | 48.9 | 40.5 |

- **The gain is mostly the game's own work, not drawing:** frames are 8–24% faster even at the same draw count, so it's the simulated pedestrians and cars that cost the most.
- **Smoother as well as faster:** the slow frames improved more than the median (p75 −28%).
- **No errors and no lost GPU device** in either session.
- **Trade-off:** visibly emptier streets. Pick the value by eye; the gain shrinks roughly in proportion above 0.6.
- **Skip-untouched-lists** (upstream `d964563`) was in both sessions. Its own effect wasn't isolated; it ran without problems.
- **Compared with larp-amd 4.6.1:** larp-amd 4.6.1 wasn't played in Leonida Keys, so there is no direct comparison. Against its draw-binned medians from the earlier sessions (35.5 / 40.8 / 42.6 / 49.8 ms), density 0.6 is 6–19% faster per bin. The normal-density session in this heavier area landed at about those same medians.

### Performance review, 9 December 2026: profile-guided build (PGO)

larp ends with `TerminateProcess`, which skips the profiler's exit-time save, so the training build (feature `pgo`, `apps/larp/src/pgo.rs`) writes its counts every 30 seconds. The profile came from one 15-minute session (Leonida Keys, Vice City, driving and walking), and the optimized `larp.exe` was built from it with the same `zen3` settings. Code and behaviour are unchanged; only how the compiler lays out and inlines larp's code differs.

**CPU trace** (20 seconds each, Leonida Keys, density 0.6). Each trace caught a different scene, so the fair measure is larp's CPU per unit of the game's own CPU:

| Build | Game's own code | larp.exe | larp per unit of game work |
|---|---|---|---|
| Density build | 29.3% | 21.7% | 0.741 |
| Density build + PGO | 33.6% | 22.8% | **0.678 (−8.5%)** |

**Frame times** (median ms per frame by draws per frame; the number of 5-second samples in parentheses):

| Build | 3–7k | 7–8.5k | 8.5–10k | 10k+ | Session median | p75 |
|---|---|---|---|---|---|---|
| Density build (70 min) | 34.0 (152) | 38.3 (141) | 39.6 (139) | 43.5 (142) | 39.4 | 43.6 |
| Density build, second session (with the dropped AVX2 copy below) | 33.3 (22) | 33.6 (27) | 34.7 (23) | 40.2 (31) | 34.7 | 39.6 |
| **PGO** | **33.3** (39) | **33.4** (17) | **33.5** (27) | **38.2** (48) | **33.5** | **37.3** |

- **33.3 ms is the game's own 30 fps cap.** With PGO, every scene up to 10,000 draws per frame now waits at the cap: the CPU has time left.
- **Heavy scenes (10k+ draws) are 5–12% faster**, matching the trace. The slowest quarter of frames improved too (p75 37.3 ms).
- Comparing single functions between the traces doesn't work after PGO: it inlines small helpers into their callers (`stage_lists` "grew" from 1.9% to 4.8% by absorbing them).
- **Build it yourself** with `tools/zen3-perf/pgo.ps1` (see [Using it](#using-it)); the release has a ready-made PGO `larp.exe`. A profile matches the source it was recorded from, so after larger code changes record a new one.

### Performance review, 9 December 2026: PGO trained on play only

The first profile counted everything from launch: start-up, loading, the world streaming in and menus weighed as much as play. It was also recorded before the prefetch and flush-to-zero changes. The second one was recorded on the current source, keeping only stretches of play: 31 of 47 stretches (15.5 minutes) were kept, and those dropped included loading screens drawing 2 draws a frame. One 74-minute session was then played with the new build.

**Corrected 10 December 2026:** the first version of this review used only the session's first 12 minutes (148 reports), which flattered the new profile. The table and notes below use the whole session (439 reports).

**Frame times** (median ms per frame by draws per frame, the number of 5-second reports in parentheses; reports while pipelines were being made left out):

| Build | 6–8k | 8–10k | 10–12k | 12–14k | Mean, 6k+ | p75, 6k+ |
|---|---|---|---|---|---|---|
| PGO, first profile | — | 34.5 (12) | 36.2 (38) | 39.0 (13) | 36.9 | 39.0 |
| First profile + prefetch + flush-to-zero | 33.4 (86) | 36.2 (91) | 40.4 (35) | 43.7 (12) | 37.5 | 40.1 |
| First profile, both switched off | 34.4 (101) | 36.2 (100) | 40.4 (36) | 43.4 (25) | 39.5 | 42.4 |
| **PGO, play-only profile** | **33.3** (112) | **33.7** (112) | **35.8** (137) | **38.5** (67) | **36.0** | **37.7** |

- **A modest gain:** at 10–12k draws, 35.8 ms against 36.2–40.4 ms; at 12–14k, 38.5 ms against 39.0–43.7 ms; up to 10k draws the game sits at its 30 fps cap. The slowest quarter of frames (p75) is 37.7 ms against 39.0–42.4 ms.
- The gain (0.4–5 ms) is within the spread between the earlier sessions of one build (up to about 4.7 ms in the same bin), and every row is a different session and route: the new profile is at least as fast as the first one, and likely a little faster, not a proven large gain.
- **The prefetch and flush-to-zero alone:** an on/off pair of 20-second CPU traces gave `stage_lists` 10.5% vs 9.9% of larp's time and Opus 6.1% vs 4.7%, and the frame times above match within noise. The two scenes differed too much (larp did about twice the work per draw in one) to see an effect of a few percent either way.

### Tried and dropped: an AVX2 copy for reads of console memory

`larp_read_in_place` (one `rep movsb`, about 1% of all CPU) copies console memory for the translator. A standalone benchmark on the Ryzen 5 5600 showed an AVX2 copy loop 2–4× faster up to 8 KiB and about 2× from 1 MiB. In game, the AVX2 copy took the same share of larp's time as `rep movsb` (5.0% vs 4.9%): these reads wait on memory the game has just written from other cores, and a benchmark with warm caches doesn't show that. It was reverted. Lesson for this fork: every change is measured in game with a trace, not only in a benchmark.

## Using it

1. **Install the build tools:** Windows, Rust (the version in `rust-toolchain.toml`), Visual Studio 2022 C++ build tools and the Windows SDK.
2. **Build:**

   ```powershell
   $env:RUSTFLAGS = '-C target-cpu=znver3'; cargo build --profile zen3 -p larp
   ```

   That build is for AMD Zen 3 or newer only (see [Tuned for the Ryzen 5 5600](#tuned-for-the-ryzen-5-5600-zen-3)). For any other x86-64 CPU, use `cargo build --release -p larp` instead.
   Or skip all of this: since `.5` the [releases](https://github.com/anxity-stack/larp-amd-zen3-perf/releases) are the whole package, ready to run, with a `-zen3` build and an `-x86-64-v3` build for every other CPU with AVX2. The launcher in them updates itself from those releases.
3. **Install it:** copy `larp.exe` into the `bin\` folder of a larp-amd package, keeping a copy of the original. Copy `larp.pdb` too if you want symbols in CPU traces.
4. **Set the switches:** larp-amd's `launch.ps1` clears `LARP_*` variables before starting, so larp reads its own settings file instead (`apps/larp/src/extra_env.rs`):
   1. Copy the `tools/zen3-perf` folder into the package as `tools-zen3` (next to `bin`).
   2. Rename `extra-env.example.txt` to `extra-env.txt` and edit it: one `LARP_NAME=value` per line, `#` comments.

   No change to `launch.ps1` is needed, so larp-amd updates don't undo it. The file's values are set last, over the launcher's, and `play.log` lists each as `extra-env: NAME=value` at start. `LARP_ALLOC` is the exception: the allocator is chosen before larp can read the file. (Releases up to `.3` needed two lines added to `launch.ps1`; those can stay or go.)

### PGO build

`tools/zen3-perf/pgo.ps1` builds a PGO `larp.exe` trained on your own play, in three stages. Run it from the repository; `-Package` is your larp-amd package folder. Builds go to `target\pgo` (several GB; `-Work` moves them), and `-Cpu native` builds for any CPU it runs on.

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File tools\zen3-perf\pgo.ps1 -Stage train -Package <package>
```

Then play 15–20 minutes of varied gameplay (the training build runs slower; the log says `pgo: training build`) and quit as usual. Only play is kept: the log says `pgo: 30 s of play kept` for each stretch; aim for 20 or more. `LARP_PGO_MIN_DRAWS` (default 3000) sets the draws a frame below which a stretch counts as loading or menus. Then:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File tools\zen3-perf\pgo.ps1 -Stage merge -Package <package>
powershell -NoProfile -ExecutionPolicy Bypass -File tools\zen3-perf\pgo.ps1 -Stage build -Package <package>
```

`merge` installs Rust's `llvm-tools` component the first time. `-Stage restore` puts back the `larp.exe` that was there before training.

### Live performance monitor

`tools-zen3\live-perf.ps1` reads larp's log while the game runs, so you don't have to quit to see the numbers. Run it in a second PowerShell window:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File <package>\tools-zen3\live-perf.ps1
```

It refreshes every 5 seconds and shows the fps and median frame time over the last minute and the whole session, frame times grouped by draws per frame next to reference values from these tests ("run D" is this fork before the density hooks), the active switches, and error counts. `-Once` prints one snapshot; `-Save` copies the log so far into `logs-saved\`.

## Credits

- **[larp](https://github.com/larpcity/larp):** larpcity and all contributors, including the authors of the upstream commits above, and **Zeref** (ZerefDragnee1l) for the crowd and traffic density hooks.
- **[larp-amd](https://github.com/iceboerg00/larp-amd):** iceboerg00 and [contributors](https://github.com/iceboerg00/larp-amd/graphs/contributors).
- **[gamingwithhomie/larp](https://github.com/gamingwithhomie/larp), [VIctory](https://github.com/Marvisak/VIctory)** (Marvisak and contributors), **[Darner](https://github.com/tyr0nsur/Darner)** and **MrEikka/jaxe:** as credited in the original [README](README.md).
- **[mimalloc](https://github.com/microsoft/mimalloc)** (Microsoft, MIT), through the [mimalloc crate](https://crates.io/crates/mimalloc).
- The investigation and the changes in this fork were done with the help of Claude (Anthropic).
