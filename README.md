<div align="center">

<p>
  <a href="https://github.com/Louka2b/BlueOrb">
    <img src="docs/assets/hero-banner.svg" alt="BlueOrb — Native Static-Recompiled Pokémon PC Port, Launcher & Offline Bank" width="100%">
  </a>
</p>

<p>
  <a href="https://github.com/Louka2b/BlueOrb/stargazers"><img src="https://img.shields.io/github/stars/Louka2b/BlueOrb?style=for-the-badge&color=FFCC00&labelColor=0E1424&logo=github" alt="GitHub Stars"></a>
  <a href="https://github.com/Louka2b/BlueOrb/releases"><img src="https://img.shields.io/github/downloads/Louka2b/BlueOrb/total?style=for-the-badge&color=30D158&labelColor=0E1424" alt="Downloads"></a>
  <a href="https://github.com/Louka2b/BlueOrb/releases/latest"><img src="https://img.shields.io/github/v/release/Louka2b/BlueOrb?style=for-the-badge&color=0A84FF&labelColor=0E1424&label=Release" alt="Latest Release"></a>
  <a href="https://github.com/Louka2b/BlueOrb/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/Louka2b/BlueOrb/ci.yml?style=for-the-badge&labelColor=0E1424&label=CI" alt="Build Status"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-CC%20BY--NC%204.0-5E5CE6?style=for-the-badge&labelColor=0E1424" alt="CC BY-NC 4.0"></a>
</p>

<p>
  <img src="https://img.shields.io/badge/Windows_x64-0078D6?style=flat-square&logo=windows&logoColor=white" alt="Windows">
  <img src="https://img.shields.io/badge/macOS_Apple_Silicon-1D1D1F?style=flat-square&logo=apple&logoColor=white" alt="macOS">
  <img src="https://img.shields.io/badge/Linux_%2F_Steam_Deck-1A9FFF?style=flat-square&logo=steamdeck&logoColor=white" alt="Linux & Steam Deck">
  <img src="https://img.shields.io/badge/20_Playable_Games-30D158?style=flat-square" alt="20 Playable Games">
  <img src="https://img.shields.io/badge/GBA_Gen_3-BETA-EB8A12?style=flat-square" alt="GBA Beta">
</p>

<p>
  <a href="https://recomplauncher.com/game/blueorb">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="https://recomplauncher.com/assets/press/launcher/badge-light.svg">
      <img alt="Get it on RecompLauncher" src="https://recomplauncher.com/assets/press/launcher/badge-dark.svg" height="46">
    </picture>
  </a>
</p>

<p>
  <a href="#native-engines"><strong>Engines</strong></a> &nbsp;·&nbsp;
  <a href="#offline-pokémon-bank"><strong>Pokémon Bank</strong></a> &nbsp;·&nbsp;
  <a href="#quick-start"><strong>Download</strong></a> &nbsp;·&nbsp;
  <a href="#supported-games"><strong>Supported Games (20)</strong></a> &nbsp;·&nbsp;
  <a href="#default-hotkeys"><strong>Hotkeys</strong></a> &nbsp;·&nbsp;
  <a href="#faq"><strong>FAQ</strong></a> &nbsp;·&nbsp;
  <a href="#building-from-source"><strong>Build</strong></a> &nbsp;·&nbsp;
  <a href="https://github.com/Louka2b/BlueOrb/issues"><strong>Issues</strong></a>
</p>

</div>

> [!IMPORTANT]
> **100% Legal Zero-ROM Distribution** — This repository and its Releases contain **zero** ROM bytes, BIOS dumps, game code, sprites, boxart, music, or copyrighted Nintendo / Pokémon / Game Freak assets. You must supply your own legally dumped, decrypted `.gb`, `.gbc`, `.gba`, or `.3ds` ROM(s). Boxart covers are optionally fetched client-side from public community metadata (GameTDB / libretro-thumbnails) or loaded from your local `covers/` folder.

---

## Native Engines

<p align="center">
  <img src="docs/assets/showcase-engines.svg" alt="BlueOrb Native Static Recompilation Engines — GB/GBC, GBA BETA & 3DS HD" width="100%">
</p>

- **100% Bundled Offline** — Every release archive (`.exe`, `.zip`, `.dmg`, `.AppImage`) ships with `gbrecomp`, `gba-recomp`, runtime libraries, and `gamedb.sqlite` pre-bundled — zero external compilers or runtime downloads needed.
- **Zero-Setup UX** — Drag & drop any `.gb`, `.gbc`, `.gba`, `.3ds`, or `.cia` file directly onto BlueOrb; hot-plug controller blueprints for **Xbox, PlayStation, Switch Pro, Steam Deck & Steam Controller**; Portable/Custom storage modes; Discord Rich Presence; and SHA-256 verified auto-updates.

---

## Offline Pokémon Bank

<p align="center">
  <img src="docs/assets/showcase-bank.svg" alt="BlueOrb Offline Cross-Gen Pokémon Bank & 3DS-Style Hexagonal Stat Radar" width="100%">
</p>

