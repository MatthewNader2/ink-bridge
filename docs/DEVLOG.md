# Ink Bridge — Engineering Devlog

## 2026-12-19 — Project Bootstrap & Architecture Lock
- **Goal**: Serverless LAN-only Rust bridge from Surface Go 1 (4 GB, Win10) to Aero 16 (Ubuntu 24.04 Wayland).
- **Decisions**:
  - Cargo workspace separating `protocol`, `ink-engine`, `net`, `ubuntu-daemon`, and `surface-app`.
  - Pure-Rust `ink-engine` for MS Journal-style smoothing (1-Euro + Catmull-Rom), pressure ribbons, and double-tap/scratch-out erase.
  - Starting development on Ubuntu 24.04 Wayland first (`ubuntu-daemon` + `protocol` + `ink-engine`).
- **Next**: Verify Wayland background clipboard behavior on GNOME 46, then implement `protocol` + clipboard injector.
