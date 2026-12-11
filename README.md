# larp-amd

> **larp-amd-zen3-perf** is a fork of larp-amd 4.6.1 with CPU performance changes and PC-style mouse and keyboard, tuned and measured on a Ryzen 5 5600 (Zen 3) with an RX 9070 XT. For what changed, why, measurements and credits, see **[PERF.md](PERF.md)**. All credit for larp and larp-amd goes to their authors, listed below.
>
> **[⬇ Download the latest release of this fork](https://github.com/anxity-stack/larp-amd-zen3-perf/releases/latest)** (v4.6.1-zen3perf.6). It's the whole package, in two builds:
> - **`-zen3`** for Ryzen 5000 desktop and newer;
> - **`-x86-64-v3`** for every other CPU with AVX2 (Intel 4th generation and newer, older Ryzen).
>
> Unpack it into a new folder and start **`larp-launcher.exe`**. The launcher finds newer releases of this fork and installs them, keeping your settings, keys, saves and shader cache.
>
> **What this fork adds:**
> - **Faster:** a profile-guided (PGO) build trained on real play, mimalloc, `LARP_SLEEP0`, and 45 upstream larp performance and stability commits.
> - **Crowd and traffic density** in the F10 menu: the biggest gain on a CPU-bound PC.
> - **Mouse and keyboard with GTA V's PC keys:** a raw-input mouse camera, separate sensitivities, wheels you can steer with the mouse, plane keys and hotwiring with the mouse. See [docs/controls-and-input.md](docs/controls-and-input.md).
> - **F9 performance panel** with a CPU load row (the busiest thread versus the GPU tells you which one is the limit).
> - **A new launcher** with Play, Graphics, Controls, Problems and Changelog pages, and updates.
>
> **Performance review** (Ryzen 5 5600, RX 9070 XT, 32 GB DDR4; 9 December 2026)
>
> | Leonida Keys, ~12 min each | Normal density | `LARP_CROWD_DENSITY` / `LARP_TRAFFIC_DENSITY` = 0.6 |
> |---|---|---|
> | fps | 21.9 | **27.6 (+26%)** |
> | Median frame time | 45.6 ms | **36.2 ms** |
> | Slowest quarter (p75) | 54.6 ms | **39.5 ms** |
>
> - At normal density this build is about **5–10% faster than larp-amd 4.6.1** at the same draw count (mimalloc and `LARP_SLEEP0=switch` did most of that).
> - Lower density is the biggest gain: the game's own pedestrian and traffic simulation is the largest CPU cost, so streets get emptier but frames get faster and smoother.
> - **Profile-guided build (PGO):** larp needs about 8.5% less CPU; heavy scenes (10k+ draws) run 5–12% faster.
> - **v4.6.1-zen3perf.6** (11 December 2026): in busy city scenes (10,000+ draws) 24.7 fps against 23.9, and the slowest 10% of moments at 24.7 fps instead of 19.1.
> - Where the GPU is at 98–100% in the F9 panel, a faster CPU or lower CPU settings won't help; lower the upscaler mode or resolution instead.
> - A few sessions on one PC: indicative, not a benchmark.
>
> Problems with this fork's builds: [this fork's issues](https://github.com/anxity-stack/larp-amd-zen3-perf/issues). The rest of this page is larp-amd's own README.

larp is a compatibility layer that runs Xbox Series titles natively on Windows, from files you supply. **larp-amd** is a fork of it that runs well on **AMD Radeon** cards (RX 6000, RX 7000, RX 9000), and it works on NVIDIA and Intel too.

**This repository contains no game files, code or assets.** You supply your own. larp-amd is not affiliated with or endorsed by any game developer or publisher.

**[⬇ Download the latest release](https://github.com/iceboerg00/larp-amd/releases/latest)** — one zip, ready to run.

---

## Quick start

1. **Unpack** the zip into a new, empty folder. Updating? Use a new folder too and copy your old `data\` folder into it (your saves and settings).
2. **Open `launcher.cmd`.**
3. On the **Start** tab: **Browse...** to the folder with your files, then press **"Use the recommended settings for this PC"**.
4. Press **Start game**.

The first start builds the shaders for your card once. That takes 10–30 minutes, and the panel at the top counts it; nothing is frozen. Later starts take seconds.

While running: **F10** opens the graphics settings (the same as the launcher's Graphics tab), **F9** shows the frame rate and memory use.

| Your card | Console the launcher picks |
|---|---|
| 12 GB or more | Xbox Series X: the full picture |
| 8–10 GB | Xbox Series S: lower detail, textures one level down |

Laptops and PCs with a CPU's built-in graphics: in **Windows Settings → System → Display → Graphics**, set `bin\larp.exe` to **High performance**.

---

## The launcher

| Tab | What is there |
|---|---|
| **Start** | Folder with your files, recommended settings for your PC, console, language |
| **Graphics** | Resolution (ultrawide included), display, frame-rate cap, upscaler, frame generation, low latency, detail |
| **Controls** | Mouse and keyboard, button prompts (key caps, PlayStation, Xbox), your keys |
| **Problems** | One fix per symptom, expert settings apart, one button back to the defaults |

Every setting says what it does under it. Options that do nothing on your card are hidden.

**Frame generation:** Intel XeSS 2x by default, on every card. FSR 2x is one pick away and is then paced by AMD's own swap chain.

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

**Reporting a bug:** in the launcher press **"Zip logs for a report"** (your Windows user name is taken out) and attach the zip to an [issue](https://github.com/iceboerg00/larp-amd/issues), with your card, driver version, CPU, RAM and the console you play as.

> ⚠️ **Never run commands or scripts posted in issue comments**, especially lines with `iex`, `irm` or `powershell`. Bot accounts post malware here disguised as fixes. Real fixes come in a release.

---

## Building from source

Windows 10/11 x64, Rust (`rust-toolchain.toml` picks the version), Visual Studio 2022 C++ build tools and the Windows SDK (`dxc.exe`).

```powershell
cargo build --release -p larp
```

Copy `target\release\larp.exe` into the `bin\` folder of a release package. Every `LARP_*` switch is listed in [docs/environment-variables.md](docs/environment-variables.md).

---

## Credits and license

- **[larp](https://github.com/larpcity/larp)** and the **[gamingwithhomie/larp](https://github.com/gamingwithhomie/larp)** fork this one builds on, with their contributors.
- **[VIctory](https://github.com/Marvisak/VIctory)** by Marvisak and contributors, the base of larp.
- **[Darner](https://github.com/tyr0nsur/Darner)** (DualSense, button prompts, mouse camera) and **MrEikka/jaxe** (RX 6000 fixes).
- Everyone whose pull requests are in larp-amd: see the [contributors](https://github.com/iceboerg00/larp-amd/graphs/contributors) and each release's notes.

Licensed under **GPL-3.0-or-later**. See [LICENSE](LICENSE).
