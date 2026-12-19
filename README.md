<p align="center">
  <img src="assets/inkbridge.png" alt="Ink Bridge" width="128" />
</p>

# Ink Bridge

A lightweight, serverless, LAN-only Rust bridge that connects a low-RAM Windows 10 stylus tablet (e.g., 4 GB Surface Go 1 with a Metapen M3 Pro / Surface Pen) directly to an Ubuntu Wayland laptop's clipboard—built for handwritten math and AI-assisted studying.

Write on your tablet on grid or lined paper, tap **Send**, and press **`Ctrl+V`** in your AI chat on Ubuntu. The tablet stays ultra-lean (vector-only in RAM), while Ubuntu renders high-DPI, grid-stripped PNGs straight into your clipboard.

## Architecture

```mermaid
flowchart LR
    subgraph Surface["Windows 10 Tablet (ink-surface-app.exe)"]
        Stylus["WM_POINTER (MPP 2.0 Pressure / Eraser / Barrel)"] --> Engine["ink-engine (1-Euro + Catmull-Rom)"]
        Engine --> Canvas["egui Canvas (Touch Pan/Zoom + SolidWorks Select)"]
        Canvas --> NetS["LAN Transport (UDP Discovery + TCP Auth)"]
    end

    NetS <-->|"Zero-Internet LAN"| NetU

    subgraph Ubuntu["Ubuntu 24.04 Wayland Host (inkbridge)"]
        NetU["LAN Listener (47821/tcp + 47822/udp)"] --> Render["tiny-skia High-DPI Renderer (Grid-Stripped)"]
        Render --> Clip["Wayland Clipboard (wl-copy)"]
    end
```

## Features

- **Ultra-Lean Windows Stylus Client (`ink-surface-app.exe`, ~6.4 MB standalone)**:
  - Native Windows `WM_POINTER` support for MPP 2.0 pens (4096-level pressure, tail/button eraser, side barrel-button Select, 250 ms hardware palm rejection).
  - MS Journal-style ink engine: **1-Euro adaptive smoothing**, **Catmull-Rom pressure curves**, **double-tap erase**, and **scratch-out zig-zag erase**.
  - **GoodNotes-style Hold-to-Snap**: Hold still for ~0.4s at the end of a pen stroke to snap rough lines and circles.
  - **Touch Navigation**: 1-finger swipe to pan (Pen-only mode), 2-finger pinch-to-zoom, 2-finger tap Undo, 3-finger tap Redo.
  - **SolidWorks Directional Selection (`S`)**: Drag **Left -> Right (Blue)** for Window Select (fully enclosed) or **Right -> Left (Green)** for Crossing Select (exact segment intersection). Includes 8 resize handles, rotation handle (15-degree `Shift` snap + live readout), stylus aspect-ratio Lock/Unlock, Duplicate (`Ctrl+D`), Mirror Flip, Recolor, and contextual **Send Selected**.
  - **Paper & Themes**: Infinite canvas or multi-page A4; Blank, Ruled, Grid, or Dot-Grid; White, Warm Cream, or Dark Slate themes (always exports crisp dark ink on pure white for vision LLMs).
  - **Crash-Safe Storage**: Atomic `autosave.ink` with rolling `.bak` recovery, 100-step undo RAM cap, and 2-step safe clear.
- **Serverless LAN Pairing (`inkbridge`)**:
  - Automatic UDP LAN discovery (`47822/udp`) — no typing IP addresses.
  - One-time 6-digit PIN pairing issuing a persisted 256-bit auth token (`~/.config/ink-bridge/tokens.txt`).
  - Closed-loop `ACK` with green screen-border confirmation flash.

## Quick Start

### 1. Ubuntu Host (`inkbridge`)

Install `wl-clipboard` (required on Ubuntu Wayland):

```bash
sudo apt install wl-clipboard
```

Install the `inkbridge` CLI globally:

```bash
git clone https://github.com/MatthewNader2/ink-bridge.git
cd ink-bridge
cargo install --path crates/ubuntu-daemon
```

*(Make sure `~/.cargo/bin` is in your `$PATH`.)*

If `ufw` is active on Ubuntu, allow the LAN ports:

```bash
sudo ufw allow 47821/tcp
sudo ufw allow 47822/udp
```

Run `inkbridge` from any terminal:

```bash
# First time (prints a 6-digit pairing PIN):
inkbridge --pair

# Daily use (once paired):
inkbridge
```

### 2. Windows 10 Tablet (`ink-surface-app.exe`)

1. Download **`ink-surface-app.exe`** from the [Latest Release](https://github.com/MatthewNader2/ink-bridge/releases/latest) (standalone binary, no installation needed).
2. Launch `ink-surface-app.exe` and allow **Private networks** if Windows Defender Firewall prompts.
3. Tap the amber LAN dot (top-right) -> **Discover** -> enter the 6-digit PIN shown by `inkbridge --pair` -> **Pair**.
4. Write on the canvas, tap the blue **Send** button (or select a region and tap the green **Send** button), and press **`Ctrl+V`** on Ubuntu.

## Keyboard Shortcuts (Canvas)

| Shortcut | Action |
|---|---|
| `P` / `H` / `L` / `R` / `E` / `S` | Pen / Highlighter / Line / Rectangle / Eraser / Select |
| `Space` + Drag | Pan canvas |
| `Ctrl+Scroll` / Pinch | Zoom in/out |
| `F` | Zoom to fit all strokes |
| `Ctrl+Z` / `Ctrl+Y` | Undo / Redo |
| `Ctrl+D` / `Del` | Duplicate / Delete selection |
| `Ctrl+A` | Select all |
| `Ctrl+Enter` | Send Selected (if active) or Send New |

## Cross-Compiling for Windows from Ubuntu

```bash
sudo apt install mingw-w64
rustup target add x86_64-pc-windows-gnu
cargo build -p ink-surface-app --release --target x86_64-pc-windows-gnu
```

## License

MIT — see `LICENSE`.
