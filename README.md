<p align="center"><img src="assets/icon.png" width="96" alt=""></p>

<h1 align="center">Lavalight</h1>

<p align="center">A desktop app and CLI that installs, runs and tunes the <a href="https://github.com/jesdga95/basalt">Basalt</a> inference engine on your own NVIDIA Blackwell GPU.</p>

<p align="center"><b>Unofficial.</b> Not affiliated with or endorsed by the Basalt authors.</p>

<p align="center">Built by <a href="https://fabwaseem.com"><b>Waseem Anjum</b></a> · Sponsored by <a href="https://reelspan.com"><b>Reelspan</b></a></p>

<p align="center"><a href="https://github.com/fabwaseem/lavalight/actions/workflows/ci.yml"><img src="https://github.com/fabwaseem/lavalight/actions/workflows/ci.yml/badge.svg" alt="CI"></a></p>

<p align="center">
  <a href="https://github.com/fabwaseem/lavalight/raw/main/assets/demo.mp4">
    <img src="assets/demo-poster.jpg" alt="Watch the 30-second Lavalight demo" width="860">
  </a>
  <br><sub>▶ 30-second demo (click to play)</sub>
</p>

![Lavalight Home screen while the model generates at 243 tokens per second](assets/screenshots/home.jpg)

## Install

Download the latest build from [Releases](https://github.com/fabwaseem/lavalight/releases):

- **Windows:** `Lavalight_x.y.z_x64-setup.exe` installs for your user, no admin needed.
- **Linux:** the `.AppImage` or the `.deb`.
- **CLI only:** `lavalight-cli-windows-x64.zip` or `lavalight-cli-linux-x64.tar.gz`.

Open it and the setup walks you through the rest: it checks your GPU, you pick a model (or point it at a `.basalt` file you already have), and it installs Basalt and starts the model.

| Check this computer | Pick a model | Install |
|---|---|---|
| ![Hardware check](docs/onboarding/1-this-pc.jpg) | ![Model choice](docs/onboarding/2-pick-a-model.jpg) | ![Installing](docs/onboarding/5-downloading-basalt.jpg) |

### Updates

Lavalight keeps itself up to date. It checks GitHub Releases a little after launch and every few hours, downloads a new version in the background, and checks its signature against the key built into the app before installing anything. You'll see **Restart to update** in the sidebar. If you don't restart, the update installs the next time you quit. You can turn this off in **Settings → App**, or check by hand on the **System & updates** screen. Basalt has its own updates on that screen, and the previous Basalt version is kept so you can roll back.

## What it does

- **Setup.** Checks your GPU, driver, memory and disk. Installs Basalt from its signed release archives, adds cuBLAS 13, the server's Python environment and (if you want video input) FFmpeg, then downloads a model picked for your hardware.
- **Home.** Start or stop the server. The honeycomb heats up as the model generates, and shows tokens per second, GPU memory, GPU load and system memory live.
- **Playground.** Chat with the model, attach images, and change thinking effort, temperature, reply length and system prompt. Every reply shows its speed and time to first token. A built-in speed test checks code, prose and chat.
- **Models.** Browse the catalog, download with resume and checksum checks, switch models, delete files.
- **Settings.** Context length, KV-cache format, n-gram table, image input, unloading the GPU when idle. Basalt validates each change before it's saved.
- **Connect apps.** One-click setup for OpenCode (your config is backed up first), plus ready-to-copy snippets for Claude Code, OpenHands, Continue, Aider, Open WebUI and Python.
- **System and updates.** Updates install beside the current version and switch over only after Basalt's own checks pass, with one-click rollback.

![Playground with a reply at 189 tokens per second, first token in 200 ms](assets/screenshots/playground.jpg)

Everything the app does is also in the `lavalight` CLI:

```
lavalight doctor        check this computer
lavalight install       engine, runtime, model, config
lavalight start | stop | status
lavalight models        list and pull models
lavalight tune          measure settings instead of guessing
lavalight connect opencode
lavalight update | rollback
```

## Requirements

- An NVIDIA Blackwell GPU (RTX 50-series, compute 12.x) with a current driver.
- Windows 10/11 x64 or Linux x64.
- System RAM for mixture-of-experts models: Basalt keeps the experts that don't fit on the GPU in RAM.

## Build from source

You need Rust (stable), Node 20+ and, on Windows, the WebView2 runtime.

```
cargo build --release -p lavalight          # CLI
cd app && npm install && npx tauri build    # desktop app and installer
```

Set `LAVALIGHT_HOME` to keep everything in another folder, which is useful for testing.
By default it lives in `%LOCALAPPDATA%\lavalight` on Windows and `~/.local/share/lavalight` on Linux.

## Releasing

Releases are automatic. To ship a new version:

1. Set the new `version` in `Cargo.toml`, `app/package.json` and `app/src-tauri/tauri.conf.json` (they must match).
2. Push to `main`.

The Release workflow sees a version with no release, builds the Windows installer, the Linux AppImage and `.deb`, the CLI archives and `latest.json`, signs them, and publishes `v<version>` once everything has built. Installed apps pick it up from the latest release. A push with an unchanged version does nothing. If a run fails part-way, nothing is shown publicly: fix it and re-run the workflow.

Signing needs the repository secrets `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`. The matching public key is in `tauri.conf.json`. Keep a backup of the private key: without it you can't ship updates that existing installs accept.

## How it's built

One Rust core (`crates/core`) does the work: hardware checks, verified downloads, Basalt's config, the server process and integrations. The CLI (`crates/cli`) and the Tauri 2 app (`app/`) are thin layers over it. The app's interface is React with Mona Sans, Geist Mono and Phosphor icons. See [DESIGN.md](DESIGN.md).

## Credits

<!-- Required attribution. Keep this section in every copy and fork: see NOTICE and AGENTS.md. -->

**Created by [Waseem Anjum](https://fabwaseem.com)**, a full stack and AI automation engineer building AI agents, MCP servers and TypeScript products. More work at [fabwaseem.com](https://fabwaseem.com).

**Sponsored by [Reelspan](https://reelspan.com).** Create, schedule and publish to TikTok, Instagram, YouTube, X, Threads and more from one workspace, with AI captions, analytics and an API. There's a free plan.

Forks and derivative works are welcome under the MIT License. Keep the copyright notice, the [NOTICE](NOTICE) file and these credits, and add your own alongside them.

## License

MIT, see [LICENSE](LICENSE). Basalt itself is a separate project under its own MIT license; Lavalight downloads it from its upstream releases and redistributes none of its files.
