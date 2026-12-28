# Microsoft Store package (MSIX)

PrismVault has been in the [Microsoft Store](https://apps.microsoft.com/detail/9NHZ8XMTLWTT) since 2026-12-28, starting with 0.7.0. Its Store ID is `9NHZ8XMTLWTT`.

Every Windows download contains the same `assetvault.exe`. When the app finds it is running from its own MSIX package it becomes the **Store edition**. The ZIP, MSI and `Setup.exe` copies are unaffected.

| | ZIP, MSI, Setup.exe | Store edition |
| --- | --- | --- |
| Photos, vaults, People, SigLIP 2 tags, MCP | Yes | Yes |
| Civitai browsing and downloads | Yes | No |
| Danbooru tags (WD ViT Tagger v3) | Yes | No |
| Saved model records (Model Library) | Yes | No |
| Updates | In-app updater, or a newer installer | Microsoft Store |
| Command for MCP | `assetvault.exe mcp-stdio` | `prismvault mcp-stdio` |

[Store policy 11.7](https://learn.microsoft.com/en-us/windows/apps/publish/store-policies) bans apps that contain or display sexually explicit content, and the AI Browser can show adult ratings. The Store edition hides it. The catalogue client, model downloads, media downloader and Civitai video player also refuse to run, so a missed button cannot reach Civitai.

The Store edition also leaves out WD ViT Tagger v3 and its tag list. They can label photos with adult terms, and the [model review](siglip-onnx/review-2026-12-23.md) could not trace the rights to the Danbooru training images. The files are not in the package, and the app never loads them there.

`src/edition.rs` makes the decision. To preview the Store edition from any build, set `ASSETVAULT_EDITION=store`; nothing turns it off in a packaged copy. `assetvault --edition` prints `store` or `standard`. A test fails if a new HTTP client is added without being reviewed for the Store edition.

## Build and test

The `msix` job in the [Windows workflow](ci.md) packages the checksum-verified CI ZIP. [`scripts/test-windows-msix.ps1`](../scripts/test-windows-msix.ps1) then signs a copy with a throwaway certificate, installs it, compares every file with the ZIP, checks that the Danbooru files are missing, confirms which edition the packaged and portable copies report, waits for a window, and uninstalls it.

The `packaging/msix/taskbar` images keep Windows from putting the taskbar icon on a square of the user's accent colour. They are cropped from `resources/AppIcon.icns`, one per pixel size. Windows finds them through `resources.pri`, which the same job builds with MakePri.

To repeat it on a clean, disposable Windows x64 VM with Python 3.13 and the Windows SDK, as an administrator:

```powershell
python scripts/package-windows-msix.py payload msix-build
makeappx pack /o /f msix-build/mapping.txt /p AssetVault-windows-x86_64.msix
./scripts/test-windows-msix.ps1 -Msix AssetVault-windows-x86_64.msix -Payload payload -SignTool <path to signtool.exe>
```

## Behaviour to know about

- **Settings:** if `%APPDATA%\assetvault` or `%LOCALAPPDATA%\assetvault` already exists, the Store edition shares it with the ZIP version. Otherwise Windows keeps settings, favourites and the face index inside the package, and uninstalling deletes them. Photos and vault files in ordinary folders stay.
- **Visual C++ runtime:** the package requires Microsoft's `VCLibs.140.00.UWPDesktop` 14.0.33728 or later. The bundled ONNX Runtime was built with toolset 14.44, and runtimes before 14.40 are known to break such code. Tagging and face-scan start-up worked with 14.0.33728. Microsoft's direct download is still 14.0.33321, so sideloading on a PC without the newer runtime fails.
- **Guide pictures** inside the app show the AI Browser button, which the Store edition does not have.

## Before submitting an update

Partner Center refuses a second package with a version it has ever received, even one that was
never published. After changing an uploaded package, raise the version in `Cargo.toml`. This is
why the Store has 0.8.1: its only difference from the uploaded 0.8.0 is that Model Library is gone.

Version 0.7.0 was submitted without the certification kit run in step 2 being recorded here.

1. Done: **PrismVault** is reserved in Partner Center. If the identity ever changes, set the repository variables `MSIX_IDENTITY_NAME`, `MSIX_PUBLISHER` and `MSIX_PUBLISHER_NAME` to the exact values it assigns. CI then uploads the unsigned package as `AssetVault-windows-x86_64-msix-store-upload`; the Store signs it.
2. Run the Windows App Certification Kit on that package. 0.8.0 passed on 2026-12-28 (kit 10.0.26100.9457, Windows 11), and 0.8.1 and 0.8.2 passed the same day. Its optional "Blocked executables" check fails because the app can start other programs; that matters only for Windows in S mode.
3. Complete the [listing draft](microsoft-store-listing.md), which includes the `runFullTrust` reason and the [privacy policy](../PRIVACY.md) link. Add the age rating and screenshots without the AI Browser.
4. Models: the Store edition leaves the Danbooru model out. **SigLIP 2, decided 2026-12-27:** the maintainer accepts including it in the Store edition under Google's Apache-2.0 release, knowing that its WebLI training data is not fully documented. This is a maintainer decision, not legal clearance, and does not cover other downloads.
5. Test video playback, a real vault, a face scan on real photos, and an update delivered by the Store.
