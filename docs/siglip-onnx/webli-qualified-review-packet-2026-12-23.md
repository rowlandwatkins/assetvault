# Google / WebLI item 1 — maintainer distribution-review packet

**Status: HOLD — engineering packet complete; maintainer-led review, with no legal clearance or release approval.**

**Maintainer disposition — 2026-12-23:** keep all current components and
proceed with candidate validation and conditional v0.5.4 preparation. This is
not independent legal clearance or final release approval; documented evidence
limitations remain.

This packet supports review of Google's authority to license the exact SigLIP
weights, Apache-2.0 notice compliance, and jurisdiction-specific training-data
questions. It is not legal advice, a legal opinion, or a determination that
training, conversion, distribution, or recipient use is lawful. **No target
jurisdiction, release decision, or approval date has been selected or
recorded.** The maintainer is the sole developer/reviewer/contact and has
determined that no external reviewer or written response **from the
maintainer** is required. Third-party rights and evidence questions remain
independent. The matrix below is issue-spotting for maintainer review and any
adviser the maintainer chooses, not a legal conclusion.

The raw primary sources and their exact hashes are indexed in
[`webli-review-sources/manifest.json`](webli-review-sources/manifest.json).
AssetVault's own code is MIT; third-party licence and notice questions remain
independent.

## 1. Exact work and distribution scope

- Canonical model: `google/siglip2-base-patch16-256`, commit
  `3f9f96cb90da5dbc758b01813f2f6f1aee24c1ab`.
- Canonical Safetensors SHA-256:
  `6125cacc01fa93bdc98a0c5101cefcd69b2ed1f8ab4f38d86f4ad5984f5dc863`.
- Canonical tokenizer SHA-256:
  `cb9140fae3ac5122c972d37adf83e1248471a38147ad76f8215c8872c6fd8322`.
- Application derivative: `vision_model_fp16.onnx`, SHA-256
  `bab6ac4d32c1da472082108f60ff75300286d29b881b3d881293da69bfdbaca3`.
- Builder-only derivative: `text_model_int8.onnx`, SHA-256
  `5e04f74aee07774d7898366174d8bc90b49e99e9d4970fa0046ce1828a78e16d`.
- `tokenizer.json` is copied unchanged. `labels.bin` is derived from
  AssetVault's original 140-label vocabulary; maintainer authorship is an
  attestation, not independent ownership verification.
- The application does not include the canonical Safetensors checkpoint or
  WebLI images/dataset files. The reproduction script fetches and hash-checks
  the canonical checkpoint on demand.
- The WD model and Danbooru CSV are separate works with a separate open
  chain-of-title review; they are not covered by this packet's WebLI analysis.

## 2. Grantor and source-form evidence

