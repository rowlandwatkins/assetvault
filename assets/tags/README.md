# Semantic tag models

AssetVault's **Tags** inspector tab scores a photo against a local text-label
vocabulary using **SigLIP 2 base patch16-256**, and also predicts Danbooru tags
with **WD ViT Tagger v3** (SmilingWolf). This is especially useful for Civitai
JPGs that have no EXIF metadata. Model and source provenance is not fully
cleared; see **Distribution status** below and `docs/licensing.md`.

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
- **Vocabulary:** original AssetVault text, not the former byte-for-byte copy
  of `AssetVault` at `ef79030b63b68d31ec58a4983e9d33ba940bd715`.

The Apache-2.0 text and these provenance notes are packaged in
`assets/notices/TAG_MODELS.txt` and `THIRD_PARTY_NOTICES.txt`. A model licence
statement is not a claim about rights to every image in a training dataset or
to a separate conversion.

## Distribution status

**HOLD — not legal clearance.** The following remain open:

1. The onnx-community conversion dependency has been removed and replaced by a
   reproducible canonical export. WebLI and Danbooru source terms and their
   limitations are packaged in `docs/siglip-onnx/`; qualified dataset and
   derived-model review is still required and is not legal clearance.
2. Qualified review of WD/Danbooru model and tag distribution, including the
   underlying dataset material and Danbooru's uploader-warranty limitation.
3. Ported source-code provenance. `src/tags/mod.rs` explicitly identifies a
   AssetVault port; `src/tags/labels.rs` closely mirrors `AssetVault/src/lib.rs`
   and `AssetVault/src/media/labels.rs`, and `scripts/make-tag-labels.py`
   needs comparison with `AssetVault/src/bin/make-labels.rs`. No explicit
   upstream AssetVault licence was found. Replacing `labels.txt` does not clear
   these source files. Obtain permission, complete a clean-room replacement,
   or keep the release held for qualified review.

Do not tag or publish a new release on the assumption that an Apache-2.0 model
label resolves all of these questions.
