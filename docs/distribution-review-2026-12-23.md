# AssetVault distribution review — 2026-12-23

## Status: PUBLISHED — v0.5.4 with documented follow-ups, not legal clearance

This review covers the current MIT working tree and the subsequent
distribution/WebLI review corrections documented here. It is an engineering inventory, not legal
advice or maintainer distribution sign-off. AssetVault's own code is MIT; that
does not relicense bundled components or resolve their distribution terms.

**v0.5.4 is published** with 22 byte-verified assets. The maintainer is the
sole developer/reviewer/contact and has determined that no external reviewer or
written response **from the maintainer** is required. Third-party rights/evidence
questions, substantive maintainer distribution decisions and native updater
follow-ups remain independent and open; publication is not legal clearance.

## Maintainer disposition — 2026-12-23

The maintainer elected **keep all current components** and proceed with
candidate validation and conditional v0.5.4 preparation. This is a maintainer
disposition, not independent legal clearance, a waiver of documented evidence
limitations, or approval to tag/push. Final artifact validation and the final
release decision remain open.

## 1. Actual package evidence

A current Linux release binary was built offline and packaged with
`scripts/package-candidate.py`.

| Check | Result |
|---|---|
| Full archive | 21 members |
| Core archive | 19 members; the two large tag ONNX files are omitted as designed |
| Project licence | MIT text, SHA-256 `708027980dee410cc08b43c2f26b2f73c23f8cdfcb276bc80c9acbbeabd32922` |
| SigLIP vision | SHA-256 `bab6ac4d32c1da472082108f60ff75300286d29b881b3d881293da69bfdbaca3` |
| WD model | SHA-256 `35f23693620b668f4d53fd3c62bf65e40af739bc52c7eb0fbc49258b58d065b6` |
| Builder-only text tower | Correctly absent from the application archive |
| Source information | `SOURCE-OFFER.md` is present as optional information; archives without it are accepted by the verifier |
| Notice roll-up | Rust dependency, macOS playback, and Windows playback/toolchain sections are present |

The first artifact inspection found two recipient-notice gaps: no explicit
per-file modification notice and no exact Big Vision Authors attribution.
Those were corrected in `assets/tags/README.md` and
`assets/notices/TAG_MODELS.txt`. Final rebuilt-artifact results are recorded in
section 7.

## 2. Notice and source-delivery findings

| Area | Current engineering evidence | Remaining gate |
|---|---|---|
| Project licence | `LICENSE` and `Cargo.toml` now say MIT; packaging metadata also says MIT. | Confirm every final package retains the MIT text and does not describe the complete bundle as MIT-only. |
| Modification notices | Vision FP16 and builder-only text INT8 conversions, unchanged tokenizer, and derived `labels.bin` are now described explicitly. | Maintainer must confirm prominence and accuracy for every distributed derivative. |
| Source-form attribution | Exact `Copyright 2024 Big Vision Authors` and `Copyright 2022 Big Vision Authors` lines and source hashes are included. No separate NOTICE file was found in the reviewed inventories. | Confirm whether any other source form carries additional notice requirements. |
| Rust notices | `assets/notices/rust-dependencies.txt` is included in the aggregated notice file. | Rerun dependency inventory/audit on the final lockfile and inspect file-level exceptions. |
| Native playback notices | `assets/notices/macos-playback.txt` and `windows-playback.txt` are included. | Reconcile them with final link maps and actual shipped files; package-level metadata is not enough. |
| Source archives | Both packagers now omit nonexistent `provenance/upstream/*` paths and include current review/evidence files. | Prove deterministic creation, extraction, restoration, and recipient rebuild from the final archives. |
| Optional source information | `SOURCE-OFFER.md` is optional and its contents are verified when present. | Do not represent it as a GPL corresponding-source offer or as proof that third-party obligations are satisfied. |

The older 2026-12-22 statement that notices are limited to icons, models and
ONNX Runtime is stale: the generator now includes Rust and native playback
sections. That does **not** establish that corresponding source is complete.
`docs/multimedia.md` still marks its packets private, `release_ready: false`,
and incomplete for host toolchains, generated inputs and some headers.

## 3. Native distribution gates

| Component | Engineering evidence | Required before distribution |
|---|---|---|
| Default macOS playback | Exact bottle/UUID locks and native notice inventory exist. | Final CI artifact inventory, compile/link map, corresponding source and patches, recipient relink/build instructions, clean-host launch, and maintainer GPL/LGPL review. |
| Default Windows playback | Pinned 16-DLL report and native notice inventory exist. | Exact linked components and build options, complete source/build recipes, CRT/runtime notices, recipient instructions, native application smoke and updater tests, and maintainer review. |
| MinGW/compiler runtime | Signed package/source evidence and toolchain review exist. | GCC Runtime Library Exception applicability per object, winpthreads/MinGW CRT members, generated Unicode/Vulkan inputs, and file-specific notices. |
| Linux system libmpv | The application uses the distribution's `libmpv.so.2`, not the macOS bundle. | Confirm target-distribution versions, linkage obligations, codec terms and actual CI binary dependencies. |
| Intel oneAPI/AppImage | Historical inventory found five Intel runtime files and unsatisfied redistribution conditions. | **AppImage is discontinued and remains no-publish.** Do not rebuild it for this release or imply that old artifacts are cleared. |
| Rust dependencies | Expanded notice inventory and lockfile evidence exist. | Rerun `cargo audit` and registry/yanked checks on the final lockfile; track unmaintained crates separately from vulnerabilities. |
| Guide/media/fonts/map | Synthetic guide media, Aileron evidence, Natural Earth input and regenerated examples are present. | Inspect final packaged assets and retain required attribution and privacy limits. |

