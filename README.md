# Pokémon Alpha Sapphire — Native PC Remake (BlueOrb)

[![Build & Release](https://github.com/Louka2b/BlueOrb/actions/workflows/ci.yml/badge.svg)](https://github.com/Louka2b/BlueOrb/actions/workflows/ci.yml)
[![Latest Release](https://img.shields.io/github/v/release/Louka2b/BlueOrb?label=Latest%20Release&color=38BDF8)](https://github.com/Louka2b/BlueOrb/releases/latest)
[![Platforms](https://img.shields.io/badge/Platforms-macOS%20ARM64%20%7C%20Windows%20x64%20%7C%20Linux%20x64-0E3B68)](https://github.com/Louka2b/BlueOrb/releases/latest)

<a href="https://recomplauncher.com/game/blueorb"><picture><source media="(prefers-color-scheme: dark)" srcset="https://recomplauncher.com/assets/press/launcher/badge-light.svg"><img alt="Get it on RecompLauncher" src="https://recomplauncher.com/assets/press/launcher/badge-dark.svg" height="48"></picture></a>

**Pokémon Alpha Sapphire** native PC remake & static AOT port (**BlueOrb**) — compiles your own decrypted Nintendo 3DS `.3ds` copy (*CTR-P-ECLA*, Rev 2 / Update 1.4) into a **native desktop game** for **macOS Apple Silicon (`ARM64`)**, **Windows (`x86_64`)**, and **Linux (`x86_64` / Steam Deck)** with HD 3D graphics, true Ultrawide, modern controller support, and zero emulator or terminal required.

> **100% Legal Distribution** — This repository and its Releases contain **zero** ROM bytes, game code, sprites, music, or copyrighted Nintendo / Pokémon / Game Freak assets. You supply your own legally dumped, decrypted `.3ds` ROM on first launch.

---

## Quick Start

1. **Download the latest build** from **[GitHub Releases](https://github.com/Louka2b/BlueOrb/releases/latest)**:
   - **Windows (`x64`)**: `BlueOrb-Windows-x64.exe` — portable single-file executable; download and run directly (or `BlueOrb-Windows-x64.zip`, the same program in a zip).
   - **macOS (`ARM64` M1–M5)**: `BlueOrb-macOS-AppleSilicon.dmg` — open the DMG and **drag `BlueOrb` into `Applications` first**. On first launch from `Applications`, if macOS shows *"BlueOrb Not Opened"*, click **Done** (do **not** click *Move to Trash*), then open **System Settings → Privacy & Security**, scroll down, and click **Open Anyway**.
   - **Linux (`x64` / Steam Deck)**: `BlueOrb-Linux-x86_64.AppImage` — run `chmod +x BlueOrb-Linux-x86_64.AppImage && ./BlueOrb-Linux-x86_64.AppImage`.
2. **First Launch**:
   - Click **Browse…** (or drag and drop your decrypted `.3ds` / `.cci` ROM onto the launcher window).
   - *(Optional)* Open **Settings** before compiling to configure controls, video options, or optional ROM enhancements.
   - Click **Play** — BlueOrb automatically fetches a portable `zig cc` compiler if needed, statically compiles your ROM into native machine code, updates the app icon to your ROM's icon, and launches straight into the game.
3. **Every Launch After**:
   - Open **BlueOrb** to boot straight into Pokémon Alpha Sapphire. Your save files are always preserved across updates and recompilations.

---

## Key Features

### Graphics & Display
- **Native HD 3D Rendering**: Internal resolution scaling up to `4K+` (`8x` supported), real-time `4x Smooth-xBR` texture upscaling, `16x` anisotropic filtering, and optional **No Outlines (HD)** toggle.
- **True Hor+ Ultrawide (`5:3`, `16:9`, `21:9`, `32:9`)**: Unstretched widescreen/ultrawide 3D rendering with properly proportioned 2D battle HUD sprites and an automatic ORAS frustum-culling fix so doors, props, and NPCs stay visible at the edges of ultrawide screens.
- **Smooth 2x Frame Interpolation**: Optional 60 Hz frame interpolation with UV-atlas and multi-texture guards to prevent flickering or texture glitches on Pokémon and NPC models.
- **Detachable Dual Windows (`F7`)**: Pop the bottom touch screen into a second independent window with zero-copy shared GPU rendering and mouse touch support.

### Controls & Hardware Support
- **Automatic Controller Detection & Interactive Schematic**: Plug-and-play detection with real-time hot-plugging and tailored schematics/glyphs for **Xbox**, **PlayStation (DualSense / DualShock 4)**, **Nintendo Switch Pro / Joy-Con**, **Steam Deck**, **Steam Controller (2026 Triton / v2)**, plus a neutral generic fallback.
- **Native macOS & HID Bridges**: Built-in macOS `GameController.framework` bridge (including Xbox Elite Series 2 support) and native Steam Controller HID support.
- **Full Key & Button Remapping**: Remap every keyboard key, gamepad button, stick deadzone, vibration intensity, and shortcut directly from the pre-launch launcher or in-game **Settings** menu.

### Optional ROM Enhancements & QoL
- **Official Game Update 1.4 (`.cia`) Support**: Attach your decrypted Nintendo 3DS Update 1.4 `.cia` directly from the launcher (`+ Update .cia (1.4)` or drag-and-drop) before compiling — includes `No Outlines (HD)` and Ultrawide frustum-culling support for both Rev 2 and Update 1.4. *(Note: Nintendo discontinued the official 3DS online servers — GTS, Wonder Trade, Game Sync, Mystery Gift — in April 2024.)*
- **Compile-Time ROM Mods**: Optionally include **Omega Ruby exclusive Pokémon** and/or **replace trade evolutions with level-up evolutions** before recompiling (saves stay 100% compatible).
- **Automatic In-Place Updates**: Checks GitHub Releases (`update-manifest.json`) on startup, verifies SHA-256 checksums, swaps only the launcher binary/bundle automatically, and preserves your saves and ROM configuration.
- **Discord Rich Presence**: Zero-setup Discord status showing Pokémon Alpha Sapphire artwork and live activity, with a direct link to this repository.
- **Cache Management**: Remove temporary build artifacts anytime from the launcher or in-game settings without touching your saves.

---

## Default Hotkeys

All shortcuts can be customized in **Settings → Controls → Keyboard & Shortcuts**.

| Key | Action |
| :--- | :--- |
| **`F1`** / **`Esc`** | Open / Close Settings & Save States menu |
| **`F5` / `F8`** | Quick Save State / Quick Load State |
| **`F6`** | Cycle Aspect Ratio (`5:3` → `16:9` → `21:9` → `32:9`) |
| **`F7`** | Detach / Re-attach Second Screen Window |
| **`F9`** | Cycle Screen Layout |
| **`F10`** | Swap Top / Bottom Screens |
| **`F11`** | Toggle Fullscreen |

---

## Building from Source (Developers)

### macOS (Makefile)

```bash
make install   # Full incremental build + install into /Applications/BlueOrb.app
make fast      # Fast rebuild of zakuro only + install into /Applications/BlueOrb.app
make test      # Run unit tests
```

### Cross-Platform CLI

```bash
# Build the 100% legal standalone BlueOrb GUI app (no ROM required) in dist/:
./blueorb release          # macOS / Linux
.\blueorb.ps1 release      # Windows PowerShell
```

---

## Feedback & Bug Reports

Found a bug or have a suggestion? Open an issue on **[GitHub Issues](https://github.com/Louka2b/BlueOrb/issues)** or reach out on Discord: **`louka2b`**.
