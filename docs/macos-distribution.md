# Mac distribution

Releases are signed with a **Developer ID Application** certificate, notarized by
Apple and published as a disk image, so a downloaded copy opens normally. A
separate [Mac App Store edition](mac-app-store.md) is being prepared; it has not
been submitted.

| File | For |
| --- | --- |
| `AssetVault-<version>-macOS-arm64.dmg` | People installing PrismVault. Holds `PrismVault.app` and an Applications shortcut. |
| `AssetVault-<version>-macOS-arm64.zip` and `-core-` | The in-app updater. Holds the same signed app as `AssetVault.app`. |

The app needs an Apple silicon Mac with macOS 15 or later, because the video
libraries are built for macOS 15. `build-app.sh` reads this from the libraries
and writes it to `Info.plist`.

## One-time setup

1. **Certificate.** In Xcode, open **Settings → Accounts**, add your Apple ID and
   choose **Manage Certificates… → + → Developer ID Application**. Only the
   account holder can create one.
2. **Export it.** In Keychain Access, under **My Certificates**, right-click
   **Developer ID Application: …**, choose **Export**, save a `.p12` file and give
   it a password. Keep a safe backup: Apple limits how many you can create.
3. **Notarization key.** In [App Store Connect](https://appstoreconnect.apple.com/access/integrations/api),
   under **Users and Access → Integrations → Team Keys**, create a key with the
   **Developer** role. Download the `.p8` file, which is offered only once, and
   note the **Key ID** and **Issuer ID**.
4. **GitHub secrets.** In the repository's **Settings → Secrets and variables →
   Actions**, add:

| Secret | Value |
| --- | --- |
| `MACOS_CERTIFICATE_P12` | Output of `base64 -i certificate.p12` |
| `MACOS_CERTIFICATE_PASSWORD` | The `.p12` password |
| `APPLE_API_KEY_P8` | The whole text of the `.p8` file |
| `APPLE_API_KEY_ID` | Key ID |
| `APPLE_API_ISSUER_ID` | Issuer ID |

Never commit the `.p12` or `.p8` file.

## Rehearse and release

Run **AssetVault macOS** from the Actions tab with **Sign with Developer ID and
notarize** ticked. It does everything a release does except publish, and leaves
the disk image as an artifact. Ordinary builds stay ad-hoc signed.

A `v*` tag then signs, notarizes and publishes. The Mac job stops if a secret is
missing, so an unsigned Mac app is never released.

To do the same on a Mac that has the certificate, store the key once with
`xcrun notarytool store-credentials prismvault`, then:

```sh
export ASSETVAULT_SIGN_IDENTITY="Developer ID Application: NAME (TEAMID)"
export NOTARY_PROFILE=prismvault
bash build-app.sh release
bash scripts/notarize-macos.sh target/AssetVault.app
bash scripts/package-macos-dmg.sh target/AssetVault.app AssetVault.dmg
bash scripts/notarize-macos.sh AssetVault.dmg
bash scripts/test-package-macos-dmg.sh target/AssetVault.app AssetVault.dmg --launch
```

An app built this way uses that Mac's own Homebrew libraries, so it may need a
newer macOS than the release does. Publish the GitHub build.

## Before publishing

Download the disk image in a browser on a Mac with Gatekeeper on (`spctl
--status` says `assessments enabled`). Drag the app to Applications and open it.
macOS should ask once whether to open an app from the internet, and name no
problem. Then try an in-app update from the previous version.

## Notes

- The hardened runtime needs no entitlements. Face scans, vaults and H.264 and
  VP9 playback were tried under it on macOS 27 on 2026-12-28.
- The bundle ID is `me.rowlandwatkins.prismvault.direct`; the App Store edition's is
  `me.rowlandwatkins.prismvault`. Up to 0.8.0 the download used an older ID, so
  the first later version may ask again for access to folders. Settings, vaults
  and updates do not depend on the ID.
- After moving from an ad-hoc version, macOS may ask again for access to folders.
