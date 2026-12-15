# lavalight design

An unofficial installer and manager for the [Basalt](https://github.com/jesdga95/basalt) inference engine:
zero to chatting with one command, then start, stop, update and connect your tools.
Not affiliated with the Basalt authors.

## Goals

- One line from nothing to a running model:
  `irm https://…/install.ps1 | iex` (Windows) or `curl -fsSL https://…/install.sh | sh` (Linux).
- Uses Basalt's **signed release archives**: minisign signature of `release.json` checked against the pinned key, then each
  archive's SHA-256 against the manifest. Nothing is built from source, nothing unverified is unpacked.
- Fills in what an archive lacks: cuBLAS 13, the server's Python environment (via uv), and optionally FFmpeg for video.
- Settings chosen from the user's hardware (VRAM, RAM), with `tune` to measure instead of guess.
- `connect` writes correct configs for agent tools (the parts people get wrong, e.g. OpenHands needs `openai/<model>`).
- Updates never leave a broken install: new versions go to their own folder, switch only after `basalt doctor` passes.

## Non-goals (v1)

- Building Basalt from source. Converting models.
- Hosting or mirroring any third-party binary: everything is fetched from its upstream at install time.

## Commands

| Command | Does |
|---|---|
| `lavalight doctor` | GPU, compute capability, driver, VRAM, RAM, disk, cuBLAS, installed engine; one line per check with its fix |
| `lavalight install [--version X] [--model qwen4] [--video]` | Engine + cuBLAS + Python env (+ FFmpeg) + a model + config + shortcuts |
| `lavalight start` / `stop` / `status` | Run the server in the background, stop it, show health/model/ctx/port |
| `lavalight update` | Install the newest release beside the current one, check it, switch; the old one stays for `rollback` |
| `lavalight rollback` | Switch back to the previous engine version |
| `lavalight models` / `pull <name>` | List known packs and installed files; resumable, SHA-checked download from Hugging Face |
| `lavalight tune` | Measure decode speed for candidate settings and keep the fastest that fits |
| `lavalight connect <tool>` | `opencode`, `openhands`, `claude-code`, `continue`, `openwebui`: write or print its config |
| `lavalight shortcuts` | Desktop + Start Menu (Windows) / `.desktop` entry (Linux) |
| `lavalight uninstall` | Remove everything lavalight created (models kept unless `--models`) |

## Layout

Everything lives under one root, `%LOCALAPPDATA%\lavalight` on Windows and `~/.local/share/lavalight` on Linux:

```
lavalight/
  engines/v0.8.0/        unpacked release archive (bin/, serve/, .venv/ …)
  engines/current        text file naming the active version (no symlinks: Windows needs admin for those)
  runtime/cublas/        cublas64_13.dll, cublasLt64_13.dll (Windows; from NVIDIA's nvidia-cublas wheel)
  runtime/ffmpeg/        shared FFmpeg DLLs (optional)
  runtime/uv/            uv, if the machine has none
  models/                .basalt packs
  config.json            Basalt v2 config written by lavalight
  state.json             pid, port, versions
  logs/server.log
```

## Sources (all upstream, fetched at install time)

| What | From |
|---|---|
| Engine | `github.com/jesdga95/basalt` releases, `release.json` + `.minisig` (key pinned in the binary) |
| cuBLAS 13 | PyPI `nvidia-cublas` wheel (NVIDIA's own package), only the two DLLs extracted; skipped when the system has them |
| uv | `github.com/astral-sh/uv` releases; skipped when `uv` is on PATH |
| FFmpeg (opt-in) | `github.com/BtbN/FFmpeg-Builds` LGPL shared build |
| Models | Hugging Face (`jesdga/*-Basalt` repos) |

## Desktop app

A Tauri 2 app (`app/`) over the same core: every screen calls core functions through Tauri commands, so the CLI and
the app can never disagree. The window is frameless with its own title bar, and the app lives in the tray.

**Look.** Dark basalt surfaces (#121418 base, #191c21 / #20242a / #2a2f36 raised) with one heat colour range:
magma #ff5a22 → ember #ffa33a → gold #ffd98a, used only for live state and the main action. A light theme follows
the system setting.

**Type and icons.** Mona Sans (variable weight and width) for UI and display, Geist Mono for code and endpoints,
Phosphor icons (regular, duotone when active). All bundled through Fontsource and npm, so nothing loads at runtime.

**The signature.** `LavaField` (`app/src/lava.tsx`) draws a honeycomb of basalt column tops on a canvas. It is
dark when the server is off, a warm front sweeps across it while weights load, the core breathes when idle, and the
glow spreads with tokens per second while generating. It's throttled to 30 fps, pauses when the window is hidden,
and drops to 2 fps when reduced motion is on.

**Components** (`app/src/ui.tsx`): segmented control with a sliding thumb, slider with tick labels, switch, hex
pips meter, copy field, sparkline, title bar.

## Crates

clap (CLI), ureq (HTTP, rustls), serde/serde_json, sha2, minisign-verify, zip, flate2 + tar (Linux archives),
indicatif (progress), dirs, anyhow. Small, synchronous, no async runtime.