- **20-Title Cross-Gen Transfers** — Move PC Box Pokémon seamlessly across **Gen 1** (`.sav` active box `0x30C0`), **Gen 2** (`.sav` 14 boxes), **Gen 3 GBA** (`128 KB` Flash `.sav` 14 boxes with `PK3` encryption & Hoenn species mapping), **Gen 6**, and **Gen 7** — your active Party/Team is never touched.
- **Safety First** — Verifies save checksums (CRC-16 / Gen 3 section sums / Gen 7 MemeCrypto) before every write, keeps automatic `.bank.bak` backups, and includes an interactive **Backward-Transfer Conflict Resolver** (species, forms, items, moves, abilities).

---

## Quick Start

Install and keep BlueOrb updated automatically via **[RecompLauncher](https://recomplauncher.com/game/blueorb)**, or download the all-in-one standalone release for your OS:

| Platform | Download | Setup |
| :--- | :--- | :--- |
| **Windows (`x64`)** | [`BlueOrb-Windows-x64.exe`](https://github.com/Louka2b/BlueOrb/releases/latest/download/BlueOrb-Windows-x64.exe) · [`.zip`](https://github.com/Louka2b/BlueOrb/releases/latest/download/BlueOrb-Windows-x64.zip) | Portable single-file executable (recompilers embedded) — double-click to launch. |
| **macOS (`Apple Silicon`)** | [`BlueOrb-macOS-AppleSilicon.dmg`](https://github.com/Louka2b/BlueOrb/releases/latest/download/BlueOrb-macOS-AppleSilicon.dmg) | Drag **`BlueOrb`** into **`Applications`**, then launch *(see note below)*. |
| **Linux (`x64` / Steam Deck)** | [`BlueOrb-Linux-x86_64.AppImage`](https://github.com/Louka2b/BlueOrb/releases/latest/download/BlueOrb-Linux-x86_64.AppImage) | `chmod +x BlueOrb-Linux-x86_64.AppImage && ./BlueOrb-Linux-x86_64.AppImage` |

<details>
<summary><strong>macOS first-launch note (Gatekeeper)</strong></summary>

1. Drag **`BlueOrb`** into **`Applications`** first (do not launch from inside the DMG).
2. If macOS displays *"BlueOrb Not Opened"*, click **Done** (do **not** click *Move to Trash*).
3. Open **System Settings → Privacy & Security**, scroll down, and click **Open Anyway**.

</details>

<details>
<summary><strong>First-launch walkthrough (ROMs, Updates &amp; Storage)</strong></summary>

1. **Add your ROM(s)** — Click any of the **20 playable game cards** or drag & drop your legally dumped `.gb`, `.gbc`, `.gba`, or `.3ds` file directly onto the launcher.
2. **Choose Storage Mode** — Pick **Portable Mode** (`./BlueOrbData`), **Default System Folder**, or any **Custom Folder**.
3. **Configure Per-Game Options (Right-Click)** — Attach optional 3DS `.cia` updates (*ORAS 1.4*, *X/Y 1.5*, *SM/USUM 1.2*), toggle **Version Exclusives**, **Trade Evolutions → Level Up**, **No Outlines (HD)**, or import a `.sav` directly for GB/GBC/GBA titles.
4. **Click Play** — BlueOrb compiles natively once, launches your game cleanly, and preserves your saves across all updates.

</details>

---

## Supported Games

| Generation | Titles | Status | Key Features |
| :--- | :--- | :---: | :--- |
| **GB · Gen 1** | **Red**, **Green (JP)**, **Blue**, **Yellow** | ✅ **Ready** | Static AOT C → SDL2 (`gb-recompiled`), **Super Game Boy colors & borders**, full APU audio, 5-tab pause menu, controller blueprint, Fast Forward toggle, 10 save states, Pokémon Bank (12 boxes · 20/box) |
| **GBC · Gen 2** | **Gold**, **Silver**, **Crystal** | ✅ **Ready** | Static AOT C → SDL2 (`gb-recompiled`), full GBC color, APU audio, MBC3 + RTC, 5-tab pause menu, controller blueprint, Fast Forward toggle, Pokémon Bank (14 boxes · 20/box) |
| **GBA · Gen 3** | **Ruby**, **Sapphire**, **FireRed**, **LeafGreen**, **Emerald** | 🧪 **Beta** | Static AOT ARM7TDMI → C11 (`JRickey/gba-recomp`), built-in BIOS HLE, bundled offline, full controller support, `128 KB` Flash `.sav` persistence, Pokémon Bank (14 boxes · 30/box) |
| **3DS · Gen 6** | **Pokémon X**, **Pokémon Y** | ✅ **Ready** | v1.0 & Update 1.5, 4K / Ultrawide, No Outlines (HD), Trade Evos → Level Up, Save Language Sync (`SAV6XY`), GameBanana Mods, Pokémon Bank (31 boxes · 30/box) |
| **3DS · Gen 6** | **Omega Ruby**, **Alpha Sapphire** | ✅ **Ready** | Rev 2 & Update 1.4, 4K / Ultrawide, No Outlines (HD), OR+AS Exclusives, Trade Evos → Level Up, Save Language Sync (`SAV6AO`), GameBanana Mods, Pokémon Bank (31 boxes · 30/box) |
| **3DS · Gen 7** | **Pokémon Sun**, **Pokémon Moon** | ✅ **Ready** | v1.0 & Update 1.1/1.2, 4K / Ultrawide, 60 FPS, No Outlines (HD), Trade Evos → Level Up, Save Language Sync (`SAV7SM`), GameBanana Mods, Pokémon Bank (32 boxes · 30/box) |
| **3DS · Gen 7** | **Ultra Sun**, **Ultra Moon** | ✅ **Ready** | v1.0 & Update 1.2, 4K / Ultrawide, 60 FPS, No Outlines (HD, requires Update 1.2), Trade Evos → Level Up, Save Language Sync (`SAV7USUM`), GameBanana Mods, Pokémon Bank (32 boxes · 30/box) |
| **Pokémon Bank** | **Offline Cross-Gen Storage** | ✅ **Ready** | 100 local Bank boxes across **all 20 playable titles** (Gen 1/2/3/6/7), categorized visual game selector, 3DS-style **Hexagonal Stat Radar**, conflict resolver & `.bank.bak` backups |
| **DS · Gen 4–5** | *Diamond → White 2* | 🚧 **WIP** | Shelf entries pinned at the bottom of the library |

---

## Default Hotkeys

Every shortcut can be customized in **Settings → Controllers** (or in-game via `Esc`).

| Key | Action |
| :--- | :--- |
| **`Esc`** / **`F1`** | Open / Close BlueOrb Pause Menu (Game, Video, Audio, Controllers, Cheats, General) |
| **`Tab`** | Toggle Fast Forward On / Off |
| **`F5`** / **`F8`** | Quick Save State / Quick Load State |
| **`F6`** | Cycle Aspect Ratio (`5:3` → `16:9` → `21:9` → `32:9`) |
| **`F7`** | Detach / Re-attach Second Screen Window (3DS) |
| **`F9`** / **`F10`** | Cycle Screen Layout / Swap Top & Bottom Screens (3DS) |
| **`F11`** | Toggle Fullscreen |

---

## FAQ

<details>
<summary><strong>Is BlueOrb an emulator?</strong></summary>

No. BlueOrb uses **static ahead-of-time (AOT) recompilation** — `3dsrecomp` + `zakuro` for 3DS ARM11 titles, `JRickey/gba-recomp` for GBA ARM7TDMI titles (Beta), and `arcanite24/gb-recompiled` for Game Boy / GBC SM83 titles — to translate your legally dumped ROM into native PC machine code once. After that first build, your game runs natively on your CPU and GPU.

</details>

<details>
<summary><strong>Can I transfer Pokémon between Gen 1, Gen 2, Gen 3 (GBA), Gen 6, and Gen 7?</strong></summary>

Yes! Open **Pokémon Bank** from the launcher to move Pokémon across all 20 supported games (your active Party/Team is never touched). BlueOrb automatically enforces each game's real box capacity (20/box for GB/GBC, 30/box for GBA & 3DS), computes authentic 3DS-style stat radar graphs when you click **See Stats**, handles cross-gen conversion (`PK1`/`PK2`/`PK3`/`PK6`/`PK7`), blocks incompatible species when transferring backward, and keeps `.bank.bak` backups.

</details>

<details>
<summary><strong>Are my saves safe across updates and recompilations?</strong></summary>

Yes. Auto-updates only replace the launcher binary, and both Pokémon Bank and Save Language Sync verify checksums before writing and keep automatic `.bak` backups.

</details>

---

## Building from Source

<details>
<summary><strong>Developer build instructions (macOS, Linux, Windows)</strong></summary>

```bash
# macOS (Makefile)
make install   # Full incremental build + install into /Applications/BlueOrb.app
make fast      # Fast incremental rebuild + install into /Applications/BlueOrb.app
make test      # Run unit tests

# Cross-Platform CLI (builds 100% legal standalone app in dist/)
./blueorb release          # macOS / Linux
.\blueorb.ps1 release      # Windows PowerShell
```

</details>

---

<p align="center">
  <img src="docs/assets/banner.jpg" alt="BlueOrb — Ocean & Volcano Original Artwork" width="100%">
</p>

## Credits, Feedback & License

- **Credits**: Built on top of [`3dsrecomp`](https://github.com/fearkov/3dsrecomp) / [`zakuro`](https://github.com/fearkov/zakuro), [`JRickey/gba-recomp`](https://github.com/JRickey/gba-recomp) (MIT / Apache-2.0), and [`arcanite24/gb-recompiled`](https://github.com/arcanite24/gb-recompiled) (MIT), with MIT controller artwork by AL2009man.
- **Support & Feedback**: Open an issue on **[GitHub Issues](https://github.com/Louka2b/BlueOrb/issues)**, message **`louka2b`** on Discord, or drop a **Star ⭐** on the repo!
- **License**: Free to use, modify, and share for non-commercial purposes under **[CC BY-NC 4.0](LICENSE)** — **include a link to this repository** and **do not sell or use commercially**.
