# AssetVault licensing

## Project code

New AssetVault releases are licensed under **GNU General Public License
version 3 or (at your option) any later version** (`GPL-3.0-or-later`).
AssetVault's original code is copyright © 2026 Rowland Watkins. This does not
assert ownership of third-party or ported material. In particular, the semantic
tag port has unresolved AssetVault provenance: `src/tags/mod.rs` and
`src/tags/labels.rs` closely mirror `AssetVault` at
`ef79030b63b68d31ec58a4983e9d33ba940bd715`, and no explicit original-code licence
was found. Obtain permission or complete a clean-room replacement before
distributing that port under the new project licence. Replacing the copied
vocabulary with an original 140-label list does not clear the source code.

Releases through **v0.5.3** remain available under their original MIT licence.
The GPL migration is not retroactive and does not revoke any rights already
granted under MIT.

The project history shows Rowland Watkins as the contributor to AssetVault and
to the integrated `src/civitai_download/` code. The separate
`civitaidownloader` origin is also Rowland's MIT-licensed work. Those original
repositories and releases retain their existing licences.

## Third-party components

GPL-3.0-or-later applies to AssetVault's own code and the combined works we
choose to distribute under those terms. It does **not** relicense gpui-kit,
Rust crates, libmpv, FFmpeg, ONNX Runtime, models, icons, fonts, images, or
other third-party material. Their copyright and licence notices remain in
force, including Apache-2.0, MIT, BSD, ISC, LGPL, MPL, CDLA and model/asset
terms. See `THIRD_PARTY_NOTICES.txt` and the platform source archives.

No licence granted by AssetVault is a patent licence for H.264, H.265, MP3,
AAC, other codecs, model datasets, or third-party images.

## Corresponding source and release status

A GPL licence label alone is not a complete distribution process. Before a new
binary release is tagged, the release must include or provide equivalent
access to:

- the exact AssetVault source commit and Rust dependency sources;
- exact native playback sources, patches, recipes, generated inputs and build
  options;
- packaging modifications and recipient build/relink instructions where
  applicable;
- complete copyright and third-party notices; and
- a tested, recipient-accessible source-delivery method.

The Windows playback build now has a reproducible pinned-source recipe and a
deterministic source-candidate archive. The macOS playback inventory is locked
to exact Homebrew Cellar UUIDs, SBOM source hashes and bottle digests. Rust and
native playback notice inventories are included with exact evidence origins.
These are engineering inputs, **not legal clearance**. Guide captures now use
original synthetic/programmatic media and fictional metadata, with generators,
hashes and licence evidence in `assets/guide/provenance/`; the copied AssetVault
vocabulary was replaced with an original AssetVault list. Natural Earth input
is pinned and regenerates `src/media/land.txt` byte-for-byte. SigLIP ONNX files
are now exported directly from Google's canonical checkpoint with repeated
cross-platform hash matches; the onnx-community converter is no longer used.
WebLI and Danbooru source terms and their limitations are packaged in
`docs/siglip-onnx/`. Qualified dataset/derived-model review, the ported AssetVault
source code, remaining generated inputs and qualified distribution review
remain open.

**Do not tag or publish a GPL binary release until those gates are complete.**
AppImage remains discontinued.

Project source: <https://github.com/rowlandwatkins/assetvault>
