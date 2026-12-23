# Google / WebLI external review request — UNUSED HISTORICAL DRAFT

> **Maintainer decision — 2026-12-23: no external reviewer or written response
> from the maintainer is required.** The maintainer is the sole
> developer/reviewer/contact. This document is retained only as an unused
> historical draft for that review step, not as an active release gate. Do not
> send it unless the maintainer later changes that decision. This does not
> waive any third-party rights, permissions, or evidence questions.

**Status: unused draft for the maintainer review step. No request has been
sent, no response from the maintainer is required, and no approval has been
given.** The historical questions below are not legal
advice, a legal opinion, or a representation that Google, a dataset owner, or
any reviewer has accepted any proposition. No personal email addresses are
included here.

## 1. Exact materials to provide

Provide the reviewer with the exact source archives and this evidence index,
not merely a model name or a screenshot:

- Canonical model: `google/siglip2-base-patch16-256`, commit
  `3f9f96cb90da5dbc758b01813f2f6f1aee24c1ab`.
- Canonical Safetensors SHA-256:
  `6125cacc01fa93bdc98a0c5101cefcd69b2ed1f8ab4f38d86f4ad5984f5dc863`.
- Application ONNX: `vision_model_fp16.onnx`, SHA-256
  `bab6ac4d32c1da472082108f60ff75300286d29b881b3d881293da69bfdbaca3`.
- Builder-only ONNX: `text_model_int8.onnx`, SHA-256
  `5e04f74aee07774d7898366174d8bc90b49e99e9d4970fa0046ce1828a78e16d`.
- Canonical card: `canonical-README.md`, SHA-256
  `3f093559c3a18d94d9336249cf2e4e42ec8752413f07eb6634e2820e4ea120ad`.
- Review packet: [`webli-qualified-review-packet-2026-12-23.md`](webli-qualified-review-packet-2026-12-23.md).
- Primary-source manifest: [`webli-review-sources/manifest.json`](webli-review-sources/manifest.json).
- Normalized verbatim excerpts: [`webli-evidence-extract.json`](webli-evidence-extract.json).
- Export manifest, validation reports, reproduction record, conversion scripts,
  recipient modification notices, and exact Big Vision Authors attribution.

The application distributes the vision ONNX and tag metadata, not the
canonical Safetensors checkpoint, WebLI images, or a WebLI dataset. The text
ONNX is a builder/reproduction input. The WD/Danbooru model and CSV are
separate works and are outside this request.

## 2. Request to a qualified reviewer

Please provide a written, dated assessment identifying the reviewer, the
jurisdictions reviewed, the materials relied on, the decision, and any
conditions or remaining restrictions. In particular:

1. **Grantor and scope.** Does the evidence establish Google's authority to
   license the exact canonical weights and the AssetVault ONNX derivatives in
   Source and Object forms? What additional grantor or chain-of-title evidence
   is required?
2. **Apache-2.0.** Are the complete licence text, per-file FP16/INT8
   modification notices, unchanged-tokenizer statement, derived-label
   explanation, exact `Copyright 2024 Big Vision Authors` and
   `Copyright 2022 Big Vision Authors` attributions, and NOTICE inventory
   sufficient for each final package? Are any additional source-form notices
   required?
3. **Training and distribution.** Analyze Google's collection/training,
   AssetVault's conversion and commercial distribution, and recipients' use
   separately. Identify the governing law and connecting facts for each.
4. **WebLI evidence.** What weight, if any, should be given to the canonical
   card, the SigLIP 2 paper, the earlier PaLI/WebLI datasheet, and the
   filtering papers? Do any rightsholder reservations, dataset terms, or
   technical measures apply?
5. **Derivative-weight analysis.** Are the weights copies, derivative works,
   or non-infringing statistical artifacts under the applicable law? Is
   technical memorization, extraction, or market-substitution evidence needed?
   No such study has been performed.
6. **Earlier artifacts.** Do earlier released AssetVault artifacts require
   separate notices, restrictions, or remediation?
7. **Decision.** State whether distribution may proceed, must remain on HOLD,
   or requires specified changes. Please do not treat this request as a
   request to rubber-stamp the engineering packet.

## 3. Request to Google / the WebLI dataset owner

Please confirm in writing, for the exact checkpoint identified above:

1. The exact WebLI snapshot or release used for training, including a dataset
   manifest, version identifier, collection date range, and hash or other
   durable identifier if available.
2. Whether the 2021–2022 PaLI/WebLI datasheet describes that snapshot. The
   datasheet says the dataset is a “stable version” that will be refreshed;
   later descriptions must not be assumed to describe the same bytes.
3. The exact filtering and curation pipeline used for this checkpoint,
   including the applicable WebLI subset (`globe`, `en`, `globe-tl`, or another
   variant), quality filters, language mixture, deduplication, and the versions
   of any `CLIP the Bias`/M4 or `No Filter` methods used.
4. The rights and terms applicable to the training images, alt-text, OCR and
   metadata, including any rightsholder reservations or restrictions relevant
   to training, format conversion, model-weight distribution, and downstream
   recipients.
5. Whether Google authorizes distribution of the exact canonical weights and
   AssetVault's ONNX derivatives to recipients, and whether any additional
   attribution, NOTICE, source-access, or use restrictions apply.
6. Whether Google has performed or can provide any memorization, extraction,
   or market-substitution assessment relevant to the exact weights. Absence of
   a study must not be represented as evidence that memorization is impossible.
7. An official contact and a dated written response that can be retained with
   the release evidence.

## 4. Historical facts to supply only if external review is later requested

- Training and export locations, if known; do not guess them.
- Intended distribution territories and recipient categories.
- Whether distribution is commercial, and the relevant business model.
- The exact final macOS, Windows and Linux artifacts and their hashes.
- Earlier released versions and territories that need separate treatment.
- Selected qualified reviewer and official Google/WebLI contact channel.
- The maintainer's requested decision deadline and permitted follow-up contact.

## 5. Response record — not required under the maintainer's decision

| Item | Record |
|---|---|
| Reviewer / contact | **Maintainer — sole developer/reviewer/contact** |
| Google/WebLI respondent / official channel | **Not contacted — no maintainer response required; third-party questions remain independent** |
| Maintainer review request sent date | **Not sent — not required** |
| Maintainer review response received date | **Not required from the maintainer** |
| Jurisdictions reviewed | **None selected** |
| Decision and conditions | **HOLD / no approval** |
| Evidence reference for response | **None** |

**This unused draft is not an active gate. No external confirmation, legal
clearance, or release approval exists.**