| Evidence | Relevance | Limit |
|---|---|---|
| Hugging Face raw model card and API | The `google` account's card expressly declares `license: apache-2.0` at the pinned commit. Card SHA-256 `3f093559c3a18d94d9336249cf2e4e42ec8752413f07eb6634e2820e4ea120ad`. | Strong model-level evidence, but not a signed assignment or independent proof of every training image's rights. |
| `google-research/big_vision` | Official Google Research repository with Apache-2.0 LICENSE, SHA-256 `43070e2d4e532684de521b885f385d0841030efa2b1a20bafb76133a5e1379c1`, and SigLIP 2 project/checkpoint documentation. | Repository ownership and source-code licensing do not alone prove ownership of every model weight or training input. |
| Source headers | SigLIP 2-related files state `Copyright 2024 Big Vision Authors`; the earlier pinned ViT states `Copyright 2022 Big Vision Authors`. Exact files and hashes are in `big-vision-source-notices.txt`, SHA-256 `6aa67d3ebf95a8b9f76dfbca01eae3712caa860c0554c8904dac2dd66a53d276`. | These exact attributions are included in recipient notices. They do not independently establish the legal entity's complete chain of title. |
| NOTICE inventory | The pinned 50-entry tree and current-main path inventory contain no separate NOTICE file. | Counsel should confirm that no other source form or distributed artifact carries an additional NOTICE or attribution requirement. |
| PaLI paper / WebLI datasheet | [PaLI HTML, arXiv 2209.06794v4](webli-review-sources/pali-webli-paper.html), SHA-256 `d598d2c29a234e63b89a430c25ccd3a12b2ea74ea0ea79846226c8b955fc635d`; the datasheet says the dataset is not distributed to third parties. | This is the earlier PaLI paper with WebLI dataset details/datasheet appendices, not the SigLIP 2 paper. Its CC BY label applies to the paper, not automatically to the dataset, images, or derivative weights. No WebLI dataset files are distributed by AssetVault. |
| SigLIP 2 paper | [SigLIP 2 HTML, arXiv 2502.14786v1](webli-review-sources/siglip2-paper.html), SHA-256 `59d3a85238e3a46dc4e65f7e5f8dfef68e1f4d31d1edb2fbdfb2b6a00cb7f737`; [abstract/version metadata](webli-review-sources/siglip2-abs.html), SHA-256 `2b41db74cdcff3b7d77bbcee01af128c16f500125d28181f28945fcf4e448df8`. | Section 2.1 describes WebLI as 10 billion images and 12 billion alt-texts across 109 languages, with a 90% English/10% non-English mixture and filtering. It does not pin a dataset snapshot, establish every input's rights, or license derivative weights. |
| Canonical export | Exact pins, conversion scripts, repeated Linux/Apple Silicon model comparisons, numerical validation, and Rust inference are retained in `export-manifest.json`, `validation*.json`, and `reproducibility.json`. | Reproducibility and numerical similarity establish engineering identity, not legal clearance or the absence of memorization. |

The canonical model card separately identifies SigLIP 2 paper
`2502.14786` and says SigLIP 2 is pretrained on WebLI. The older PaLI HTML is
useful WebLI dataset evidence, but must not be substituted for the SigLIP 2
paper or treated as proof of the exact WebLI release used for this checkpoint.
**The exact WebLI snapshot, filtering release, and applicable terms remain
unconfirmed and require maintainer review and any evidence the maintainer
chooses to obtain.**

### Filtering and datasheet facts requiring confirmation

- SigLIP 2 reference [2] is *CLIP the Bias: How Useful is Balancing Data in
  Multimodal Learning?* (arXiv `2403.04547v1`), including Multi-Modal Moment
  Matching (M4). Reference [49] is *No Filter* (arXiv `2405.13777v3`), which
  describes WebLI `globe`, `en`, and `globe-tl` subsets and quality filters.
  Both papers display arXiv's perpetual non-exclusive licence, not CC BY.
- The earlier PaLI datasheet records collection during **2021–2022**, **no
  ethical review process**, likely offensive/web-collected content, and a
  “stable version” that will be refreshed. Its distribution answer is **No**.
  These statements do not establish the snapshot or terms for the pinned 2025
  SigLIP 2 checkpoint.
- Normalized verbatim excerpts and locations are indexed in
  [`webli-evidence-extract.json`](webli-evidence-extract.json). The additional
  papers and abstract/version records are pinned in the source manifest.

## 3. Apache-2.0 review questions

### Section 2 — copyright grant

Apache-2.0 §2 describes a perpetual, worldwide, non-exclusive, no-charge,
royalty-free, irrevocable copyright licence to reproduce, prepare Derivative
Works, publicly display, publicly perform, sublicense, and distribute the Work
and Derivative Works in Source or Object form.

**Review question:** does the card and source evidence establish that the
contributor has authority to grant those rights in the exact model weights and
ONNX derivatives? The engineering evidence supports review but does not answer
that legal question or prove rights in every training image.

### Section 3 — patent grant

The patent grant is limited to claims licensable by a contributor that are
necessarily infringed by that contributor's contribution alone or in
combination with the Work. It is not a blanket patent clearance for codecs,
models, datasets, or other technology.

### Section 4 — redistribution notices

