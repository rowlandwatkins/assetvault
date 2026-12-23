# SigLIP ONNX export and dataset provenance

## Engineering result

AssetVault no longer downloads or depends on the `onnx-community` SigLIP ONNX
conversion. `scripts/export-siglip-onnx.py` exports the separate vision and text
towers directly from Google's canonical **Apache-2.0** checkpoint at commit
`3f9f96cb90da5dbc758b01813f2f6f1aee24c1ab`.

The canonical Safetensors SHA-256 is
`6125cacc01fa93bdc98a0c5101cefcd69b2ed1f8ab4f38d86f4ad5984f5dc863`.
The canonical tokenizer is byte-identical to the previous tokenizer:
`cb9140fae3ac5122c972d37adf83e1248471a38147ad76f8215c8872c6fd8322`.

New output pins:

| File | Bytes | SHA-256 |
|---|---:|---|
| `vision_model_fp16.onnx` | 186,131,935 | `bab6ac4d32c1da472082108f60ff75300286d29b881b3d881293da69bfdbaca3` |
| `text_model_int8.onnx` | 283,512,059 | `5e04f74aee07774d7898366174d8bc90b49e99e9d4970fa0046ce1828a78e16d` |
| `labels.bin` | 431,635 | `e3d472f0e086002effc45280dec762795134f416893dcab5c1017b2c3f1a7d7a` |

Repeated Linux exports and an Apple Silicon export produced byte-identical
model files for both towers. The reviewed `labels.bin` is unchanged. Independent
regeneration is deterministic on each platform; ARM64 and x86 can produce
different label bytes because of floating-point kernels, so validation uses
same-platform determinism and numerical tolerance rather than requiring one
universal label hash. See `reproducibility.json`, `export-manifest.json`,
`validation.json`, and `validation-macos.json`.

### Numerical and application validation

- New vision versus previous vision: cosine **0.9999998596**, maximum absolute
  difference **0.00390625**.
- New vision versus canonical FP32 PyTorch: cosine **0.9999985194**, maximum
  absolute difference **0.00630713**.
- All **140** new INT8 text embeddings are bit-for-bit identical to the
  previous INT8 model.
- FP32 text export versus canonical PyTorch: minimum cosine above
  **0.999999999999**.
- INT8 versus FP32 has the expected quantization error: minimum cosine
  **0.88406138**, mean cosine **0.96551203**, maximum relative L2 **0.49304912**.
  The validator records these bounds rather than hiding them.
- Regenerated labels are deterministic on each platform and match the reviewed
  vectors within tolerance (minimum cosine **0.99886890**, maximum absolute
  difference **0.00633540**, maximum relative L2 **0.04754160**). Linux
  regeneration is also byte-identical to the reviewed file; ARM64 regeneration
  has SHA-256 `93b8280103e315d9886dbcb72df4ff6bf9e1b694f37dcd9be4cdd9da7327553f`.
  The reviewed file is never replaced by platform output.
- AssetVault's Rust inference test passes with the new vision model and the
  same rounded top-five labels and scores: `3D render` 0.109, `person` 0.098,
  `face close-up` 0.098, `portrait` 0.086, `smooth texture` 0.081.

The previous converter is used only as a historical numerical comparison; it
is not downloaded by the build or used as the validation reference.

## Reproduction

`./scripts/fetch-tag-models.sh --with-builder` creates an isolated environment,
installs the hash-locked requirements, downloads the canonical checkpoint,
exports both towers, and runs validation. A default fetch exports only the
vision tower needed by the application. `--wd-only` fetches just WD ViT when a
verified SigLIP export is supplied separately.

The equivalent explicit commands are:

```shell
python3.13 -m venv target/siglip-venv
target/siglip-venv/bin/python -m pip install --require-hashes \
  --extra-index-url https://download.pytorch.org/whl/cpu \
  -r scripts/siglip-export-requirements.txt
target/siglip-venv/bin/python scripts/export-siglip-onnx.py \
  --canonical-dir target/siglip-canonical \
  --output-dir assets/tags --with-text
```

`scripts/siglip-export-requirements.txt` is a universal, hash-locked dependency
set generated from `scripts/siglip-export-requirements.in`. CI uses Python
3.13 and caches `target/siglip-venv`, `target/siglip-canonical`, and the
exported models. The exporter fails if canonical or output hashes differ.

## WebLI evidence and limits

