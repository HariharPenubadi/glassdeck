# GlassDeck `v0.5.0`

**A local-first, monochrome Stream Deck & dual-PC command console for macOS, Windows, iOS, and Android.**

GlassDeck turns any spare iPhone or Android device into a dedicated, notch-safe, hardware-grade control surface that talks simultaneously to both a **MacBook** and a **Windows PC** over your local Wi-Fi—with zero cloud accounts, zero subscriptions, and zero background terminal windows.

---

## Highlights

- **Native Desktop Hub (Tauri v2):** Lightweight (`~8 MB`) menu bar app on macOS (`GlassDeck.app`) and system tray app on Windows (`GlassDeck.exe`). Uses each OS's native webview, boots silently at login, and floats cleanly over macOS Full-Screen Spaces without hiding the menu bar.
- **Single-Binary Production Server:** The Rust desktop app embeds the compiled React mobile console directly via `rust-embed` and serves it on port `8765`—no Vite dev server or extra terminals required.
- **Zero-Config LAN Mesh (`mDNS`):** Workstations automatically announce and discover each other over `_glassdeck._tcp.local.`. The desktop hub generates a single monochrome QR code encoding both hosts; scanning it once pairs the entire dual-host WebSocket mesh and self-heals via `/api/bootstrap` if your router changes DHCP IPs.
- **True 2-Way Discord Sync (macOS):** Uses native macOS Accessibility (`AXManualAccessibility` + `AXPress`) to read and toggle **Mute**, **Deafen**, and **Disconnect** directly in the background—no window flashing, no double-toggles, and real-time LED sync even when clicked with your mouse inside Discord.
- **Godot 4 Live Engine RPC:** Outbound `EditorPlugin` streams live scene name, FPS, node count, and running state every `0.5s`, and routes Play/Stop/Save/Viewport commands directly through `EditorInterface` so running games never steal focus from Stop.
- **Zero-FPS-Drop Game Mode (Windows):** Selecting `Win` reveals a dedicated **VALORANT** launch key on Core. When Valorant takes focus, the Windows agent automatically throttles background process scanning, disk checks, and media polling to near-0% CPU to prevent in-game FPS drops.
- **Optional LAN Token Lock:** Toggleable secret token baked into the pairing QR code to lock down `:8765` on shared or café Wi-Fi (while keeping `127.0.0.1` loopback open for local plugins like Godot).

---

## Design Language

Inspired by Braun, Teenage Engineering, and Leica industrial hardware:
- **Pure Monochrome Black & White:** Deep obsidian canvas (`#050506`), overhead silver studio light, ultra-fine SVG film grain, smoked-glass keycaps, and high-contrast inverted matte-white primary keys.
- **Adaptive Notch-Safe Layout:** Full 4-sided `env(safe-area-inset-*)` support for iPhone/Android PWAs in both landscape (slim `56px` left glass rail + top instrument bar) and portrait (compact dual-host telemetry cards + bottom dock).
- **Tactile Feedback:** Synthesized Web Audio API mechanical key clicks, 1.1s hold-to-confirm safety bars for destructive actions (`Lock Screen`, `Sleep Laptop`, `Disconnect`), and Screen Wake Lock.

---

## Console Pages (7 Modules + AOD)

