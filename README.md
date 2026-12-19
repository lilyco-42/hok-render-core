# hok-render-core · 通用王者荣耀渲染 Core

Rust workspace implementing a platform-agnostic rendering core for Honor of Kings
(王者荣耀) extracted showcase assets. Architecture follows the same split used by
`yuzu-engine` (workspace of focused crates + CLI + future WASM/Android/lilyco
bindings) and `lilyco-ui` (thin hosts consume the core; UI is not baked into it).

## Workspace

| crate | role |
|---|---|
| `hok-core` | Platform-agnostic data model: mesh/material/texture/scene graph/camera/light/skeleton/animation + `Renderer` trait |
| `hok-format` | Asset formats: `HOK1` mesh binary, `manifest.json` loader, PNG textures, writer helpers |
| `hok-render-cpu` | GPU-free reference rasterizer implementing `Renderer` (used by CLI + CI snapshot tests) |
| `hok-cli` (`hok-render`) | `info` / `render` commands for exported HOK showcase model dirs |

## Quick start

```bash
cargo test --workspace
cargo run -p hok-cli -- info  path/to/model_dir
cargo run -p hok-cli -- render path/to/model_dir -o out.png --width 720 --height 1100
```

Model dir layout (produced by the extractor):

```text
model_dir/
  manifest.json
  meshes/*.hok
  textures/*.png
```

## Showcase render

![ShaoSiYuan 57702 showcase (CPU reference renderer)](docs/renders/shaosiyuan_57702_cpu.png)

CPU reference backend rendering the extracted high-res showcase model (8 meshes / 41,036 triangles, 4 textures) of ShaoSiYuan 57702.

## Roadmap (mirrors yuzu-engine staging)

- P0 (current): HOK1/manifest/PNG loader, CPU reference backend, CLI, multi-OS CI.
- P1: `hok-qts` (QtsVFS + Oodle/Zstd/LZ4), `hok-unity` (HOK stripped type-tree
  SerializedFile reader), extractor CLI parity with the Python pipeline.
- P2: `hok-render-gles` (Android/Kotlin JNI or pure C ABI), `hok-wasm`
  (wasm-bindgen + WebGL/WebGPU host), `hok-lilyco` (CLI/TUI/Web/MCP commands via
  lilyco Registry, matching `yuzu-lilyco`).
- P3: skeleton/GPU skinning, AnimationClip playback, HOK material/shader model,
  showcase scene/lighting/post-processing.

## License

MIT