- Google's model card declares **Apache-2.0** for the canonical model weights.
- The retained arXiv HTML is the earlier **PaLI** paper (2209.06794v4), with
  WebLI dataset details and datasheet appendices; it is not the SigLIP 2 paper.
  Its **CC BY 4.0** label applies to the paper, not automatically to every image
  or to the WebLI dataset.
- The WebLI datasheet's Distribution answer says the dataset will **not** be
  distributed to third parties. AssetVault does not distribute WebLI or its
  images; it distributes model weights and a locally reproduced ONNX format.
- The datasheet also describes web-collected images and texts, filtering, and
  the absence of an ethical review process. Those facts do not prove that every
  underlying image is public domain or independently licensed.
- The separately retained **SigLIP 2** paper (2502.14786v1) states in §2.1 that
  WebLI contains 10 billion images and 12 billion alt-texts across 109 languages,
  with a 90% English/10% non-English mixture and filtering. This describes the
  training recipe but does not pin the exact dataset snapshot or grant rights in
  images or derivative weights. See `webli-review-sources/siglip2-paper.html`
  and `webli-review-sources/siglip2-abs.html`.
- SigLIP 2's filtering references are *CLIP the Bias* (M4, 2403.04547v1) and
  *No Filter* (2405.13777v3), which describes `globe`, `en`, and `globe-tl`
  WebLI subsets. Both display arXiv's perpetual non-exclusive licence, not CC
  BY. These methods and variants do not identify the checkpoint's exact
  filtering release.
- The PaLI datasheet records **2021–2022** collection, **no ethical review**,
  likely offensive web-collected content, and a “stable version” subject to
  refresh. Its distribution answer does not establish the terms or snapshot for
  the pinned SigLIP 2 checkpoint.

Accordingly, the opaque converter question is closed, but no claim is made
that WebLI's underlying images have been independently cleared. The canonical
model licence, datasheet, paper, and this distinction are preserved for
maintainer review in `canonical-README.md`, `webli-paper.html`,
`webli-review-sources/siglip2-paper.html`, `google-model-api.json`, and
`big-vision-LICENSE`. The detailed grantor,
Apache-notice and jurisdiction questions are in
[`webli-qualified-review-packet-2026-12-23.md`](webli-qualified-review-packet-2026-12-23.md),
with raw primary sources indexed by
[`webli-review-sources/manifest.json`](webli-review-sources/manifest.json).
Normalized verbatim excerpts are in
[`webli-evidence-extract.json`](webli-evidence-extract.json). The former
external questions are retained in the **unused historical draft**
[`webli-external-review-request-2026-12-23.md`](webli-external-review-request-2026-12-23.md).
The maintainer is the sole developer/reviewer/contact; no external reviewer or
written response **from the maintainer** is required. No target jurisdiction or
release approval decision is recorded. Third-party rights and evidence
questions remain independent.

## Danbooru evidence and limits

- SmilingWolf's WD ViT Tagger v3 card declares **Apache-2.0** at commit
  `7f6b584d0bd3f55c4531f14ba3d4761b2bccdc0f` and identifies Danbooru training
  images.
- By submitting content, the uploader grants Danbooru a worldwide,
  royalty-free, perpetual, irrevocable, non-exclusive, transferable, and
  sublicensable licence to use, copy, modify, adapt, distribute, create
  derivative works from, allow downloads of, and display user content. The
  retained terms do not themselves document a direct sublicense to AssetVault
  or its recipients.
- The same terms require uploaders to represent that they have the necessary
  rights and disclaim Danbooru's responsibility for user content. This is not a
  guarantee that every uploader actually owned or licensed every image.
- The terms also say factual information is generally not copyrightable and
  explicitly include tags among examples. AssetVault distributes no Danbooru
  images; `danbooru_tags.csv` contains tag names, categories, and counts.
  That statement does not separately resolve compilation or database rights.

The raw model card, API metadata, Danbooru terms, and Danbooru's separate software
licence are retained in `wd-README.md`, `wd-model-api.json`, `danbooru-terms.erb`, and
`danbooru-LICENSE`. These sources are evidence for maintainer review, not a
legal conclusion that all training images or derived weights are cleared.

## Status

The **onnx-community conversion dependency is removed** and the reproduction
path is tested. WebLI and Danbooru evidence is now explicit and packaged, but
**maintainer distribution review is still required**. This document is not
legal advice or legal clearance. See the current
[model evidence review](review-2026-12-23.md) and
[distribution review](../distribution-review-2026-12-23.md) for current findings
and open maintainer distribution decisions.
