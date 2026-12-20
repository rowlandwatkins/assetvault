# Semantic tag models

AssetVault's **Tags** inspector tab scores a photo against a local text-label
vocabulary using **SigLIP 2 base patch16-256** (Apache-2.0, Google;
ONNX conversion from `onnx-community/siglip2-base-patch16-256-ONNX`), and also
predicts Danbooru tags with **WD ViT Tagger v3** (SmilingWolf, Apache-2.0).
This is especially useful for Civitai JPGs that have no EXIF metadata.

Committed here:

- `labels.txt` — human-readable SigLIP label vocabulary (one label per line).
- `labels.bin` — precomputed text embeddings (`VLBL` format) for `labels.txt`.
- `danbooru_tags.csv` — WD14 tag names/categories (ratings, characters,
  general tags).

Fetched and git-ignored (pins verified by `scripts/fetch-tag-models.sh`):

| File | Size | SHA-256 |
|---|---|---|
| `vision_model_fp16.onnx` (SigLIP 2) | ~178 MB | `fe9ad8020a6d3d98d394c9be8f07064066135fc2f87ec11692de0b677c0ac4db` |
| `wd-vit-tagger-v3.onnx` (WD14 Danbooru) | ~378 MB | `35f23693620b668f4d53fd3c62bf65e40af739bc52c7eb0fbc49258b58d065b6` |

Run:

```shell
./scripts/fetch-tag-models.sh
```

Release bundles include both ONNX models, `labels.bin`, `labels.txt`,
`danbooru_tags.csv` and the licence notice. A custom vocabulary (for example Danbooru-style tags) can be
generated with `scripts/make-tag-labels.py`, which additionally needs the text
tower (`text_model_int8.onnx`, `tokenizer.json`; fetch with
`./scripts/fetch-tag-models.sh --with-builder`) and Python packages
`onnxruntime`, `numpy` and `tokenizers<1.0` (e.g. 0.23):

```shell
python3 scripts/make-tag-labels.py assets/tags assets/tags/labels.txt assets/tags/labels.bin
```

## Attribution

- Google SigLIP 2 base patch16-256, Apache-2.0; [ONNX conversion by
  onnx-community](https://huggingface.co/onnx-community/siglip2-base-patch16-256-ONNX).
  AssetVault's `scripts/make-tag-labels.py` uses the text tower to produce
  `labels.bin` from `labels.txt`, based on AssetVault' `assets/labels.txt`.
- [SmilingWolf WD ViT Tagger v3](https://huggingface.co/SmilingWolf/wd-vit-tagger-v3),
  Apache-2.0. `danbooru_tags.csv` matches the upstream `selected_tags.csv`
  (SHA-256 `298633d94d0031d2081c0893f29c82eab7f0df00b08483ba8f29d1e979441217`).

The Apache-2.0 text for both models is in `licenses/wd-vit-tagger-v3-LICENSE.txt`
  and the packaged `../THIRD_PARTY_NOTICES.txt`. Model licence statements are
  not a claim about rights to every image in a training dataset.