| Requirement | Evidence in the current package | Remaining review |
|---|---|---|
| §4(a), copy of the licence | `THIRD_PARTY_NOTICES.txt` contains the complete Apache-2.0 text. | Confirm the final native packages retain it. |
| §4(b), prominent modification notices | `tags/README.md` and `TAG_MODELS.txt` identify the modified vision and builder-only text files, conversion date, FP16/INT8 changes, unchanged tokenizer, and derived `labels.bin`. | Confirm the notices are prominent and accurate for every distributed derivative. |
| §4(c), source-form attribution | Exact `Copyright 2024 Big Vision Authors` and `Copyright 2022 Big Vision Authors` lines are included, with source files and hashes. | Confirm all relevant source-form notices are covered; do not replace them with only “Google.” |
| §4(d), NOTICE file | No separate NOTICE file was found in the pinned or current-main path inventories. | Counsel should confirm whether any other source form contains a NOTICE requiring reproduction. |
| Source access | `SOURCE-OFFER.md` names both platform archives and exact model evidence, including raw cards, manifests, validation reports, this packet, and its source manifest. | Test durable recipient access and inspect exact final native archives. |

Sections 5–9 also matter to the overall distribution review, including
trademark limits, warranty disclaimers, and liability terms. This packet does
not treat the Apache label as a waiver of those provisions or as legal
clearance.

## 4. Jurisdiction issue matrix

No target jurisdiction has been selected. Training location, export location,
distribution locations, recipient locations, and the places where rights are
asserted must be established before applying this matrix. The linked files are
evidence copies; their hashes are verified by `scripts/test-webli-review.py`.

| Jurisdiction | Primary source retained | Issues for maintainer review |
|---|---|---|
| United States | [17 U.S.C. §107, official GPO 2024 text](webli-review-sources/us-17-usc-107.html), SHA-256 `5e8ab99889bfbdbec8afc745765f401dd5cbaa5637d0119243c41a5d7a1fe3f3`; [U.S. Copyright Office Fair Use Index](webli-review-sources/us-copyright-office-fair-use.html), SHA-256 `98c5d79ac8b77b4b8c5daaf73be10608d860c4953d095fdec580a88c0a97c9f3`. | Apply all four factors: purpose/character including commercial versus transformative use, nature of the works, amount and substantiality, and market effect. Fair use is fact-specific; commercial status is not automatically disqualifying, and transformative use is not automatically sufficient. Assess training separately from commercial export/distribution and any substitution for image markets. |
| European Union | [Directive (EU) 2019/790 Article 3](webli-review-sources/eu-2019-790-article-3.html), SHA-256 `65f9de5d133b8a741aec69f163ad29f928a5c996b0f29cc7c0b1ec944e97fd4f`; [Article 4](webli-review-sources/eu-2019-790-article-4.html), SHA-256 `62cecd9370001fe8e6a2065a2adfb0b46a2f29af5a7926ea105fb9c4d6c438ba`. | Article 3 addresses reproductions/extractions by research organisations and cultural heritage institutions for scientific research with lawful access and secure retention. Article 4 provides a general TDM exception unless rightholders expressly reserve use appropriately, including machine-readable means online. Determine whether Google's activity qualifies, whether any reservation applies, and whether later commercial distribution is separately restricted. These are UK-hosted EU texts, not a claimed fresh EUR-Lex retrieval; counsel should obtain the applicable EU version and national implementation. |
| United Kingdom | [CDPA 1988 §29A, official legislation text](webli-review-sources/uk-cdpa-29a.html), SHA-256 `7ca26f9a6af2ee286d471193433c5b0c038cc49cf32bb092cc65e620c97ae79d`. | §29A requires lawful access, computational analysis for the sole purpose of non-commercial research, and sufficient acknowledgement. Transfer or other use can infringe unless authorised by the copyright owner; contract terms purporting to restrict the excepted copy are unenforceable. Do not assume this covers AssetVault's commercial distribution. |
| Japan | [Current e-Gov XML, Copyright Act Article 30-4](webli-review-sources/japan-copyright-act.xml), SHA-256 `175e7c3bda1de44a747713629b9ef613258ef2fca202438e70ad611b4a014169`; [earlier HTML ZIP](webli-review-sources/japan-copyright-act-html.zip), SHA-256 `83077ab2cd7ab51cd2d9c4f1d76bd8515c82d6d639dc6b1784cff640e311339c`; [inner HTML](webli-review-sources/japan-copyright-act.html), SHA-256 `67b129940c2477a794ff024ae8f8322ed8726798061c5964369c18fb2222293a`. | The official Japanese text permits certain uses without enjoying the work's expression, to the necessary extent, including information analysis and computer processing without human perception, unless the use would unreasonably prejudice the copyright owner's interests considering the work's type, purpose, and manner of use. The English gloss here is unofficial. Counsel must assess that caveat, current amendments, and training versus distribution separately. The earlier metadata response is retained separately and records an effective date/path; it is not a substitute for the statutory text. |