## 4. Model and dataset review

The separate [model evidence review](siglip-onnx/review-2026-12-23.md) records
the exact SigLIP/WebLI and WD/Danbooru pins, raw cards, grant direction,
missing dataset specification, and tag-compilation questions. In particular:

- Google's Apache-2.0 card is model-level evidence, not proof of every WebLI
  image's rights or a signed assignment.
- The WebLI datasheet's no-distribution answer is not an express derivative-
  model licence; the earlier PaLI paper's CC BY label is not a dataset licence.
  The separately pinned SigLIP 2 paper describes WebLI training but does not
  identify the exact dataset snapshot or grant rights in derivative weights.
  See `siglip-onnx/webli-qualified-review-packet-2026-12-23.md`.
- SigLIP 2's *CLIP the Bias* and *No Filter* references describe M4 and
  `globe`/`en`/`globe-tl` variants, while the PaLI datasheet records 2021–2022
  collection and a refreshable “stable version.” The exact checkpoint snapshot
  remains unconfirmed. The former maintainer-review request is an **unused
  historical draft**, not an active gate for that step; third-party evidence
  questions remain independent. See
  `siglip-onnx/webli-external-review-request-2026-12-23.md` and
  `siglip-onnx/webli-evidence-extract.json`.
- Danbooru's terms record an **uploader-to-Danbooru** grant, not a documented
  direct sublicense to AssetVault or its recipients.
- `datasets/aibooru.json` is absent from the reviewed training branches and the
  full WD checkpoint contains no dataset/licence metadata.
- Tag CSV compilation, selection/arrangement and any database rights remain
  open.

These are external legal/author questions, not issues that can be closed by a
README edit or a model-card label.

## 5. Release mechanics

- `Cargo.toml` and `Cargo.lock` are **0.5.4**, and tag **v0.5.4** is published at
  <https://github.com/rowlandwatkins/assetvault/releases/tag/v0.5.4> with 22
  verified assets. The initial publish job rejected directory uploads; the
  workflow now selects regular files only, and the existing artifacts were
  verified and published without moving the tag.
- `origin` is restored to `https://github.com/rowlandwatkins/assetvault.git`.
  Remote HEAD is `4db378891eade530e6380c14423aad40ba4413f10507ffaf4c8027bfc886da5d`,
  while the local rewritten history differs. Review divergence before any push;
  do not force-push accidentally.
- The three remote CI branches are not needed for the tag-triggered release
  workflow. Their commit subjects are present in local `master`, but remote
  cleanup and any redaction/force-push require a separate deliberate plan.
- Final deterministic source archives, exact application artifacts, update
  manifest signatures and recipient restoration tests must be regenerated after
  the last content change.

## 6. Required maintainer sign-offs

- [ ] Maintainer distribution/licence review of the exact final binaries and
      their third-party terms, codec patents and proprietary runtime terms.
- [ ] Complete corresponding-source, notice and recipient build/relink packages
      for default macOS and Windows playback, with restoration evidence.
- [ ] GCC exception, winpthreads/MinGW CRT and generated-input review.
- [ ] Maintainer Google/WebLI grantor, derivative-weight and jurisdiction
      review; no external reviewer or written response **from the maintainer**
      is required.
- [ ] Written SmilingWolf/Danbooru chain-of-title confirmation for the exact WD
      ONNX and downstream recipients, or a maintainer-approved disable/replace
      decision. This third-party evidence question is independent of the
      maintainer review-contact decision.
- [ ] Maintainer tag CSV compilation and any database-rights review.
- [ ] Separate treatment of earlier released artifacts.
- [ ] Final native macOS/Windows artifact, clean-host, updater and recipient
      rebuild acceptance.
- [ ] Maintainer decision, jurisdiction (if selected), date and conditions recorded.

## 7. Validation

- The rebuilt Linux `full.tar.gz` (21 members) and `core.tar.gz` (19 members)
  passed MIT licence, model-hash, modification/attribution notice and normalized
  source-offer link checks. The builder-only text model was absent as intended.
- Both deterministic source archive pairs matched byte-for-byte. Extracted
  archives passed all **5 WebLI**, 7 guide-provenance and 10 candidate-packaging
  tests, and both regenerated every native notice and inventory byte-identically.
- All **580 macOS `SHA256SUMS` entries** passed. No `provenance/upstream/*`
  paths remain, and the new review/raw-card/source-notice/primary-source files
  are present.
- Full Rust suite: **343 passed, 0 failed, 4 ignored**. Clippy with warnings
  denied passed. Candidate packaging (10), update manifest (5), migration (4)
  and Windows toolchain (6) checks passed. `git diff --check` passed.
- Exact archive hashes are recorded in the review session rather than embedded
  in these documents, avoiding self-referential archive hashes.
- Native macOS and Windows **application** archives were not rebuilt in this
  review. Their exact final content, signatures, links and recipient restoration
  remain external release gates.
