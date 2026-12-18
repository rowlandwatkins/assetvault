# CI and releases

## Continuous integration — `.github/workflows/macos.yml`

Runs on GitHub Actions for `rowlandwatkins/assetvault` (branch `master`,
pull requests and `workflow_dispatch`) on the `macos-15` Apple silicon runner:

1. `cargo test`
2. `bash build-app.sh release`
3. `ditto -c -k --keepParent target/AssetVault.app AssetVault-macos-15.app.zip`
4. upload the zip as a workflow artifact (14-day retention)

`actions/checkout@v7` is required: AssetVault uses **SHA-256 Git object format**,
which `actions/checkout@v4` cannot fetch (it initialises a SHA-1 repository and
fails seeing a 64-character commit id). `actions/upload-artifact@v7` is used for
the same Node runtime generation. `macos-14` is no longer available; use
`macos-15` (or newer).

## Release — `.github/workflows/release.yml`

Pushing a `v*` tag builds and publishes a GitHub Release:

1. verify the tag (`vX.Y.Z`) matches `version` in `Cargo.toml`
2. `cargo test --locked`
3. `bash build-app.sh release` (version comes from `Cargo.toml`, no duplicate constant)
4. package `AssetVault-<version>-macOS-arm64.zip` and its SHA-256 checksum
5. create the GitHub Release (or update its assets on a re-run) with generated release notes

### Cutting a release

```shell
# 1. Bump the version in Cargo.toml and Cargo.lock (and update docs/TASKS).
#    build-app.sh reads the version from Cargo.toml automatically.
git add Cargo.toml Cargo.lock README.md TASKS.md docs/ci.md
git commit -m "Release vX.Y.Z"
git push origin master

# 2. Tag and push — this triggers the release workflow.
git tag -a vX.Y.Z -m "AssetVault vX.Y.Z"
git push origin vX.Y.Z
```

The workflow publishes `AssetVault-<version>-macOS-arm64.zip` and
`AssetVault-<version>-macOS-arm64.zip.sha256` on the GitHub Release.

### Signing and Gatekeeper

`build-app.sh` currently ad-hoc codesigns the app (`codesign --sign -`). It runs
on Apple silicon Macs, but other machines may show a Gatekeeper warning until
the user right-clicks → **Open** or clears the quarantine attribute:

```shell
xattr -dr com.apple.quarantine AssetVault.app
```

Proper distribution would need an Apple Developer ID Application certificate and
notarization (`xcrun notarytool`), stored as GitHub Actions secrets; the
release workflow can be extended for that later.