1. **Core:** 1/4-width **Studio Media Monolith** (live YouTube/Spotify/Music artwork, grayscale ambient bleed, equalizer, transport controls) paired with a 3×3 hardware grid (`Vol Down/Mute/Up`, `Godot 4`, `DaVinci` or `VALORANT` on Win, `VS Code`, `Terminal`, `Screenshot`, `Lock Screen`).
2. **Godot:** Live Engine HUD (`scene`, `FPS`, `nodes`, `RUNNING/EDITOR`) + 12 keys (`Play Project`, `Play Scene`, `Stop Game`, `2D/3D/Script`, `Pause`, `Save All`, `Quick Open`, `Focus Mode`, `Undo`).
3. **Resolve (DaVinci):** Pointer-capture **Touch Jog-Wheel** (frame-by-frame scrubbing with click detents), `Blade Cut`, `Play/Stop`, `J/K/L` shuttle, `Ripple Del`, `Mark In/Out`, `Marker`, `Dissolve`, `Zoom In/Out`, `Undo`, and `Clip Inbox`.
4. **Discord:** Live 2-way synced voice HUD (`VOICE LIVE` / `SYNCED` / `MIC MUTED` / `DEAFENED`), inverted **Mute** & **Deafen** keys, 1.1s **Disconnect** hold key, `Answer/Decline Call`, `Toggle Cam`, `Jump to Call`, `Quick Switch`, `Inbox`, `Mark Read`, and `Open Discord`.
5. **System:** Live Mac & Windows CPU SVG sparklines, RAM, Uptime, Storage, Net I/O, and Top 6 Processes with 1-tap `Kill Process` (auto-paused in Windows Game Mode).
6. **Bridge:** Universal Dual-PC Clipboard Relay (Pull/Push/Paste between Mac & Windows), **LAN Clip Drop** (up to `512 MB` multipart upload into `~/GlassDeck/Inbox/`), and Free Web AI Prompt Packers (`Debug GDScript`, `Code Review`, `Moto Reel Hook`, `Startup Roast`) + `Claude Web` & `Gemini Web` launchers.
7. **Desk:** Studio Pomodoro Timer (`5/25/50m`), `YouTube`, `Sleep Laptop` hold-key, and **Idea Vault** Markdown logger (`~/GlassDeck/notes.md` tagged `Startup`, `Game`, or `Reel`).
8. **Always-On Display (AOD):** Pure-black minimal clock with live Mac & Windows CPU/RAM readout.
9. **Auto Context-Switching (`AUTO`):** Automatically jumps to `Godot`, `Resolve`, or `Discord` when the active host's foreground app matches.

---

## Architecture & Tech Stack

| Layer | Technologies | Role |
| :--- | :--- | :--- |
| **Desktop Hub** | **Tauri v2**, React 19, TypeScript, Tailwind CSS v4, `motion`, `qrcode`, `tauri-plugin-autostart`, `tauri-plugin-positioner`, `tauri-plugin-single-instance` | Native macOS menu bar & Windows system tray app embedding the Rust agent, live telemetry, QR pairing, and system toggles. |
| **Core Agent** | **Rust (2024)**, `axum 0.8` (`ws`, `multipart`), `tokio`, `sysinfo 0.40`, `enigo 0.6`, `arboard 3.6`, `rust-embed`, `mdns-sd` | Cross-platform HTTP/WebSocket server on `:8765`, static PWA host, mDNS mesh discovery, and OS action executor. |
| **macOS Native** | CoreFoundation / ApplicationServices FFI (`AXUIElement`), AppKit popover FFI, `media-control`, `osascript`, `pmset`, `screencapture` | 2-way Discord Accessibility sync, Full-Screen floating popover, Now Playing + artwork, active app detection. |
| **Windows Native** | `windows-sys 0.59`, `windows 0.62` (WinRT GSMTC), `base64` | Zero-install Now Playing + artwork, active window detection, Valorant multi-drive launcher & FPS Guard. |
| **Mobile Deck UI** | React 19, TypeScript, Vite, Tailwind CSS v4, `motion/react`, `lucide-react` | Installable full-screen PWA served directly from `:8765` with URL auto-pairing and `/api/bootstrap` self-healing. |
| **Godot 4 Bridge** | GDScript `@tool extends EditorPlugin` (`WebSocketPeer`) | Connects outbound to `ws://127.0.0.1:8765/ws` for live telemetry and `EditorInterface` RPC. |

---

## Repository Structure

