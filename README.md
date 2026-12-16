# Blocky-Rust

A lightweight, self-contained **Minecraft-style 3D voxel sandbox game** written in Rust using `wgpu` and `winit`.

## Features

- **Procedural Voxel World**: Multi-octave noise terrain generation with grass, dirt, stone, sand beaches, water, bedrock, and procedural oak trees.
- **Chunked Meshing with Ambient Occlusion**: `16 x 64 x 16` chunks with neighbor-aware face culling, directional face shading, and per-vertex ambient occlusion (AO).
- **Procedural Pixel-Art Texture Atlas**: All block textures are generated procedurally at startup—no external asset files required to run the binary.
- **First-Person Controller & Physics**: Smooth mouse look, WASD movement, sprinting, jumping, AABB collision detection, and optional fly/noclip mode.
- **DDA Voxel Raycasting**: Accurate block targeting with a wireframe highlight, block breaking, and block placement.
- **Cross-Platform CI & Auto-Tagging Releases**: Automated GitHub Actions workflows for testing, linting, auto-tagging new versions from `Cargo.toml`, and compiling Linux, Windows, and macOS binaries.

## Controls

| Key / Input | Action |
|---|---|
| `W` `A` `S` `D` | Move |
| `Space` | Jump (or Fly Up in Fly mode) |
| `Left Shift` | Sprint (or Fly Down in Fly mode) |
| `F` | Toggle Fly / Noclip mode |
| `Left Click` | Break targeted block (or capture cursor) |
| `Right Click` | Place selected block |
| `1` – `9` / Scroll | Select block in hotbar |
| `Esc` | Release / Capture mouse cursor |

## Building & Running Locally

### Prerequisites
- Rust toolchain (`rustc` & `cargo` 1.75+)
- On Linux, development libraries for X11/Wayland/ALSA/Vulkan or OpenGL:
  ```bash
  sudo apt-get install -y libx11-dev libasound2-dev libudev-dev libwayland-dev libxkbcommon-dev pkg-config
  ```

### Run
```bash
cargo run --release
```

### Run Tests
```bash
cargo test
```

## Automated Releases & Tagging (`release.yml`)

This repository includes `.github/workflows/release.yml` which automates versioning and cross-platform builds:

1. Bump `version` in `Cargo.toml` (e.g., `0.1.0` -> `0.2.0`) and push to `main`.
2. GitHub Actions checks if the tag `v<version>` already exists.
3. If the tag does not exist, the workflow **automatically creates and pushes** the Git tag `v<version>`.
4. It then compiles release binaries for:
   - **Linux** (`x86_64-unknown-linux-gnu`)
   - **Windows** (`x86_64-pc-windows-msvc`)
   - **macOS Intel** (`x86_64-apple-darwin`)
   - **macOS Apple Silicon** (`aarch64-apple-darwin`)
5. Finally, it publishes a **GitHub Release** for `v<version>` with all packaged archives attached.

## License

Licensed under the [MIT License](LICENSE).
