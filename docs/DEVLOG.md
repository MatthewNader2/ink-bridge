# Ink Bridge — Engineering Devlog

## 2026-12-19 — Project Bootstrap & Architecture Lock
- **Goal**: Serverless LAN-only Rust bridge from Surface Go 1 (4 GB, Win10) to Aero 16 (Ubuntu 24.04 Wayland).
- **Decisions**:
  - Cargo workspace separating `protocol`, `ink-engine`, `net`, `ubuntu-daemon`, and `surface-app`.
  - Pure-Rust `ink-engine` for MS Journal-style smoothing (1-Euro + Catmull-Rom), pressure ribbons, and double-tap/scratch-out erase.
  - Starting development on Ubuntu 24.04 Wayland first (`ubuntu-daemon` + `protocol` + `ink-engine`).
- **Next**: Verify Wayland background clipboard behavior on GNOME 46, then implement `protocol` + clipboard injector.

## 2026-12-19 — Protocol Schema & Wayland Clipboard Backend
- Verified Ubuntu 24.04 GNOME Wayland background `wl-copy` works cleanly.
- Set `debug = "line-tables-only"` in `[profile.dev]` to keep `target/` small on low disk space.
- Implemented `ink-protocol` (length-prefixed `postcard` frames, vector strokes, PNG push, reverse push, ACK).
- Implemented `WaylandClipboard` in `ink-ubuntu-daemon` using `wl-copy` with `Stdio::null()` to avoid background-fork hangs.

## 2026-12-19 — Pure-Rust Stylus Enhancement Layer (`ink-engine`)
- Implemented 1-Euro adaptive filter for jitter removal without stroke lag.
- Implemented Catmull-Rom spline interpolation with pressure-to-radius gamma curve.
- Implemented MS Journal-style double-tap erase, scratch-out zig-zag erase, and AABB-rejected hit-testing.
- Implemented `InkDocument` with undo/redo, box-select filtering, auto-crop bounds, and `strokes_since_last_send()` delta tracking.

## 2026-12-19 — LAN Transport & High-DPI Vector-to-PNG Renderer
- Implemented lean `std::net` framed TCP transport in `ink-net` (port 47821, timeouts, ACK loop).
- Implemented `tiny-skia` vector-to-PNG renderer in `ink-ubuntu-daemon` with 1-Euro smoothing, Catmull-Rom pressure ribbons, dot support, and grid-stripped white background.
- Verified `--demo` pipeline end-to-end into Ubuntu 24.04 Wayland clipboard.

## 2026-12-19 — Zero-Config UDP Discovery & 6-Digit PIN Pairing
- Added UDP LAN discovery beacon (port 47822) in `ink-net` with zero external crates.
- Added one-time 6-digit PIN pairing and 256-bit token persistence (`~/.config/ink-bridge/tokens.txt`) in `ink-ubuntu-daemon`.
- Verified end-to-end LAN discovery, pairing, authenticated `PushVectors`, Wayland PNG clipboard paste, and `Ack` (~107 ms total).

## 2026-12-19 — Cross-Platform `surface-app` Canvas GUI (`eframe` / `egui`)
- Implemented `ink-surface-app` with Infinite & A4 modes, Blank/Ruled/Grid/DotGrid paper (stripped on export), Pen/Highlighter/Eraser/Box-Select/Pan tools, and persistent pairing config.
- Wired live 1-Euro smoothing, Catmull-Rom rendering, double-tap & scratch-out erase, non-blocking LAN send, and green border ACK flash.
- Verified full draw → LAN → render → Wayland `Ctrl+V` workflow live on Ubuntu 24.04.

## 2026-12-19 — Full UI Overhaul, SolidWorks Selection, Rotation & Safety
- Built custom vector icon system (`icons.rs`) and full dark/light theme sync across pills, ink swatches, and canvas.
- Implemented SolidWorks directional selection (L->R Blue Window, R->L Green Crossing) with exact segment-vs-rect geometry (fixing inner-shape selection).
- Added 8 generous resize handles, top rotation handle with 15° Shift-snap & live CAD readouts, stylus-friendly aspect-ratio Lock/Unlock pill (auto-flipping cleanly around rotation handle), Duplicate, Flip Horizontal, and contextual Send Selected button.
- Added GoodNotes-style hold-to-snap shapes (line/circle), Zoom-to-Fit (`F`), `Ctrl+Enter` quick-send, 100-step undo RAM cap, 2-step safe clear, and atomic crash-safe `autosave.ink` + `.bak` recovery.

## 2026-12-19 — Native Windows 10 Build (Metapen M3 Pro WM_POINTER)
- Added `win_stylus.rs` (`windows-sys` 0.59) for native `WM_POINTER` 4096-level pressure, automatic tail/button eraser, barrel-button Select, and 250 ms hardware palm rejection.
- Enabled `windows_subsystem = "windows"` (no CMD console popup) and `[profile.release]` with `strip = true`, `lto = "thin"`.
- **Artifact**: `target/x86_64-pc-windows-gnu/release/ink-surface-app.exe`
- **Size**: Modified
Dec
- **Metadata**: PE32+ executable (GUI) x86-64 (stripped to external PDB), for MS Windows, 10 sections
- **SHA-256**: 0745f894babcbb8643448f14de9364896ee1979d788ceaa16475f50b28e230da
