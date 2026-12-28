# PrismVault licensing

## Project code

PrismVault's own code is released under the **MIT licence**. Copyright © 2026
Rowland Watkins. See `LICENSE` for the complete permission and warranty terms.


## Third-party components

MIT does not relicense gpui-kit, Rust crates, libmpv, FFmpeg, ONNX Runtime,
models, icons, fonts, images, or other third-party material. Their copyright
and licence notices remain in force, including Apache-2.0, MIT, BSD, ISC,
LGPL, GPL, MPL, CDLA and model/asset terms. Some bundled playback libraries
are GPL-licensed independently of PrismVault's MIT licence. See
`THIRD_PARTY_NOTICES.txt` and the platform source archives.

No licence granted by PrismVault is a patent licence for H.264, H.265, MP3,
AAC, other codecs, model datasets, or third-party images.

## Windows binary and installer

Recommended description: **PrismVault is MIT-licensed. This distribution
contains third-party components licensed under separate terms.** There is no
single licence for the entire Setup.exe payload. Keep PrismVault's MIT notice
and the third-party licence texts with both installer and portable distributions.

- Windows uses the pinned [playback build](playback-windows.md) with GPL
  options disabled. Review LGPL obligations against the exact linked and
  shipped files, including the `libmpv-sys` Rust bindings as well as the DLLs.
  Check corresponding library source, notices, and how recipients can replace
  or relink the covered components. This configuration is not evidence about
  the licences of playback binaries for other platforms.
- The Windows Rust dependency graph includes MPL-2.0 `option-ext`; provide
  the source of covered files (and modifications, if any) and tell recipients
  where to obtain it. Keep permissive dependency notices too. Use the
  [notice inventory](rust-notice-inventory.json) and exact final binary build,
  not package-level counts alone, to review what is distributed.
- `Setup.exe` embeds the WiX Burn engine and standard bootstrapper, so WiX
  is not merely a build tool for that executable. Review the exact
  [WiX 5.0.2 MS-RL terms](https://github.com/wixtoolset/wix/blob/v5.0.2/LICENSE.TXT)
  and meet the corresponding source and notice obligations for the included
  WiX code. Those obligations do not make PrismVault's separate payload files
  MS-RL.
- Setup's acceptance checkbox is for the Microsoft Visual C++ runtime, not
  a PrismVault EULA. Microsoft [limits redistribution to licensed Visual
  Studio users](https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist),
  and the [runtime's own terms](https://aka.ms/VCRedistLicense) do not allow
  distributing it. PrismVault is not built with Visual Studio, so Setup does not
  include the redistributable: it downloads the pinned file from Microsoft and
  checks its hash. Do not publish that file or a `/layout` folder containing it.

Model-weight and dataset distribution rights are separate from the licence of
the executable and remain open questions.

## Source and release status

Project source: <https://github.com/rowlandwatkins/prismvault>

`SOURCE-OFFER.md` and the platform source archives are optional convenience
and reproducibility materials, not a GPL corresponding-source offer. They
include exact source pins, build instructions, model evidence and notices where
available. Third-party source and notice obligations remain separate.

Engineering evidence is not legal clearance. Maintainer WebLI/Danbooru
model/dataset review and maintainer distribution review remain open. The
maintainer is the sole reviewer/contact; no external reviewer or written
response **from the maintainer** is required. Third-party rights and evidence
questions remain independent. See the [current distribution review](distribution-review-2026-12-23.md),
[model evidence review](siglip-onnx/review-2026-12-23.md), and
[Google/WebLI maintainer review packet](siglip-onnx/webli-qualified-review-packet-2026-12-23.md).
The maintainer has chosen to publish with these questions open. The dated reviews
keep their original HOLD wording as a record; it does not block releases.
AppImage remains discontinued.
