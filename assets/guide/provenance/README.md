# Guide image and mock-catalogue provenance

## Scope and status

All 26 guide JPEGs were refreshed from macOS GPUI captures on 2026-12-24 and
are hash-pinned in `guide-inventory.json`. Every source PNG hash and the JPEG
conversion are recorded in `capture-manifest.json`. The captures use:

- original synthetic people rendered locally with MPFB2/MakeHuman;
- original deterministic space artwork drawn with NumPy and Pillow;
- the recovered original PIL-drawn Examples and synthetic vaults;
- fictional model names, creators, prompts, tags, IDs, and download forms; and
- a debug-only, explicit loopback Civitai fixture.

The driver produced 2400×1602 PNGs. Conversion removes the two extra bottom
pixels, resizes the top-left 2400×1600 image to 900×600 with Lanczos, and writes
quality-90 optimized JPEGs. No old Civitai capture was used as an input. No real
Civitai artwork, username, metadata, or face photograph is intentionally
included. Loopback URLs visible in image details are intentional evidence that
the capture used the fictional fixture.

The About action is only in the native Mac menu, which the offscreen driver
cannot click. Its capture therefore used a two-line temporary `⌥⌘B` binding;
`about-capture-only.diff` and `source-inputs.json` record the exact diff and
binary hashes. The binding was removed, the original `src/main.rs` hash was
restored, and the exact-source app was rebuilt with strict codesign passing.
Frame 13 shows the in-app Guide with thumbnails from the preceding image
iteration; no self-referential fixed point is claimed. This package is
provenance evidence, **not legal clearance**.

## Contents

| Path | Purpose |
|---|---|
| `media/` | Exactly 34 approved PNGs used by the fictional catalogue; no other images |
| `examples/` | The 20 original PIL/sips example files used by the other captures |
| `guide-inventory.json` | Reviewed SHA-256, dimensions, and origin for every one of the 26 guide JPEGs |
| `examples-manifest.json` | Hashes and regeneration status for all 20 original examples |
| `generate-examples.py`, `update-camera-exif.py` | Exact generators recovered from the original Pi session |
| `regenerate-examples.sh`, `build-examples-manifest.py` | Clean rebuild wrapper and 20-file verifier |
| `build-guide-inventory.py` | Rebuilds the complete 26-image inventory |
| `mock-catalogue.json` | Sixteen fictional models and 34 image records |
| `media-provenance.json` | Source manifest, derivative operations, and media hashes |
| `people-manifest.json` | Every MPFB macro/facial target, camera calculation, input hash, and render hash |
| `people-guide-manifest.json` | The two identities and two views used for People captures |
| `render-people.py` | Exact Blender generator used for the final eight portraits |
| `generate-space.py` | Exact deterministic original space-art generator |
| `generate-mock-catalogue.py` | Fixture generator and optional Pillow-dependent server |
| `serve-mock-catalogue.py` | Dependency-free server for the pre-generated JSON and media |
| `build-people-guide.py` | Reproduces the four People images and manifest byte-for-byte |
| `capture-commands.txt` | Scratch-HOME setup and GPUI driver sequences, including the 2026-12-24 targeted recaptures |
| `build-capture-manifest.py` | Reproduces all 26 900×600 JPEG conversions and hashes |
| `capture-manifest.json` | All 26 PNG/JPEG dimensions, byte counts, and SHA-256 hashes |
| `about-capture-only.diff` | Removed two-line About keybinding used only for the offscreen capture |
| `source-inputs.json` | Exact application, tool, release-asset, and licence-input pins |
| `license-evidence/` | MPFB/MakeHuman terms, official Aileron CC0 evidence and font files, and Pillow's licence |
| `face-validation.txt` | Real YuNet/SFace test output for all eight final portraits |
| `vocabulary-validation.txt` | Real semantic inference using the replacement vocabulary |

## Rights and privacy evidence

### Original PIL examples and Aileron

`generate-examples.py` and the later `update-camera-exif.py` were recovered
unchanged from Pi session `01a27681-a8f3-731f-bb82-97723ff8fa2d` (lines 6493
and 7287). They draw every landscape, logo, dashboard, animation, document,
and 3D mesh locally; no network or personal image is an input. Nineteen files
regenerate byte-identically. `19-pyramid.3mf` has identical uncompressed
entries and only ZIP timestamps vary. HEIC and AVIF also regenerate
byte-identically from `20-hero.png` using macOS 27.2.1 `sips`.

The optional DejaVu paths do not exist, so Pillow 13.0.0 used its embedded
**Aileron Regular 1.102** subset. The official Dot Colon foundry page marks
Aileron **CC0 / No Rights Reserved** and permits modification and
redistribution. The official OTF and Pillow subset both identify version
1.102. The official page, both font files, hashes, and Pillow's licence are
retained in `license-evidence/`; see `Aileron-Provenance.txt`. Conflicting
secondary catalogue labels were not relied on.

### Synthetic people

MPFB2 **2.0.8**, tag `v2.0.8`, commit
`fc43cd5b9bb68878185e0aec43491f1005679f7b`, was downloaded from the official
release asset. Its SHA-256 is
`9762c5b478fa3b76e57594f42168cddfec0876d18ab4641df75571b9786ca667`.
The extension-layout repack only added the `mpfb/` prefix; all 2,217 files
were verified byte-identical after removing that prefix.

