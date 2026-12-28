# Mac App Store edition

**Status: build 0.8.0 (8000.1) is uploaded and passed a TestFlight check on 2026-12-28. It was submitted for review the same day.** The store text is in
[mac-app-store-listing.md](mac-app-store-listing.md).

The App Store needs its own build, unlike the Microsoft Store: Apple requires the
app sandbox, and the GPL video libraries cannot be included.

| | Download | Mac App Store |
| --- | --- | --- |
| Photos, People, tags, 3D, vaults | Yes | Yes |
| Model Library (records saved by the AI Browser) | Yes | No |
| AI Browser and its video player | Yes | No |
| Danbooru tags | Yes | No |
| MCP server | Yes | No: the sandbox refuses the folders a client names |
| Updates | In the app | Through the App Store |

## Build and test

```sh
scripts/build-app-store.sh debug   # target/app-store/PrismVault.app
scripts/test-app-store.py          # needs a logged-in Mac
```

`build-app-store.sh` builds a staged copy of the source with
`--no-default-features --features app-store`. In that copy only,
`patch-app-store-toolkit.py` replaces the window toolkit's private AppKit calls,
because App Review can reject them. The build stops if a call it does not expect
appears, if a private name is left in the app, if any library other than Apple's
is linked, or if another dependency changes.

Without the private calls, diagonal resize pointers use the public macOS 15
version, **Fill** in the title bar settings zooms the window instead, a title bar
click may wait briefly for a double click, and a window may reopen on the current
Space.

## File access

`packaging/macos-app-store.entitlements` allows the Pictures folder, and files and
folders the user picks. There is no network access.

macOS forgets a picked file when the app quits, so `src/vault_access.rs` saves a
security-scoped bookmark for each listed vault in `vault-access.json`, beside
`vaults.json`. It holds no password. If a vault is moved or its bookmark is lost,
it has to be opened from the file picker again.

## Before a submission

1. Create **Apple Distribution** and **Mac Installer Distribution** certificates,
   a Mac App Store provisioning profile for `me.rowlandwatkins.prismvault`, and the
   App Store Connect record.
2. Build with `ASSETVAULT_STORE_IDENTITY`, `ASSETVAULT_STORE_INSTALLER` and
   `ASSETVAULT_STORE_PROFILE` set. This also makes `PrismVault.pkg`.
   Apple never accepts a build number twice, so to upload the same version again
   also set `ASSETVAULT_BUILD_REVISION=1` (8000 becomes 8000.1), then 2, and so on.
3. Encryption: vaults use XChaCha20-Poly1305 and Argon2id, declared on 2026-12-28 as
   standard algorithms that are not Apple's, with the app not available in France.
   App Store Connect asked for no documents, so the build sets
   `ITSAppUsesNonExemptEncryption` to false. Apple defines that as exempt from its
   documentation requirements, not as having no encryption. Adding France needs a
   French encryption declaration, and then this setting must be reviewed.
4. Try it through TestFlight, including the file picker and dropping files.
