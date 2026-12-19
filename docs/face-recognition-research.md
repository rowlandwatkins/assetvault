# Face recognition — research and design proposal

Date: 2026-12-19. Scope: local face detection, grouping and naming for AssetVault
on macOS, Windows and Linux, with native GPU acceleration and native GPUI
presentation. No browser/WebView, no WebGPU/wgpu, no cloud inference.

## Recommendation in one paragraph

Use **YuNet (MIT) for detection + 5 landmarks** and **SFace (Apache-2.0) for
128-d recognition embeddings**, run through **ONNX Runtime via the `ort` Rust
crate** with native execution providers: **CoreML** on macOS, **DirectML** (or
its successor Windows ML) on Windows, and **CUDA/TensorRT/OpenVINO or CPU** on
Linux. Both models are small, redistributable and have clear licences
(unlike rvFACE's landmark checkpoint), and the pipeline is fast: a 112×112
embedding is ~6–10 ms on CPU in our measurements. Present everything in GPUI:
a native **People** section/panel, native face cards, native search/filter
controls and native boxes/landmark overlays drawn with GPUI elements or a
GPUI canvas. Keep all face vectors and person labels local and encrypted
inside `.pvlib` vaults.

## 1. What rvFACE is, and what to take from it

[ruvnet/rvFACE](https://github.com/ruvnet/rvFACE) is an MIT-licensed Rust port
of the Faceplugin face-recognition SDK:

- **Pipeline:** slim-320 SSD detector (320×240, 4420 priors) → 68-point
  MobileFaceNet landmarks (cunjian checkpoint, 112×112) → head pose → eyes-level
  128×128 alignment → 128-d MobileFaceNet embedder (foamliu default) → L2
  normalize → similarity `(dot + 1) × 50`, match when `> 75` (cosine `> 0.5`).
- **Runtime:** Burn with `ndarray` on CPU and **wgpu/WebGPU** for GPU; also a
  wasm/web UI crate. The GPU path is exactly what we do not want.
- **Reported native CPU benchmark** (4-core x86-64 Linux, release):
  detect 34.2 ms, full analyze 176 ms, similarity 58 ns. No native-GPU numbers
  are published.
- **Performance trap worth keeping:** the cunjian landmark weights are ~75%
  denormal floats; rvFACE flushes `|w| < 1e-30` at load, giving an ~80% CPU
  speedup. If we ever load those safetensors, do the same; our ONNX models do
  not have this problem.
- **Licensing problems:** the repo says the detector and foamliu embedder are
  redistributable, but `models/detector-slim320.safetensors` is only present
  under `web/public/models/` in a fresh clone; the **68-point landmark weights
  have no upstream LICENSE** and are deliberately not redistributed, and the
  Xiaoccer embedder is also unlicensed. IRN-50 weights are unpublished. The
  full rvFACE compare pipeline is therefore not shippable as-is.

Useful ideas to reuse (MIT): priors/NMS structure, the alignment/similarity
maths, and the L2-normalised cosine approach. Do **not** copy Burn/wgpu or the
unlicensed landmark/embedder weights.

## 2. Recommended model stack

| Stage | Model | Licence | Size | Input | Output |
|---|---|---|---|---|---|
| Detect | **YuNet** `face_detection_yunet_2026may.onnx` (OpenCV Zoo) | MIT | ~225 KB | `[1,3,H,W]` RGB, dynamic | boxes, scores, **5 landmarks** |
| Align | pure Rust (OpenCV `getSimilarityTransformMatrix`) | — | — | 5 landmarks → 112×112 | RGB crop |
| Embed | **SFace** `face_recognition_sface_2021dec.onnx` (OpenCV Zoo) | Apache-2.0 | 38.7 MB fp32 (9.5 MB int8) | `[1,3,112,112]` RGB, raw 0–255 | `fc1` `[1,128]` |

Sources / facts checked 2026-12-19:

- YuNet README reports WIDER Face AP 0.8844 / 0.8656 / 0.7503
  (easy/medium/hard) and supports 5-landmark detection. The `2023mar` model is
  fixed 640×640; `2026may` is a re-export with dynamic H/W. Both are MIT.
- SFace is a MobileFaceNet trained with the SFace loss; README reports 0.9940
  accuracy (0.9932 block-quantised). OpenCV's `FaceRecognizerSF` aligns with
  the standard 5-point ArcFace destination
  `[(38.2946,51.6963),(73.5318,51.5014),(56.0252,71.7366),(41.5493,92.3655),(70.7299,92.2041)]`
  and takes an RGB 112×112 blob (BGR→RGB, no scaling). Match thresholds:
  cosine `>= 0.363` or L2 `<= 1.128`.
- Why this pair over rvFACE's models: both are explicitly redistributable,
  the detector already supplies the 5 points needed for alignment (so no
  separate landmark network), and the output is the standard 128-d ArcFace-
  style embedding with a documented threshold. SFace's 0.363 cosine threshold
  is **model-specific**; do not reuse rvFACE's 75-score cutoff.
- OpenCV Zoo model files are stored in Git LFS; pin the resolved media SHA-256
  in a manifest and ship the ONNX files in the app bundle or fetch them with
  verification on first run. Prefer offline bundling.
- **Model hygiene:** `face_recognition_sface_2021dec.onnx` lists every
  initializer also as a graph input. ONNX Runtime emits hundreds of warnings
  ("Initializer ... appears in graph inputs and will not be treated as
  constant") and disables constant folding. Run
  `onnxruntime/tools/python/remove_initializer_from_input.py` to produce a
  cleaned model, verify outputs match, then pin the cleaned file's SHA-256.
  Also consider downgrading opset 21 → 17/opset 11 if DirectML compatibility is
  needed (DirectML currently documents support up to opset 20).
- The int8 SFace model is 4× smaller but may fall back from GPU EPs to CPU for
  quantised ops; start with fp32, and only switch to int8 if bundle size wins
  after benchmarking accuracy and EP coverage.

### CPU baseline measured here

OpenCV 5.1 `FaceDetectorYN`/`FaceRecognizerSF` on the Linux dev host
(AMD Ryzen Threadripper 3990X, CPU):

| Image | Faces | Detect | Embed (one crop) |
|---|---|---|---|
| 512×512 `lena.jpg` | 1 | ~10 ms | ~10 ms |
| 548×342 `messi5.jpg` | 1 | ~8 ms | ~7 ms |
| 2048×1150 `selfie.jpg` | 135 | ~95 ms | ~7 ms |
| 1024×512 `sface_demo.jpg` | 7 | ~20 ms | ~7 ms |

Detection scales with image resolution/face count; embedding is roughly fixed
at 6–10 ms per 112×112 face on CPU. This is already an order of magnitude
faster than rvFACE's reported 176 ms full analyze (different hardware, so
indicative only).

## 3. Inference runtime: ONNX Runtime with native EPs

[ONNX Runtime](https://onnxruntime.ai/) 1.32.0 is the current release;
[`ort`](https://crates.io/crates/ort) 2.0.0-rc.15 is the Rust binding. It
supports native execution providers without wgpu: `coreml`, `directml`,
`cuda`, `tensorrt`, `openvino`, `rocm`, `migraphx`, `qnn`, etc. Register EPs
in order and let unsupported nodes fall back to CPU
(`SessionBuilder::with_execution_providers`).

### Platform plan

| OS | Primary native EP | Fallback | Notes |
|---|---|---|---|
| macOS 11+ (arm64) | **CoreML** (`ep::CoreML`, `MLProgram`, compute units ALL/GPU/ANE) | CPU EP | CoreML ships in the official ORT macOS dylib; same code path as Vision/CoreML under the hood. |
| Windows 10 1903+ | **DirectML** (`ep::DirectML`, DX12, all GPU vendors) | CPU EP | DirectML is in sustained engineering; **WinML** is the newer Microsoft-recommended Windows ML surface. DirectML remains supported and is simplest from `ort`; evaluate WinML if it becomes easy to bind. |
| Linux | **CUDA/TensorRT** (NVIDIA, if available), **OpenVINO** (Intel), **ROCm/MIGraphX** (AMD) | CPU EP | Official Linux CUDA package is large (245–465 MB) and needs matching driver/CUDA/cuDNN; make GPU acceleration opt-in/system-provided on Linux. CPU fallback is fast enough for photo-library batch indexing. |

### Measured CoreML vs CPU on the M1 Max (10-core, macOS)

Using `onnxruntime` 1.32.0 Python bindings on the Graphite Mac (latest ORT):

| Model | CPU EP | CoreML EP (default) |
|---|---|---|
| YuNet 2023mar fixed 640×640 | 10.4 ms | **4.3 ms** |
| YuNet 2026may dynamic 416×416 | **4.0 ms** | 4.8 ms |
| SFace 112×112 | **5.8 ms** | 20.1 ms (default); 7.8–11 ms with `MLProgram` options |

CoreML clearly helps the detector; for the tiny SFace network the CoreML EP's
partition/launch overhead makes CPU faster on this machine. Do not assume
"GPU EP = faster" for every model: expose `Auto / GPU / CPU` in settings and
benchmark per model/OS, or hardcode a per-platform EP policy after measuring.
If we want maximal Apple NPU/GPU use for the embedder later, converting SFace
directly to a CoreML `.mlpackage` (coremltools, `MLProgram`) and loading it via
CoreML/objc2 is an option, but it adds a second model format per platform; ORT
EP is the simpler unified path.

### Packaging and the Windows GNU build

The `ort` crate's convenient prebuilt binaries (from pyke.io) exist for
`x86_64-pc-windows-msvc`, `aarch64-apple-darwin`, `x86_64-unknown-linux-gnu`
etc., but **not `x86_64-pc-windows-gnu`**, which is what AssetVault currently
uses for Windows. Also, pyke's prebuilt Windows binaries are MSVC-static and
all x86-64 builds require x86-64-v3 (Haswell+). Two viable integration paths:

1. **Keep the GNU-host Windows build (recommended first spike):** use
   `ort` with `features = ["load-dynamic", ...]` and load the official ONNX
   Runtime DLL at runtime (`ort::init_from(path)`; keep `onnxruntime.dll` +
   `DirectML.dll` next to `assetvault.exe`). The C API is ABI-stable across
   MinGW/MSVC; the GNU target only needs to compile the Rust `ort` wrapper and
   `libloading`, not link an MSVC `.lib`. Verify this works with a small spike
   before committing to it. Official ORT 1.32 Windows zip is CPU-only; DirectML
   is currently available via `Microsoft.ML.OnnxRuntime.DirectML` (NuGet
   1.24.4, older) or WinML — check DLL version/API compatibility and model
   opset support. Alternatively compile ORT from source with `--use_dml`.
2. **Move the Windows app build to native MSVC:** `ort` prebuilt with
   `directml` works out of the box, and gpui's `embed-resource` works naturally
   (the GNU-host workaround is only needed for MSVC-host cross-building to
   GNU). The remaining issue is libmpv: shinchiro ships `libmpv.dll.a` (MinGW
   import lib), so generate an MSVC `mpv.lib` from the DLL exports (`dumpbin
   /exports` + `.def` + `lib /def:... /machine:x64`) or add a build step.
   This is a larger change to the Windows release pipeline; revisit if
   dynamic ORT loading hits MinGW issues.

Linux: official `onnxruntime-linux-x64-1.32.0.tgz` is 13.4 MB (CPU); bundle
`libonnxruntime.so` using `load-dynamic`/rpath. GPU builds are much larger and
should be optional.

macOS: `onnxruntime-osx-arm64-1.32.0.tgz` is 38.7 MB (CoreML included); bundle
`libonnxruntime.dylib` in `Contents/Frameworks` next to libmpv and sign it.
Check `dylibbundler`/fix-up and app size impact (~10–15 MB compressed).

### Rejected alternatives

- **Burn + wgpu / WebGPU:** explicitly excluded; rvFACE's GPU path.
- **Web/WebAssembly/WebView:** excluded by requirement.
- **Pure Rust CPU (tract/ndarray):** no native GPU; slower than ORT for
  MobileFaceNet; can serve as an emergency fallback but unnecessary.
- **Candle:** Rust-native Metal/CUDA, but no DirectML/CoreML EPs; we would have
  to port the networks and Windows GPU would be NVIDIA-only.
- **NCNN:** excellent native Vulkan compute and small models, but Vulkan on
  macOS needs MoltenVK (not native Metal) and adds another model conversion
  toolchain; keep as a possible Linux-generic-GPU fallback if ORT Linux GPU
  coverage is insufficient.
- **Apple Vision / Windows Media Foundation detectors:** native, but detection
  only (no face identity embedding), and per-OS behaviour diverges; could be
  an optional macOS-only detector later if accuracy beats YuNet.

## 4. AssetVault integration design

### Data and storage

- Store face records **locally only**: image id/path, face index within image,
  normalised bbox in image coordinates, 5 landmarks (optional for overlays),
  detection score, 128-d embedding (f32), model id/revision/dim/dtype/schema,
  embedding quality; cluster/person id; user-visible person name; hidden/ignore
  flag.
- **Folders:** SQLite index in app data (e.g.
  `~/Library/Application Support/AssetVault/faces.sqlite` on macOS, equivalent
  XDG/AppData locations), keyed by canonical file path + mtime + size; no raw
  face crops persisted in plaintext unless needed for thumbnails.
- **Vaults:** `.pvlib` already has encrypted `EmbedEntry` records with
  `model_id`, `revision`, `dim`, `dtype`, `schema` and per-item concepts
  (`src/vault/format.rs`, `src/vault/mod.rs`). Reuse that infrastructure for
  face vectors, and either extend the vault format with a face record type
  (multi-face per item, bbox + cluster + label) or maintain an encrypted face
  table inside the vault. Face crops/thumbnails for the People grid should
  also be stored encrypted (or derived on demand while unlocked) so a locked
  vault does not leak identities or face images. Keep existing `.pvlib`
  compatibility; bump format version/add record kind with a migration plan.
- All scanning of an encrypted vault happens only while unlocked and in memory;
  never write plaintext embeddings/crops to temp or app-support directories.
- Re-index when the model revision changes; keep model version in each record.

### Detection / indexing pipeline

1. Decode a bounded preview (e.g. max edge 1024–1600 px, or existing thumbnail
   if sufficient) off the UI thread; face detection does not need full 50 MP
   originals. Use tiling or a larger input for group photos if needed.
2. Run YuNet (dynamic H/W or fixed EP-friendly size; pad to multiple of 32),
   decode boxes/scores/landmarks per stride 8/16/32, score threshold, NMS.
3. For each face above a minimum size/quality, warp to 112×112 via the 5-point
   similarity transform (bilinear, edge clamp), run SFace, L2-normalise.
4. Assign to an existing person cluster if cosine similarity ≥ threshold
   (start conservative, e.g. 0.40–0.45 for SFace; auto-match high, suggest
   ambiguous cases for review), otherwise create a new unlabelled cluster.
   Clustering must use **mutual/complete-link** checks or average linkage, not
   just nearest-neighbour chaining, to avoid merging different people through
   a bridge face. Keep an explicit "Unassigned/Unknown faces" bucket.
5. Store results incrementally; batch commit; allow pause/cancel/resume;
   report progress in the existing Activity panel and folder scan status.
6. Face search: with a personal library (thousands to low hundreds of
   thousands of faces), brute-force dot product over 128-d vectors is trivial
   (100k faces × 128 × 4 B ≈ 51 MB); load the current folder/vault's vectors
   into memory, use SIMD-friendly loops, and optionally cache top-k. No ANN
   library needed initially. Re-rank with cluster membership and quality.

### Native GPUI UI

Everything is GPUI, no webview:

- **People navigation:** a new native `People` section/tab in the sidebar
  (alongside Folders/Vaults) or an Image Browser mode switch. Grid of native
  face cards (crop + name + photo count), sortable by count/name/recent.
- **Person detail:** native grid of photos containing that person, reusing the
  existing gallery/virtual list; selecting a photo opens the existing viewer.
- **Viewer overlays:** draw face boxes and optional 5/68-point landmarks as
  native GPUI elements (absolute insets/div borders, label chips) or a
  `canvas` painter; clicking a box selects the face; keyboard shortcuts for
  previous/next face and naming. Never burn overlays into the image pixels.
- **Review workflow:** native side panel/inspector for "Name person", "Merge
  with…", "Not the same person / split", "Hide/ignore face", "Remove from
  index"; bulk confirmation for merges; clear empty states.
- **Search/filters:** native search field supports existing filename search;
  add a people filter (e.g. a People filter chip or `person:"Name"` syntax)
  that narrows the current folder/vault grid to photos containing that person.
  No network search.
- **Settings:** new native Face recognition section: enable/disable, backend
  status (CoreML/DirectML/CPU), model version/checksum, similarity threshold
  slider, "Scan now", "Clear face index", and privacy explanation.
- **Activity:** face scan shown as a cancellable job alongside thumbnails/AI
  metadata; no modal blocking.

### Privacy, consent and safety

- Biometric data is sensitive (GDPR Art. 9, BIPA etc.). Make face scanning
  **opt-in per folder/vault**, local-only, with clear labelling of clusters as
  "suggested"/unlabelled until the user names them, and one-click deletion of
  all face data.
- Do not send images, embeddings or names anywhere; no telemetry. Do not expose
  a general "search the internet for this face" feature.
- Vault scans stay encrypted and locked-vault faces never appear in the
  unlocked view or global search.
- Document accuracy limits: thresholds are model- and dataset-specific;
  False accept/reject varies with pose, lighting, age, occlusion and
  demographics; never present matches as certain identity verification. Allow
  merge/split corrections.
- Model/licence notices: include MIT (YuNet) and Apache-2.0 (SFace) notices in
  the app's third-party notices / About screen and repository `LICENSES`.

## 5. Implementation phases and spikes

1. **Spike: runtime/EP matrix (1–2 days).** Add an experimental `faces`
   module/CLI behind a feature flag; embed cleaned YuNet + SFace models; use
   `ort` with `load-dynamic`; verify CPU on Linux, CoreML on Mac, and Windows
   GNU dynamic DLL + DirectML (or MSVC path). Measure per-model latency and
   output parity against OpenCV 5.1 reference (128-d cosine, threshold).
2. **Spike: preprocessing/postprocessing in Rust (1–2 days).** Implement
   YuNet decode/NMS and 5-point alignment, compare detections/embeddings with
   OpenCV Python on a sample set; add unit tests with synthetic tensors and
   golden outputs.
3. **Core index + CLI batch scan.** SQLite face index for folders; background
   worker; thresholds/clusters; quality filters; incremental rescan.
4. **Native People UI.** People cards, person detail, face overlays, naming,
   merge/split, settings, Activity integration.
5. **Vault integration.** Encrypted face records/crops, unlock-only scanning,
   format compatibility tests and migration.
6. **Packaging/release.** Bundle model files + ORT runtime per OS; codesign/
   notarise on macOS after dylib bundling; Windows DLL placement; Linux rpath;
   update CI/release workflows and docs. Add licence notices.

Open decisions for the product owner:

- Should faces be an opt-in feature at all, and should vault scanning be
  automatic on unlock or explicitly triggered? (Recommend explicit permission
  per folder/vault, default off.)
- Is Linux GPU acceleration a release requirement, or is CPU fallback
  acceptable initially? (Recommend CPU first; add NVIDIA/system EP or NCNN
  Vulkan later if needed.)
- Are model files bundled in the app (~39 MB fp32) or downloaded on first use
  with a pinned checksum? (Recommend bundled for offline/privacy; int8 option
  if size matters.)

## 6. Phase 1 status (CPU engine foundation)

Implemented on 2026-12-19 (local commit; UI/index wiring still to do):

- `src/faces/`: ONNX Runtime CPU engine via `ort` 2.0.0-rc.15 with the
  `load-dynamic` feature (no wgpu features, no compile-time native link).
  - `yunet.rs`: OpenCV-compatible padding, BGR NCHW input, stride 8/16/32
    decoding, score threshold 0.6, NMS 0.3, 5 landmarks.
  - `align.rs`: closed-form proper-rotation 5-point similarity transform and
    112×112 bilinear RGB warp with black border.
  - `sface.rs`: RGB 112×112 raw 0–255 input, 128-d output, L2 normalisation,
    cosine threshold `0.363`.
  - `mod.rs`: `FaceEngine::load_from_dir`, `detect`, `analyze` (resizes previews
    to max edge 1600 and maps coordinates back), runtime dylib discovery via
    `ASSETVAULT_ORT_DYLIB`/`ORT_DYLIB_PATH` or bundled locations.
- Initial CPU models: pinned YuNet `face_detection_yunet_2026may.onnx` (MIT,
  225 KB) and SFace `face_recognition_sface_2021dec_int8.onnx` (Apache-2.0,
  9.5 MB int8, chosen for the CPU phase). `scripts/fetch-face-models.sh`
  downloads and SHA-256-verifies them into `assets/faces/`; `.onnx` files are
  git-ignored. The manifest and licences note are in `assets/faces/README.md`.
- CPU execution uses ONNX Runtime 1.32.0 loaded dynamically; no ORT binary is
  bundled in the repo yet. On the Linux dev host, tests pass (238 total
  including 12 new face tests); local parity check against OpenCV 5.1 on
  `lena.jpg`: detection box within ~0.2 px and embedding cosine `0.9934`.
- **Phase 2 (folder People workspace) implemented 2026-12-19:**
  - `src/faces/index.rs`: local SQLite face index (`faces.sqlite` in app data)
    with face boxes/embeddings, incremental clusters (cosine >= 0.42),
    rename, merge, summary queries, per-photo face query for overlays.
  - `src/faces/scan.rs`: background chunk scan with model/runtime loading,
    decode via `media::thumb::decode_oriented`, skip unchanged files, and
    encrypted-vault exclusion.
  - `src/people.rs`: native GPUI People workspace (activity rail button, scan
    with progress, face cards/crops, person filter chip in Image Browser,
    rename/merge modal), using the same local SQLite index.
  - `src/gallery.rs`: native face-box overlays (with names) over the displayed
    image, aligned through fit/zoom/pan.
  - Settings → Image Browser includes a Face recognition note and Open People
    shortcut. Release workflows now fetch/bundle models + ORT runtime for
    macOS, Windows and Linux; `.onnx` and ORT binaries remain git-ignored.
  - Local verification: full Rust suite 242 passed, 0 failed, 3 ignored;
    end-to-end GPUI driver test scanned a folder, created a person, renamed it
    to Alice and applied the Person: Alice filter; Windows cross `cargo check`
    passes. macOS `.app` build bundled models + `libonnxruntime.dylib`; GPUI
    driver screenshots verified the People empty state, face-card grid,
    person filter chip and native viewer face box alignment. Docs: README,
    user guide, `docs/ci.md`.
- **Phase 2b (encrypted vault faces) implemented 2026-12-19:**
  - `src/faces/vault.rs`: face bundles stored in the vault's existing
    encrypted `EmbedEntry`/`Embed` records (model id `0xFA01`, schema 1), so
    no `.pvlib` format change is needed and compaction preserves them. Bundles
    carry boxes, scores, cluster ids, labels, 128-d embeddings and encrypted
    96×96 JPEG cover crops. `VaultFaceIndex` clusters/renames/merges in memory
    and persists affected bundles with `Library::set_embedding`; vault data is
    never written to the plaintext SQLite index.
  - Vault People workspace scans unlocked items in background chunks
    (decrypt → decode → YuNet/SFace → crop), persists encrypted bundles and
    shows encrypted face cards/covers. Vault person filtering uses
    `VaultView`'s person filter; vault viewer boxes/labels load from the
    in-memory index.
  - Verified on the M1 Max `.app`: unlocked a demo `.pvlib`, scanned two photos
    (8 faces / 7 clusters), persisted encrypted bundles, reloaded cards after
    re-unlock. Unit tests cover bundle round-trip, encrypted persistence +
    compaction + reload, clustering/rename/merge, and vault person filtering.
  - Docs/guide updated with People screenshots (`assets/guide/20-people.jpg`,
    `21-people-overlay.jpg`). Full suite 247 passed, 0 failed, 3 ignored.
- **Phase 3a (native backend selection) implemented 2026-12-19:**
  - `ort` features `coreml`, `directml`, `openvino` enabled with dynamic
    loading; `FaceBackend` selected via `ASSETVAULT_FACE_BACKEND` (`auto`,
    `cpu`, `gpu`, `ane`).
  - macOS Auto picks CoreML (`MLProgram`, compute units `All`) for YuNet and
    keeps SFace on CPU; `gpu`/`ane` sends both through CoreML (`ane` uses
    `CPUAndNeuralEngine`). Core ML compiled models are cached under the app
    cache directory, and any native session that fails to initialize retries
    on CPU automatically (`detector`/`embedder` backend labels exposed on
    `FaceEngine`).
  - Windows Auto checks DirectML and Linux Auto checks OpenVINO via
    `ExecutionProvider::is_available()`; the official CPU runtime bundled
    today reports unavailable so those platforms currently run CPU until an
    EP-enabled runtime is bundled (DIRECTML/WinML and Linux GPU runtime
    packaging remain).
  - Right-clicking a People card opens a native GPUI context menu:
    **Remove this face capture** deletes the representative/cover face (deleting
    the person when empty) and, for multi-face clusters, **Remove all N faces
    in this person** deletes the whole cluster. Folder rows are removed from
    SQLite; vault records are removed from in-memory bundles and the affected
    encrypted bundles are rewritten. Original photos are untouched; unchanged
    files/items stay marked scanned so false positives do not return on normal
    re-scan. Verified with the GPUI driver on Linux (removed a cover capture
    reducing 3→2 faces, then removed the remaining 2-face cluster).
  - Native People cards now have **click-to-edit names**: clicking the name
    row (including "Unnamed person") opens an inline input with Save/Cancel;
    Enter commits, Esc/Cancel closes; the name row has a pencil icon and an
    unnamed hint. Works for folder SQLite and encrypted vault bundles.
  - Native People cards support **drag-and-drop merging**: dragging one
    cluster card onto another calls the same folder/vault merge paths (target
    name preserved, dragged name carried over if the target is unnamed), with a
    native drag preview, drop-target highlight and a workspace hint. Verified
    end-to-end with the GPUI driver on Linux (7 clusters → 6, face counts
    combined).
  - Settings → Image Browser → Face recognition now displays the raw
    `ASSETVAULT_FACE_BACKEND` value (or not set / auto), requested mode,
    effective Detector/Embedder backends, ONNX Runtime library/error, and a
    restart hint, via `faces::backend_status_cached()`.
  - Verified CPU path Linux (`cargo test`); macOS CI exercises the CoreML
    detector path with the bundled official ONNX Runtime dylib. Direct NE/GPU
    verification on Mac is still needed when hardware is available.
- **HEIC/HEIF/AVIF analysis** (2026-12-19): `media::thumb::decode_bytes_for_analysis`
  falls back to macOS ImageIO/`sips` when the `image` crate can't decode, so
  folder face scans, vault face scans, face crops and both tag models now work
  on HEIC/HEIF/AVIF (private temp preview; vault bytes never persist). On
  Windows/Linux the existing viewer limitation applies. Tag model sessions
  deliberately run on CPU after Core ML's MLProgram compiler aborted the
  process on the WD14 graph (SIGABRT).
- Still pending: face search syntax, Activity-panel job integration, Windows
  DirectML/WinML and Linux GPU runtime packaging, on-device Mac GPU/ANE
  benchmarking, and a native settings backend selector/status UI.

### macOS Neural Engine answer

Yes — but only through **Core ML** (Apple does not expose raw ANE APIs).
ONNX Runtime's **CoreML execution provider** runs the graph through Core ML;
Core ML then schedules supported ops on the Neural Engine, GPU and/or CPU.
For the ANE-oriented path:

- Use `ModelFormat = MLProgram` (not legacy `NeuralNetwork`) and set compute
  units to `CPUAndNeuralEngine` (or `ALL`). `ort` exposes
  `ep::CoreML::default().with_compute_units(...)`; the ORT CoreML dylib must be
  the macOS build with CoreML EP enabled.
- Whether ops actually land on ANE is decided by Core ML; `PReLU`, unusual
  dynamic shapes or unsupported ops can force GPU/CPU partitions. Validate with
  `coremltools`/Xcode Core ML tools and Instruments (Core ML template) rather
  than assuming. Direct `coremltools` conversion of SFace to `.mlpackage` can
  give the compiler more ANE freedom than an ONNX graph partition, but adds a
  second model format and is a later GPU-phase option.
- Our earlier M1 Max ORT 1.32 check: CoreML sped up YuNet (`4.3 ms` vs
  `10.4 ms` CPU at 640×640), but SFace was still faster on CPU (`5.8 ms`)
  than default CoreML (`20.1 ms`) or `MLProgram` CPUAndGPU (`7.8 ms`). ANE
  may help throughput on larger batches or after direct conversion; keep the
  CPU fallback and benchmark both before enabling it by default.

## References

- rvFACE: https://github.com/ruvnet/rvFACE (MIT code; README, ADR-0003, benchmarks checked 2026-12-19)
- OpenCV Zoo YuNet: https://github.com/opencv/opencv_zoo/tree/main/models/face_detection_yunet
- OpenCV Zoo SFace: https://github.com/opencv/opencv_zoo/tree/main/models/face_recognition_sface
- OpenCV face detection/recognition source: `modules/objdetect/src/face_detect.cpp`, `face_recognize.cpp` (4.x)
- ONNX Runtime: https://onnxruntime.ai/ (1.32.0) and execution-provider docs (CoreML, DirectML, CUDA, OpenVINO)
- `ort` crate: https://crates.io/crates/ort (2.0.0-rc.15), docs https://ort.pyke.io
- OpenCV 5.1 CPU measurements and ONNX Runtime 1.32.0 M1 Max CoreML/CPU measurements: local spikes on 2026-12-19.
