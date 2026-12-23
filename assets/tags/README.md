# Semantic tag models

AssetVault's **Tags** inspector tab scores a photo against a local text-label
vocabulary using **SigLIP 2 base patch16-256**, and also predicts Danbooru tags
with **WD ViT Tagger v3** (SmilingWolf). This is especially useful for Civitai
JPGs that have no EXIF metadata. Model and source provenance is not fully
cleared; see **Distribution status** below and `docs/licensing.md`.

## Recipient notice and source access

**Modification notice — 2026-12-22.** `vision_model_fp16.onnx` is a modified
version of Google's canonical SigLIP 2 vision tower, converted from the pinned
Safetensors checkpoint to ONNX FP16. `text_model_int8.onnx` is a builder-only
modified version of the canonical text tower, converted and quantized to ONNX
INT8. `tokenizer.json` is copied unchanged. `labels.bin` is derived from the
original AssetVault `labels.txt` (maintainer authorship attestation, not
independent verification), not from a canonical Google label file. The
canonical Safetensors checkpoint is not included in the application package;
the reproduction script retrieves it and verifies its hash.

The application distributes `vision_model_fp16.onnx` and the unchanged pinned
WD model. The text tower and tokenizer are builder/reproduction inputs.
Inspection on 2026-12-23 found only `format: pt` in the canonical Safetensors
metadata and no copyright/licence metadata in the ONNX files (apart from the
text tower's quantization marker). This README and `THIRD_PARTY_NOTICES.txt`
therefore provide the accompanying notices; no embedded licence notice is
claimed.

Source-form attribution includes **Copyright 2024 Big Vision Authors** and,
for the earlier pinned ViT source, **Copyright 2022 Big Vision Authors**. Exact
files and hashes are recorded in `docs/siglip-onnx/big-vision-source-notices.txt`
(SHA-256 6aa67d3ebf95a8b9f76dfbca01eae3712caa860c0554c8904dac2dd66a53d276).
No separate NOTICE file was found in the reviewed inventories.

In application packages, see `../SOURCE-OFFER.md` and
`../THIRD_PARTY_NOTICES.txt` relative to this `tags/` directory. The corresponding
source archives contain `docs/siglip-onnx/review-2026-12-22.md`,
`docs/siglip-onnx/review-2026-12-23.md`, `wd-README.md`,
`big-vision-source-notices.txt`, `webli-qualified-review-packet-2026-12-23.md`,
`webli-review-sources/manifest.json` and its raw primary sources, export
manifests, validation reports, and `source-pins.json`. References to `docs/...` refer to those archives, not to
files inside the application bundle.

Committed here:

- `labels.txt` — original AssetVault semantic vocabulary (140 labels), authored
  2026-12-22; no third-party list imported.
- `labels.bin` — precomputed text embeddings (`VLBL` format, 140 entries at
  dimension 768) for `labels.txt`.
- `danbooru_tags.csv` — WD14 tag names/categories (ratings, characters,
  general tags).

Vocabulary hashes:

| File | SHA-256 |
|---|---|
| `labels.txt` | `040ce6ce911aa1999e000c337671f9ec937893e17ae0f6e0940ad26d4e3954c4` |
| `labels.bin` | `e3d472f0e086002effc45280dec762795134f416893dcab5c1017b2c3f1a7d7a` |

Fetched and git-ignored (pins verified by `scripts/fetch-tag-models.sh`):

| File | Approximate size | SHA-256 |
|---|---:|---|
| `vision_model_fp16.onnx` (SigLIP 2) | 186 MB | `bab6ac4d32c1da472082108f60ff75300286d29b881b3d881293da69bfdbaca3` |
| `wd-vit-tagger-v3.onnx` (WD14 Danbooru) | 378 MB | `35f23693620b668f4d53fd3c62bf65e40af739bc52c7eb0fbc49258b58d065b6` |
| `text_model_int8.onnx` (builder only) | 284 MB | `5e04f74aee07774d7898366174d8bc90b49e99e9d4970fa0046ce1828a78e16d` |
| `tokenizer.json` (builder only) | 34 MB | `cb9140fae3ac5122c972d37adf83e1248471a38147ad76f8215c8872c6fd8322` |

Run:

```shell
./scripts/fetch-tag-models.sh
```

Release bundles include both ONNX models, `labels.bin`, `labels.txt`,
`danbooru_tags.csv` and the licence/provenance notice. Regenerate the original
vocabulary's embeddings with the text tower and tokenizer (fetch with
`./scripts/fetch-tag-models.sh --with-builder`) and Python packages
`onnxruntime`, `numpy` and `tokenizers<1.0` (for example 0.23):

```shell
python3 scripts/make-tag-labels.py assets/tags assets/tags/labels.txt assets/tags/labels.bin
```

Two independent builds during the 2026-12-22 replacement were byte-identical.
The real inference test passed; its output is retained at
`assets/guide/provenance/vocabulary-validation.txt`.

## Attribution and exact origins

- **Google SigLIP 2 base patch16-256**, Apache-2.0, commit
  `3f9f96cb90da5dbc758b01813f2f6f1aee24c1ab`. Its card identifies WebLI as the
  pretraining dataset.
- **ONNX export by AssetVault**, using `scripts/export-siglip-onnx.py` and the
  canonical Google checkpoint above. No third-party ONNX conversion is
  downloaded. Repeated Linux and Apple Silicon model exports are byte-identical;
  regenerated labels are deterministic per platform and match within numerical
  tolerance, while the reviewed `labels.bin` remains unchanged. See
  `docs/siglip-onnx/README.md` and `docs/siglip-onnx/reproducibility.json`.
- **SmilingWolf WD ViT Tagger v3**, Apache-2.0, commit
  `7f6b584d0bd3f55c4531f14ba3d4761b2bccdc0f`. `danbooru_tags.csv` matches the
  upstream `selected_tags.csv` (SHA-256
  `298633d94d0031d2081c0893f29c82eab7f0df00b08483ba8f29d1e979441217`).
  The card identifies Danbooru training images with IDs modulo 0000–0899 and
  validation images modulo 0950–0999.
- **Vocabulary:** original AssetVault text (140 labels), authored by the
  maintainer on 2026-12-22; no third-party list is imported.

The Apache-2.0 text and these provenance notes are packaged in
`assets/notices/TAG_MODELS.txt` and `THIRD_PARTY_NOTICES.txt`. A model licence
statement is not a claim about rights to every image in a training dataset or
to a separate conversion.

## Distribution status

**HOLD — not legal clearance.** The following remain open:

1. The onnx-community conversion dependency has been removed and replaced by a
   reproducible canonical export. WebLI and Danbooru source terms and their
   limitations are packaged in `docs/siglip-onnx/`; maintainer dataset and
   derived-model review is still required and is not legal clearance. See
   `docs/siglip-onnx/webli-qualified-review-packet-2026-12-23.md`. The
   maintainer is the sole reviewer/contact; no external reviewer or written
   response **from the maintainer** is required. No target jurisdiction or
   release approval decision is recorded. Third-party evidence questions remain
   independent.
2. Maintainer review of WD/Danbooru model and tag distribution, including the
   underlying dataset material and Danbooru's uploader-warranty limitation.

Do not tag or publish a new release on the assumption that an Apache-2.0 model
label resolves all of these questions.
