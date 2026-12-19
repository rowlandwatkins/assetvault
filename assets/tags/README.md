# Semantic tag models

AssetVault's **Tags** inspector tab scores a photo against a local text-label
vocabulary using **SigLIP 2 base patch16-256** (Apache-2.0, Google;
ONNX conversion from `onnx-community/siglip2-base-patch16-256-ONNX`).

Committed here:

- `labels.txt` — human-readable label vocabulary (one label per line).
- `labels.bin` — precomputed text embeddings (`VLBL` format) for `labels.txt`.

Fetched and git-ignored (pin verified by `scripts/fetch-tag-models.sh`):

| File | Size | SHA-256 |
|---|---|---|
| `vision_model_fp16.onnx` | ~178 MB | `fe9ad8020a6d3d98d394c9be8f07064066135fc2f87ec11692de0b677c0ac4db` |

Run:

```shell
./scripts/fetch-tag-models.sh
```

Release bundles include `tags/vision_model_fp16.onnx`, `labels.bin` and
`labels.txt`. A custom vocabulary (for example Danbooru-style tags) can be
generated with `scripts/make-tag-labels.py`, which additionally needs the text
tower (`text_model_int8.onnx`, `tokenizer.json`; fetch with
`./scripts/fetch-tag-models.sh --with-builder`) and Python packages
`onnxruntime`, `numpy` and `tokenizers<1.0` (e.g. 0.23):

```shell
python3 scripts/make-tag-labels.py assets/tags assets/tags/labels.txt assets/tags/labels.bin
```

Model licence: SigLIP 2 (Apache-2.0), conversion by `onnx-community`. Labels
text is based on AssetVault' `assets/labels.txt`.