```text
glassdeck/
├── apps/
│   ├── agent/                      # Reusable Rust engine (lib.rs + CLI main.rs)
│   │   ├── Cargo.toml
│   │   └── src/
│   │       ├── lib.rs              # Axum server, rust-embed, mDNS mesh, Game Mode, telemetry
│   │       ├── discord_mac.rs      # Pure-Rust macOS Accessibility 2-way Discord bridge
│   │       └── main.rs             # Optional standalone CLI runner
│   ├── deck-ui/                    # Mobile PWA console (compiled to dist/ and embedded)
│   │   ├── public/manifest.json
│   │   └── src/
│   │       ├── App.tsx             # 7-page adaptive monochrome console
│   │       ├── index.css           # Monochrome smoked-glass design tokens + .safe-shell
│   │       ├── hooks/useDualHost.ts# Dual-host WS mesh, QR pairing, /api/bootstrap, Wake Lock
│   │       └── components/
│   │           ├── HardwareTiles.tsx
│   │           └── MediaPlayerCard.tsx
│   └── desktop/                    # Tauri v2 Menu Bar / System Tray Desktop Hub
│       ├── scripts/gen-icons.mjs   # Supersampled procedural hardware app & tray icons
│       ├── src/                    # Monochrome tray popover UI (Overview, Pair QR, System)
│       └── src-tauri/
│           ├── Info.plist          # macOS LSUIElement (no Dock icon)
│           ├── tauri.conf.json
│           └── src/
│               ├── lib.rs          # Embedded agent, tray, autostart, IPC commands
│               ├── macos_popover.rs# Native AppKit Full-Screen overlay & positioning
│               └── main.rs         # Windows zero-console entrypoint
└── plugins/
    └── glassdeck_bridge/           # Godot 4 EditorPlugin
        ├── plugin.cfg
        └── glassdeck_bridge.gd
```

**Host Data Directory (`~/GlassDeck/`):**
- `~/GlassDeck/config.json` — Local LAN Lock state & secret token.
- `~/GlassDeck/notes.md` — Idea Vault Markdown append log.
- `~/GlassDeck/Inbox/` — LAN Clip Drop upload destination.

---

## HTTP & WebSocket Protocol (`:8765`)

- `GET /` — Serves the embedded mobile PWA (`apps/deck-ui/dist/`).
- `GET /ws` — Bidirectional WebSocket stream (supports `?token=<secret>` when LAN Lock is enabled).
- `GET /api/bootstrap` — Returns host OS, WebSocket URL, and mDNS-discovered LAN peers for zero-config PWA self-healing.
- `POST /api/action/{id}` — One-`curl` webhook trigger for any action ID.
- `POST /api/upload` — Multipart file upload (up to `512 MB`) into `~/GlassDeck/Inbox/`.

---

## Building From Source

### Prerequisites
- **Rust** `1.90+` (edition `2024`)
- **Node.js** `20+` & **pnpm**
- **macOS only:** `brew install media-control` (for Now Playing metadata & album art)

### macOS (`GlassDeck.app`)
```bash
# 1. Build the mobile PWA bundle so Rust embeds it
cd apps/deck-ui && pnpm install && pnpm build

# 2. Build the standalone macOS .app
cd ../desktop && pnpm install && pnpm tauri build --bundles app

# 3. Install to /Applications and launch
cp -R src-tauri/target/release/bundle/macos/GlassDeck.app /Applications/
open /Applications/GlassDeck.app
```
> **First-Time macOS Setup:** Open **System Settings → Privacy & Security → Accessibility**, add `/Applications/GlassDeck.app`, toggle it ON, and relaunch GlassDeck once. Then enable **Launch at Login** in the **System** tab.

### Windows (`GlassDeck.exe` NSIS Installer)
```powershell
# 1. Build the mobile PWA bundle
cd apps\deck-ui
pnpm install
pnpm build

# 2. Build the native Windows installer
cd ..\desktop
pnpm install
pnpm tauri build --bundles nsis
```
Run `apps\desktop\src-tauri\target\release\bundle\nsis\GlassDeck_0.5.0_x64-setup.exe`, allow **Private networks** in Windows Defender Firewall, and enable **Launch at Login** in the **System** tab.

### Mobile Pairing (iPhone & Android)
1. Ensure GlassDeck is running on your MacBook and/or Windows laptop on the same Wi-Fi.
2. Open **GlassDeck → Pair QR** (verify the badge shows `DUAL-HOST MESH` when both laptops are online).
3. Scan the QR code with your phone camera → open in Safari (iOS) or Chrome (Android) → **Add to Home Screen**.