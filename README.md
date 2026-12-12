# larp-amd-zen3-perf

A fork of **[larp-amd](https://github.com/iceboerg00/larp-amd) 4.6.1** that runs the Xbox Series build of GTA VI on a PC faster on CPU-bound systems, with PC-style mouse and keyboard. Everything was tuned and measured on one PC (Ryzen 5 5600, RX 9070 XT, 32 GB DDR4, 5120×1440), and every change was checked in game, not only in a benchmark. All credit for larp and larp-amd goes to their authors ([credits](#credits-and-license)).

**This repository contains no game files, code or assets.** You supply your own. It is not affiliated with or endorsed by any game developer or publisher.

**[⬇ Download the latest release](https://github.com/anxity-stack/larp-amd-zen3-perf/releases/latest)**: the whole package, ready to run.

| Zip | For |
|---|---|
| `-zen3` | Ryzen 5000 desktop and newer (Zen 3, 4, 5) |
| `-x86-64-v3` | Every other CPU with AVX2: Intel 4th generation and newer, older Ryzen |

---

## Quick start

1. **Unpack** the zip into a new, empty folder.
2. **Start `larp-launcher.exe`.** On **Play**, press **Browse…** and pick the folder with your game files, then **Use recommended settings**.
3. Press **Play**.

The first start builds the shaders for your card once (10–30 minutes; the panel counts it, nothing is frozen). Later starts take seconds.

- **Updates:** the launcher checks this repository for a newer release, downloads the zip for your CPU, checks it against the release's `SHA256SUMS.txt` and installs it once the game is closed. Your settings, keys, saves and shader cache stay.
- **In the game:** **F10** opens the settings (upscaler, frame generation, crowd and traffic density), **F9** the performance panel.
- **No Microsoft Edge WebView?** `launcher.cmd` opens the old launcher.

---

## What this fork changes

| | Change | Effect on the test PC |
|---|---|---|
| **Density** | Crowd and traffic density in F10, live (from Zeref's upstream hooks) | **+26% fps** at 0.6 in a dense area: the biggest lever |
| **Allocator** | mimalloc instead of the Windows heap | Together with `LARP_SLEEP0`: **5–10% faster** than larp-amd 4.6.1 |
| **`LARP_SLEEP0=switch`** | The game's fence polling gives its core to any ready thread | Matters on CPUs with fewer than the console's 7 cores |
| **PGO build** | `larp.exe` laid out from counts recorded in real play | larp needs **8.5% less CPU**; heavy scenes 5–12% faster |
| **Upstream ports** | 45 larp commits: less CPU per draw, memory fixes, a smaller sun-shadow shader | .6: busy city, slowest 10% of moments **19.1 → 24.7 fps** |
| **Mouse and keyboard** | GTA V's PC keys, raw-input mouse, mouse-steered wheels | See [Controls](#controls) |
| **F9 panel** | A CPU load row: the whole process and its busiest thread | Tells you whether the CPU or the GPU is the limit |
| **Launcher** | Play, Graphics, Controls, Problems, Changelog; updates itself | |

Details, tables and every upstream commit with its author: **[PERF.md](PERF.md)**. Each release's notes: [Releases](https://github.com/anxity-stack/larp-amd-zen3-perf/releases) (also the launcher's Changelog page).

---

## What we found

These are measurements from one PC over many sessions: indicative, not a benchmark.

**1. Where the CPU time goes.** A 20-second Windows Performance Recorder trace in the open world:

| Code | Share of all CPU time |
|---|---|
| The game's own code | 27.8% |
| larp (mostly on the game's threads) | 22.2% |
| Windows kernel and `ntdll` | 10.9% |
| AMD driver | 3.1% |
| Idle | 23% |

No thread was at 100%: the threads mostly wait on each other. The Windows heap alone took 2.9% of all CPU, which is why mimalloc helps.

**2. The game's own simulation is the biggest cost.** Pedestrians and traffic (AI, physics, animation) cost more than anything larp does, so crowd and traffic density is the most direct lever: 21.9 → 27.6 fps at 0.6 in Leonida Keys. Emptier streets, smoother frames.

**3. Know which side is the limit.** On this PC both happen, depending on the scene. In the F9 panel:
- **GPU at 98–100%** (the forest road: GPU 98%, busiest CPU thread 78%): the card sets the frame rate. Lower the upscaler mode or the resolution; CPU settings and a faster CPU won't help.
- **Busiest CPU thread near 100% with the GPU below 90%** (the busy city, 10,000+ draws a frame): the CPU is the limit. Density, PGO and the CPU itself matter there; lowering the resolution doesn't.

**4. Where the GPU's time goes.** A run with per-program GPU timestamps (`LARP_CARD_TIMES`, 15,821 frames of play) found:
- **No single shader is a hotspot:** none took more than about 1.3 ms of a 33 ms frame, so replacing shaders by hand wouldn't pay.
- **The GPU waits on the CPU every frame:** about 3 ms a frame for the next submission, 1.3 ms behind the copy queue, and about 1 ms between command lists. Making larp's submitting thread faster helps even in "GPU-bound" scenes.
- **The compute queue stayed unused**, and larp uploads only about 0.4 MB a frame.

**5. What didn't help.**
- `cpu_cores` placement: the 5600's six cores share one L3, so `fast`, `free` and `title` all behave the same.
- The `zen3` CPU target alone: no measurable gain over a generic build, and no loss.
- An AVX2 copy for reads of console memory: 2–4× faster in a benchmark, the same in game (those reads wait on memory other cores just wrote). Reverted.
- Upstream's shader-translator fixes: they fix NVIDIA and 32-lane cards, and each would make every player rebuild the shader cache.
- Lowering the resolution in CPU-bound scenes.

**6. Picture quality.** Distant lights flickering on buildings at night is the upscaler: FSR at Balanced renders 2976×832 for 5120×1440, and lights a pixel wide come and go. They are steady at full resolution. Video memory at 5120×1440 runs close to the 13 GB budget of a 16 GB card, so leave texture distances where they are.

**7. Open experiment.** `LARP_COPIES_INLINE=1` (off by default) sends larp's small uploads to the graphics queue, so the GPU stops waiting for the copy queue before each batch (about 1.2 ms a frame). Still being tested; remove the line if textures flicker.

---

## Controls

Mouse and keyboard use GTA V's PC keys on the GTA VI buttons that do the same. The launcher's Controls page shows what each button does and has a "GTA V layout" button; `bindings.ini` changes any of it.

| On foot | | In a car | |
|---|---|---|---|
| Space | jump | Space | handbrake |
| Shift | sprint | E | horn |
| Ctrl | crouch | H | headlights |
| R | melee (a tap, so the weapon wheel doesn't open) | Comma / Period | indicators (hold Comma: vehicle menu) |
| F / E | interact, enter and leave vehicles | Left mouse | drive-by fire, in taps |
| Q | cover | | |
| Tab | weapon and item wheel | **Planes** | W / S throttle, A / D yaw, numpad 8 / 5 pitch, 4 / 6 roll |
| C | look behind | | |
| P | map | | |

- **Wheels:** the mouse steers the weapon, radio and phone wheels, and left and right mouse are the triggers. In the radio wheel E / Q change station; in the weapon wheel E uses the item; the mouse wheel steps through either and scrolls the phone.
- **Minigames:** while the camera holds still (hotwiring), the mouse moves the right stick.
- **Mouse:** read on a thread of its own, with separate sensitivities on foot, aiming, in a car and in the air.
- Plane keys work once larp tells a plane from a car; the log shows each vehicle's type and `LARP_AIRCRAFT_TYPES` sets which are aircraft.

Full reference: [docs/controls-and-input.md](docs/controls-and-input.md) and [docs/bindings.example.ini](docs/bindings.example.ini).

---

## Something goes wrong?

| Symptom | What to do |
|---|---|
| Crash while the shaders are built (RX 9000, `amdxc64.dll`) | Fixed in 4.6. Using an older build? Set **Problems → Shader wave width → 32**. |
| Crash right after the shaders, or later: `exit -2005270523` (the graphics card lost) | Keep **Problems → GPU crash data** on: larp learns from the crash and the next start avoids it. Still happening? Send the logs. |
| Short stutters while driving | **Problems → Pipeline wait → 8 ms** |
| Map or pause menu stays blue (8 GB cards) | Fixed in 4.6; else set `stream_budget = default` in `options.ini` |
| FSR frame generation stutters, flickers or shows black frames | **Problems → Frame generation pacing → larp**, and turn off AMD Adrenalin's global Anti-Lag for larp |
| "memory allocation of ... bytes failed" | Set Windows' page file to "System managed" (larp needs about 11 GB) |
| RX 5000, Vega or GTX 10 cards | Not supported: mesh shaders are needed (RX 6000 / RTX 2000 or newer) |

**Reporting a bug in this fork:** in the launcher press **"Zip logs for a report"** (your Windows user name is taken out) and attach the zip to an [issue here](https://github.com/anxity-stack/larp-amd-zen3-perf/issues), with your card, driver version, CPU and RAM.

> ⚠️ **Never run commands or scripts posted in issue comments**, especially lines with `iex`, `irm` or `powershell`. Bot accounts post malware disguised as fixes. Real fixes come in a release.

---

## Building from source

Windows 10/11 x64, Rust (`rust-toolchain.toml` picks the version), Visual Studio 2022 C++ build tools and the Windows SDK (`dxc.exe`).

```powershell
cargo build --release -p larp
```

For the Zen 3 build use `$env:RUSTFLAGS = '-C target-cpu=znver3'; cargo build --profile zen3 -p larp`. `tools/zen3-perf/pgo.ps1` trains and builds a PGO `larp.exe` on your own play ([PERF.md](PERF.md#pgo-build)). Copy the result into the `bin\` folder of a release package. Every `LARP_*` switch is listed in [docs/environment-variables.md](docs/environment-variables.md); `tools-zen3\extra-env.txt` in the package sets them without editing the launcher.

---

## Credits and license

- **[larp-amd](https://github.com/iceboerg00/larp-amd)** by iceboerg00 and [contributors](https://github.com/iceboerg00/larp-amd/graphs/contributors): the base of this fork, and its launcher, AMD fixes and most of this page's troubleshooting.
- **[larp](https://github.com/larpcity/larp)** by larpcity and all contributors, including the authors of every upstream commit carried here (listed in [PERF.md](PERF.md)) and **Zeref** for the crowd and traffic density hooks; and the **[gamingwithhomie/larp](https://github.com/gamingwithhomie/larp)** fork.
- **[VIctory](https://github.com/Marvisak/VIctory)** by Marvisak and contributors, the base of larp.
- **[Darner](https://github.com/tyr0nsur/Darner)** (DualSense, button prompts, mouse camera) and **MrEikka/jaxe** (RX 6000 fixes).
- **[mimalloc](https://github.com/microsoft/mimalloc)** (Microsoft, MIT).
- The investigation and the changes in this fork were done with the help of Claude (Anthropic).

Licensed under **GPL-3.0-or-later**, like the original. See [LICENSE](LICENSE). Modified from larp-amd 4.6.1 between 8 and 12 December 2026 (GPL-3.0 section 5a); [PERF.md](PERF.md) lists every change.
