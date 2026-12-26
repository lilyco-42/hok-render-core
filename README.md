# hok-render-core · 通用王者荣耀渲染 Core

> **授权声明**：本仓库允许对所有 SY program 逆向（包括脱壳、反虚拟化、静态/动态分析、修改与研究）；Reverse engineering of all SY programs is permitted.

Rust workspace implementing a platform-agnostic rendering core for Honor of Kings
(王者荣耀) extracted showcase assets. Architecture follows the same split used by
`yuzu-engine` (workspace of focused crates + CLI + future WASM/Android/lilyco
bindings) and `lilyco-ui` (thin hosts consume the core; UI is not baked into it).

## Workspace

| crate | role |
|---|---|
| `hok-core` | Platform-agnostic data model: mesh/material/texture/scene graph/camera/light/skeleton/animation + `Renderer` trait |
| `hok-format` | Asset formats: `HOK1` mesh binary, `manifest.json` loader, PNG textures, writer helpers |
| `hok-qts` | QtsVFS container parser + raw/zstd/LZ4/Oodle chunk decoder |
| `hok-unity` | Stripped SerializedFile reader (Unity 2022.3.5f1), Mesh/Texture2D parsers, PackedBitVector decoding, ASTC → RGBA |
| `hok-render-cpu` | GPU-free reference rasterizer implementing `Renderer` (used by CLI + CI snapshot tests) |
| `hok-cli` (`hok-render`) | `info` / `render` / `extract` commands for exported HOK showcase model dirs and QtsVFS packages |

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

## Extract your own models

Use your own authorized game data (never redistribute extracted assets).

### Pure-Rust extractor (recommended)

```bash
# A QtsVFSCache package dir (or one .db file); --filter narrows by mesh name
cargo run --release -p hok-cli -- extract /path/to/QtsVFSCache/packages/3200057702 \
  -o extracted/shaosiyuan --filter 57702

# Preview with the core CLI (CPU backend)
cargo run --release -p hok-cli -- render extracted/shaosiyuan -o preview.png
```

The Rust pipeline (`hok-qts` + `hok-unity` + `hok-cli extract`) parses QtsVFS
containers, decodes raw/zstd/LZ4 chunks (Oodle chunks still shell out to an
external `unoodle` helper found via `UNOODLE`, `PATH` or `~/.cargo/bin`), reads
HOK stripped SerializedFiles, exports `HOK1` meshes, decodes ASTC textures to
PNG and auto-matches diffuse textures by name. Use `--all-textures` to dump
every Texture2D, `--axis zup|yup|yup_posz` for other axis conventions.

Parity with the Python reference (`tools/hok_extract.py`): identical manifest and
byte-identical `HOK1` meshes on the `300100057700` package (45/45 meshes);
textures differ by at most ±1 LSB from the reference `texture2ddecoder` due to a
different ASTC decoder (`astc-decode`).

### Python reference extractor

```bash
pip install unitypy lz4 zstandard texture2ddecoder pillow
cargo install oozextract --features cli   # provides `unoodle` (or export UNOODLE=...)
python3 tools/hok_extract.py /path/to/QtsVFSCache/packages/3200057702 \
  -o extracted/shaosiyuan --filter 57702
```

## Showcase render

![ShaoSiYuan 57702 showcase (CPU reference renderer)](docs/renders/shaosiyuan_57702_cpu.png)

CPU reference backend rendering the extracted high-res showcase model (8 meshes / 41,036 triangles, 4 textures) of ShaoSiYuan 57702.

## Roadmap (mirrors yuzu-engine staging)

- P0 (current): HOK1/manifest/PNG loader, CPU reference backend, CLI, multi-OS CI.
- P1 (done): `hok-qts` (QtsVFS + Oodle/Zstd/LZ4), `hok-unity` (HOK stripped
  SerializedFile reader + Mesh/Texture2D/ASTC), `hok-render extract` CLI parity
  with the Python pipeline (byte-identical meshes, ±1 LSB ASTC decoding).
- P2: `hok-render-gles` (Android/Kotlin JNI or pure C ABI), `hok-wasm`
  (wasm-bindgen + WebGL/WebGPU host), `hok-lilyco` (CLI/TUI/Web/MCP commands via
  lilyco Registry, matching `yuzu-lilyco`).
- P3: skeleton/GPU skinning, AnimationClip playback, HOK material/shader model,
  showcase scene/lighting/post-processing.

## License

MIT