Other jurisdictions are not assessed. This matrix is not exhaustive and does
not choose a governing law.

## 5. Training versus distribution

A training exception does not automatically authorize every later commercial
export, bundle, or recipient use. The reviewer should separately analyze:

1. Google's collection and training activities and any applicable exception or
   licence.
2. AssetVault's format conversion and commercial distribution.
3. Recipients' installation and use.
4. Whether the weights are copies, derivative works, or non-infringing
   statistical artifacts under the applicable law, and whether any
   memorization or market-substitution evidence changes that analysis.
5. Whether rightsholder reservations, dataset terms, or technical protection
   measures apply.

No membership-inference, extraction, or memorization study has been performed.
Do not claim that the weights contain no training images or that they are
necessarily non-infringing. If counsel requires technical evidence, define and
review an appropriate study rather than inferring it from model hashes.

## 6. Questions for the maintainer's distribution review

1. Which jurisdictions govern training, conversion, distribution, and recipient
   use, and what facts establish those connections?
2. Does Google have authority to license the exact weights and ONNX
   derivatives, and does the card cover both Source and Object forms?
3. Are the current Apache notices, exact Big Vision Authors attributions,
   modification statements, and source offers sufficient for every package?
4. Do any training-data exceptions apply to Google, AssetVault, or recipients
   separately? What about rightsholder reservations and commercial use?
5. Does the WebLI datasheet's no-distribution answer or either paper's CC BY
   label change the analysis? (The engineering position is that neither is a
   derivative-model licence.) What evidence identifies the exact WebLI snapshot
   and filtering release used for the pinned SigLIP 2 checkpoint?
6. Is technical memorization or market-substitution evidence required?
7. Are earlier released artifacts covered, or do they need separate notices or
   restrictions?

The former external request is retained as an **unused historical draft** in
[`webli-external-review-request-2026-12-23.md`](webli-external-review-request-2026-12-23.md).
It is not an active gate for the maintainer review step: the maintainer has
determined that no external reviewer or written response **from the maintainer**
is required. Third-party evidence questions remain independent.

## 7. Review and approval record — maintainer-led / pending

| Reviewer / organisation | Jurisdiction(s) | Review date | Decision | Conditions / evidence reference |
|---|---|---|---|---|
| **Maintainer — sole developer/reviewer/contact** | **Not selected** | **Not recorded** | **HOLD / no release approval** | External correspondence not required; substantive gates remain |

- [ ] Governing jurisdictions and connecting facts established.
- [ ] Grantor authority and exact Source/Object scope accepted.
- [ ] Apache notice and source-form attribution requirements accepted.
- [ ] Training and distribution analyzed separately in each relevant
      jurisdiction.
- [ ] Any required Google/dataset confirmation obtained.
- [x] Maintainer confirmed no external reviewer or written response **from the maintainer** is required (process only, not legal clearance or a third-party waiver).
- [ ] Exact final native packages and durable source access accepted.
- [ ] Reviewer, jurisdiction, date, decision, and conditions recorded.

**Item 1 engineering packet is complete. Substantive distribution questions and
release remain open for maintainer review. No legal clearance or release
approval is granted.**