The MakeHuman system asset pack SHA-256 is
`b542127a8e25547c7c29c19f2d1d2adb9a664c80396ecd694095dbc8028a0107`.
Its retained catalogue marks the used hair, clothes, eyes, skins, and other
assets **CC0**. MPFB's retained `LICENSE.md` says that the MakeHuman team
makes no claim over output including exports, renderings, screenshots, and
saved model files. `LICENSE.ASSETS.md` contains CC0 1.0 and
`LICENSE.CODE.md` contains the MPFB source licence. These are retained as
evidence, not as a substitute for qualified review.

All people are 3D synthetic renders, not photographs of real people. No NASA
portrait, Generated Photos asset, Microsoft Face Synthetics asset, or other
identifiable-person source is used. Mirror, crop, and saturation derivatives
are recorded with hashes in `media-provenance.json`.

### Original space art

`generate-space.py` uses fixed seeds and only NumPy/Pillow drawing operations:
gradients, generated noise, stars, planets, rings, and moons. It loads no
external image, map, texture, or model.

### Fictional catalogue and privacy

All catalogue identities such as `avery_lab` and `space_lab` are fictional.
The fixture has 16 models and 34 images. Model download endpoints
intentionally return 404; no fictional model weight is represented as a real
download. The download-form capture was not submitted. Release builds retain
the existing Civitai hosts and HTTPS allowlists; the loopback fixture is
available only under `debug_assertions` and accepts explicit loopback roots.

### People grouping limitation

A scan of all eight identities grouped seven together and separated one. That
result is **not** presented as accurate identity grouping. The final People
captures instead use `person-3` and `person-7`, plus a horizontal-mirror view
of each. The final scan shows two cards with two photos/two faces each.
`build-people-guide.py` reproduced those four PNGs and the manifest
byte-for-byte. This is a documentation fixture, not a recognition accuracy
benchmark.

All eight final portraits passed AssetVault's real YuNet/SFace test with one
detected face and a normalized 128-dimensional embedding. Detection scores
were 0.900–0.948; see `face-validation.txt`.

## Reproduction

The exact scripts retain their original `/tmp/av-mpfb` and
`/tmp/av-mock-media` paths so the recorded inputs match the capture run.

1. Install Blender 5.3.0, MPFB2 2.0.8, and the pinned MakeHuman system assets
   at the paths in `render-people.py`. Python reproduction uses Python
   3.14.10, Pillow 13.0.0, and NumPy 2.5.5.
2. Run `regenerate-examples.sh /tmp/av-examples-rebuild` to rebuild and verify
   the 20 original examples. Non-macOS stops after the 18 direct files because
   HEIC/AVIF require `sips`; macOS completes all 20 and checks them.
3. Run `blender --background --python render-people.py`.
4. Run `python3 generate-space.py` to create the original space images and
   copy the portraits into `/tmp/av-mock-media`.
5. Run `python3 generate-mock-catalogue.py --port 8765` to regenerate the
   derivatives, JSON, and provenance before serving. On a machine without
   Pillow, copy the retained JSON/media to `/tmp` and use
   `serve-mock-catalogue.py` instead.
6. Use a fresh scratch `HOME`, `XDG_CONFIG_HOME`, `XDG_CACHE_HOME`, and
   `XDG_DATA_HOME`. Follow `capture-commands.txt`; never use a real home
   directory or start the downloader.
7. Run `build-people-guide.py`, `build-capture-manifest.py`, and
   `build-guide-inventory.py` to verify the derivative, all 26 JPEGs, and the
   full-guide outputs. The capture manifest records every source PNG hash;
   `source-inputs.json` records the application and temporary About-capture
   evidence. Async rendering means a repeated driver session is not promised
   to produce byte-identical PNGs.

Natural Earth is separate from these guide images. Its pinned GeoJSON,
terms evidence, generator, and byte-identical regeneration test are in
`docs/natural-earth/` and `scripts/build-land-data.py`.

Offline checks: `python3 scripts/test-guide-provenance.py` (7 tests) and
`python3 scripts/test-build-land-data.py` (1 test). The former pins all 26
JPEGs and capture records, all 34 mock images and loopback URLs, all 20
examples, and the original vocabulary without requiring Pillow.

## Replacement semantic vocabulary

`assets/tags/labels.txt` is now an original 140-label AssetVault vocabulary;
the byte-for-byte `AssetVault` list was removed. Two independent builds of
`labels.bin` were identical:

- `labels.txt` SHA-256 `040ce6ce911aa1999e000c337671f9ec937893e17ae0f6e0940ad26d4e3954c4`
- `labels.bin` SHA-256 `e3d472f0e086002effc45280dec762795134f416893dcab5c1017b2c3f1a7d7a`

The real inference test passed and ranked `3D render`, `person`,
`face close-up`, and `portrait` highly for a synthetic render. See
`vocabulary-validation.txt`.

## Remaining release gates

Do not interpret the replacements above as clearing every model or source
right:

- Google SigLIP 2 declares Apache-2.0 and WebLI training data. The pinned
  `onnx-community` conversion is no longer used: `scripts/export-siglip-onnx.py`
  now exports the canonical checkpoint directly with matching cross-platform
  hashes. WebLI and Danbooru evidence and limitations are in `docs/siglip-onnx/`;
  qualified dataset and derived-model review is still required.
- WD ViT Tagger v3 declares Apache-2.0 at
  `7f6b584d0bd3f55c4531f14ba3d4761b2bccdc0f`, but its card identifies
  Danbooru training images. That statement does not establish rights in every
  underlying image or tag; qualified review remains necessary.
- Natural Earth regeneration is now exact, but third-party contributor notices
  on its retained terms page still belong in distribution review.

These model/dataset and distribution evidence limitations remain independent
review items; refreshing the guide images does not clear them.
