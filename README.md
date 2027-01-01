<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/brand/readme-banner-dark.png">
  <img alt="Kova Launcher — Play your Steam, GOG, and Epic libraries from the couch." src="assets/brand/readme-banner-light.png">
</picture>

> A controller-friendly launcher for your Steam, GOG, and Epic games on Linux and Windows.

![Latest release version](https://img.shields.io/badge/Version-0.0.2-success)
[![Issues](https://img.shields.io/github/issues/92181/kova-launcher)](https://github.com/92181/kova-launcher/issues)
[![Built with Rust](https://img.shields.io/badge/Built%20with-Rust-orange?logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Built with GPUI](https://img.shields.io/badge/Built%20with-GPUI-blue)](https://gpui.rs/)
![License](https://img.shields.io/github/license/92181/kova-launcher)

<a href="https://www.producthunt.com/products/kova-launcher?launch=kova-launcher&utm_source=badge-featured&utm_medium=badge" target="_blank"><img src="https://api.producthunt.com/widgets/embed-image/v1/featured.svg?post_id=1393922&theme=light" alt="Kova Launcher - Play your Steam, GOG, and Epic libraries from the couch. | Product Hunt" style="width: 250px; height: 54px;" width="250" height="54" /></a>

![Kova Launcher library](assets/screenshots/library.png)

## ✨ Features

- 🎮 **Unified library** across Steam, GOG, and Epic Games
- 🔍 **Local-first discovery**
  - 🧲 Steam libraries are discovered from local manifests, with an optional custom Steam path
  - 📦 GOG games are discovered and downloaded through `gogdl`
  - 🗂️ Epic Games titles are discovered through `legendary`; Unreal Engine plugins/marketplace assets are skipped
- 🧰 **Library tools**: search, favorites, hiding, installed/storefront filters, playtime sort, and artwork
- ⬇️ **Download manager**
  - 📊 GOG and Epic downloads with live progress, speed, ETA, pause/resume, and cancel
  - ℹ️ Steam downloads are shown as client-managed/read-only
  - 📥 Persistent download queue with configurable concurrency
- 🍷 **Proton/Wine compatibility**
  - 🧬 System Native, Wine, and Proton runners
  - ⚡ Proton-GE release fetcher and installer with live progress, architecture matching, and SHA512 verification
  - 🎛️ Per-game runner, Wine prefix, launch arguments, GameMode, MangoHud, and GOG cloud-save settings
  - 🧹 Manual library entry removal without uninstalling files
- 🕹️ **Gamepad-first UI**
  - 🧭 Spatial controller navigation and input mode detection
  - 🎮 Auto / Xbox / PlayStation / Steam Deck glyph styles
  - ⌨️ Keyboard shortcuts including Tab/Shift+Tab navigation, Ctrl+F search, and F11/Alt+Enter fullscreen
- ⚡ **Session controls** with power menu and safety confirmation when games/downloads are active

## 📋 Requirements

- 🦀 **Rust nightly** (configured via `rust-toolchain.toml`)
- 📦 Cargo
- 🐧 Linux with X11 or Wayland (primary target, including Steam Deck)
- 🧩 Optional runtime tools:
  - 🔐 `webkitgtk-6.0` for the embedded GOG/Epic sign-in window
  - 🛒 `gogdl` for GOG
  - 🗂️ `legendary` for Epic Games
  - 🚀 `umu-run` for launching Windows games with Proton
  - 🍷 `wine` if using a Wine runner
  - ⚡ `gamemoderun` and/or `mangohud` for optional wrappers

💡 Kova can download `gogdl`, `legendary`, and `umu-run` for you from **Settings → Storage & CLI Tools**.

## 🖥️ OS Compatibility

| OS | Status | Notes |
| --- | --- | --- |
| Linux (x86_64 / aarch64) | ✅ Primary | X11 and Wayland; full library, downloads, compatibility, and controller support |
| SteamOS / Steam Deck | ✅ Primary | Handheld and gamepad navigation, Proton-GE management, and session power controls |
| Windows | ✅ Secondary | Native launch and power code paths; Linux remains the primary platform |
| macOS | ❌ Not supported | No platform integration or runtime support |

## 📥 Installation

### Arch Linux (AUR / yay)

```bash
yay -S kova-launcher
```

### Ubuntu / Linux (AppImage)

Download `kova-launcher-<version>-x86_64.AppImage` from the release artifacts, then:

```bash
chmod +x kova-launcher-*.AppImage
./kova-launcher-*.AppImage
```

No apt repository or Snap installation is required.

### Windows

Download `kova-launcher-<version>-windows-x64.exe` from the release artifacts and run it.

## 🛠️ Build & Run

```bash
cargo build --release -p launcher-ui
./run.sh
```

Or directly:

```bash
cargo run --release -p launcher-ui
```

Run checks and tests:

```bash
cargo test --workspace
cargo check --workspace
```

The app stores runtime data under the platform data/config directories resolved for `deck-launcher`:

- ⚙️ Config: `~/.config/deck-launcher/config.toml`
- 💾 Data: `~/.local/share/deck-launcher/`
  - 📚 `library.redb` — library, playtime, downloads
  - 🧰 `bin/` — managed CLI tools (`gogdl`, `legendary`, `umu-run`)
  - 🧬 `runners/` — installed Proton-GE runners
  - 🍷 `prefixes/` — per-game Wine/Proton prefixes
  - 🎨 `artwork/` — cached cover/hero images
- 🔐 Auth files: `~/.config/deck-launcher/auth/`

Default game install roots:

- 📦 GOG: `~/Games/GOG`
- 🗂️ Epic Games: `~/Games/Epic`

🛠️ Paths can be changed in **Settings**.

## 🏪 Storefront Setup

1. Install `gogdl`, `legendary`, and `umu-run` from **Settings → Storage & CLI Tools** if they are not already installed or auto-detected.
2. Sign in to GOG and Epic Games in **Settings → Accounts & Sync**. Steam uses local discovery only and does not require an API key or Steam64 ID.
3. Sync your libraries from the Library screen. Set custom Steam paths or GOG/Epic install roots in **Settings** if needed.
4. Configure Proton/Wine, GameMode, and MangoHud defaults in **Settings → Compatibility**, then launch games from the Library or game detail screen.

## 🍷 Compatibility Setup

Windows games on Linux require Proton via `umu-run` or a Wine runner.

1. ⚙️ In **Settings → Compatibility**, install `umu-run` if missing.
2. 📥 Use **Fetch Latest Proton-GE Releases** to list available runners.
3. ⚡ Download a Proton-GE release for your architecture — Kova selects the matching asset and verifies its SHA512 checksum while streaming the download.
4. 🎮 Choose a default runner globally or override it per game from **Game Settings**.
5. 🎛️ GameMode and MangoHud can be enabled globally or per game when their binaries are installed.

## 🎮 Controls

- 🖱️ **Mouse / touch** — click cards, tabs, menus, and buttons
- ⌨️ **Keyboard**
  - ⬆️ Arrow keys — navigate
  - ⏎ Enter — confirm / launch
  - ↩️ Escape — back / open power menu from root
  - 🔄 Tab / Shift+Tab — cycle Library, Downloads, Settings, and Power
  - 🔍 Ctrl+F — focus library search
  - 🖥️ F11 / Alt+Enter — toggle fullscreen
- 🕹️ **Controller** — navigate with spatial grid/controller events; glyphs follow the selected style in Settings

## 🗂️ Workspace Layout

| Crate | Responsibility |
| --- | --- |
| `crates/launcher-core` | Config, models, paths, library index/store, playtime |
| `crates/launcher-stores` | Steam local discovery, GOG/Epic adapters, downloads, CLI tools |
| `crates/launcher-runner` | Runner discovery, Proton-GE install, launch commands, power actions |
| `crates/launcher-input` | Gamepad handling, input mapping, spatial navigation |
| `crates/launcher-ui` | GPUI application, views, theming, embedded assets |

## 📄 License

MIT License — see [LICENSE](LICENSE).

© 2026 Wolf Pieter Schulz & Contributors.
