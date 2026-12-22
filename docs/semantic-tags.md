# Semantic & Danbooru tags — design notes

AssetVault runs two local tag models in the **Tags** inspector tab:

| Model | Purpose | Files |
|---|---|---|
| SigLIP 2 base patch16-256 (Apache-2.0) | Zero-shot semantic labels: top 5 “Search model tags” with scores | `assets/tags/vision_model_fp16.onnx`, `labels.txt` → `labels.bin` |
| WD ViT Tagger v3 / WD14 (Apache-2.0) | Danbooru rating, character and general tags (useful for Civitai JPGs without EXIF) | `assets/tags/wd-vit-tagger-v3.onnx`, `danbooru_tags.csv` |

Tag inference runs in-process through the shared ONNX Runtime dynamic library on the CPU; tag sessions intentionally stay on CPU because Core ML's MLProgram compiler aborts on the WD14 graph. Tag models are fetched with `scripts/fetch-tag-models.sh`; releases bundle them under `tags/`. HEIC/HEIF/AVIF are decoded for analysis via macOS ImageIO (`sips`) private-temp fallback (`media::thumb::decode_bytes_for_analysis`).

## Decision: derived tag results are not persisted

**Tags are treated as derived data and are intentionally not stored on disk** — neither in `.pvlib` vaults nor in the folder SQLite/cache index.

- Results are computed off the UI thread when an image is selected and cached **in memory** for the session only.
- Vault tags are cleared when the vault is locked/closed or the folder/source changes; they are never written to the plaintext SQLite face index or disk caches.
- Rationale: tags depend on the model binary and label vocabulary/CSV. Any model or vocabulary update invalidates cached scores; persisting them would add stale-data invalidation, vocabulary-hash bookkeeping and vault growth for data that is cheap to recompute.
- If tag search/filtering or instant reopen after restart becomes a requirement, revisit with an explicit cache keyed by model/vocabulary hash — preferably session-local or optional cache, not mixed into the encrypted vault format.

## Face recognition is different

Face clusters/embeddings ARE persisted encrypted inside `.pvlib` using existing encrypted embedding records (plus user-assigned names and merge choices, which are user data rather than purely derived). See `docs/face-recognition-research.md` and `src/faces/vault.rs`. The plaintext folder SQLite index never contains vault data.

## Custom vocabularies

`assets/tags/labels.txt` is replaceable; regenerate `labels.bin` with `scripts/make-tag-labels.py` (needs the SigLIP 2 text tower; fetch with `scripts/fetch-tag-models.sh --with-builder`) and Python `onnxruntime`, `numpy`, `tokenizers<1.0`. Danbooru tags come from the dedicated WD14 model rather than SigLIP labels. The committed list is now an original 140-label AssetVault vocabulary; its text and deterministic embedding hashes are recorded in `assets/tags/README.md`.

## Provenance and distribution hold

Model cards and exact commits are recorded in `assets/tags/README.md` and packaged in `assets/notices/TAG_MODELS.txt`. SigLIP ONNX files are now exported directly from Google's canonical Apache-2.0 checkpoint with `scripts/export-siglip-onnx.py`; repeated Linux and Apple Silicon exports are byte-identical and `labels.bin` is unchanged. The Google base and WD model cards declare Apache-2.0, but WebLI and Danbooru source terms have separate limitations. Exact dataset evidence and the distinction between model weights and underlying images are in `docs/siglip-onnx/README.md`; qualified review is still required.

The former byte-for-byte AssetVault vocabulary was replaced, but `src/tags/mod.rs` and `src/tags/labels.rs` still have ported-code provenance to resolve against `AssetVault` at `ef79030b63b68d31ec58a4983e9d33ba940bd715`; `scripts/make-tag-labels.py` also needs comparison with `AssetVault/src/bin/make-labels.rs`. No explicit original-code licence was found. Obtain permission, complete a clean-room replacement, or keep the release held. See `docs/licensing.md` and `assets/guide/provenance/README.md`.
