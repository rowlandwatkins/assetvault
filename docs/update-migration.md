# Migrating from the v0.5.x updater

**One manual full installation in a separate location is required for v0.5.0–v0.5.2.** No in-app bridge, even if playback packaging stays unchanged. **v0.5.3 is published with v2-only routes, and v0.5.4 is the current release candidate with the same v2-only routes.** The historical “do not tag” hold applied before the v0.5.3 release; native released-binary and live upgrade verification remain follow-up checks, not a reason to describe v0.5.3 as unpublished.

**SigLIP model-pin transition:** v0.5.4 replaces the vision model with a reproducible canonical export. Its SHA-256 changes from `fe9ad8020a6d3d98d394c9be8f07064066135fc2f87ec11692de0b677c0ac4db` to `bab6ac4d32c1da472082108f60ff75300286d29b881b3d881293da69bfdbaca3`. Because core selection requires an exact installed-model hash match, **v0.5.3 and earlier installations also need one full archive once** before later core updates. The WD model pin is unchanged. Historical release fixtures and signatures are not modified.

## Why the first hop matters

The running application supplies the installer. The new application's validation, rollback and recovery receipts cannot protect the installation that brings it onto disk. A bridge with fewer DLLs still uses the old helper. A user who skips the bridge also goes directly to GitHub's latest release.

Reviewed `src/update.rs` at [v0.5.0](https://github.com/rowlandwatkins/assetvault/blob/v0.5.0/src/update.rs), [v0.5.1](https://github.com/rowlandwatkins/assetvault/blob/v0.5.1/src/update.rs) and [v0.5.2](https://github.com/rowlandwatkins/assetvault/blob/v0.5.2/src/update.rs). The latter two updater files are byte-identical. v0.5.0 introduced the updater. See `start_update_download`, `stage_download`, `copy_existing_tag_models` and `spawn_install_helper`.

| Installed client | What happens after staging | Why a bridge is insufficient |
| --- | --- | --- |
| Windows | Waits, then recursively copies into the executable's directory with `-Force` and requests launch. | No inventory gate or backup. Unrelated names survive, colliding names can be overwritten and a non-terminating copy error need not stop launch. |
| Linux | Copies the tree over the executable's directory before setting execute permission and starting the replacement. | Merges with existing contents; a failed copy can leave a partial install. |
| macOS | Verifies the staged bundle, removes the original, then copies and opens the replacement. | A failed copy after removal leaves no automatic fallback. |

The released clients verify the signed manifest and archive digest. Those checks do not validate the destination or make a filesystem operation atomic. Both full and core downloads reach the same helper. Core additionally ignores model copy errors in these versions. Do not treat a relaunch notification as proof of success.

## Routing boundary — implemented in the working tree

The trusted public key, signature over the exact `latest.json` bytes, JSON structure, archive names and download URLs are unchanged. Only the **map keys** identify installer compatibility, not which multimedia runtime is bundled:

| Never populate for a new release | Required replacement |
| --- | --- |
| `macos-arm64` | `macos-arm64-v2` |
| `windows-x86_64` | `windows-x86_64-v2` |
| `linux-x86_64` | `linux-x86_64-v2` |

1. Old clients detect a newer version first. They may show **Download update**. On click, a missing exact key yields **No update archive is published for this platform (…)** before target selection, download or installation. These clients cannot display new migration instructions; put them prominently in release notes, README and support material. Do not describe this as suppressing the update notification.
2. `src/update/routing.rs` requires exactly the three v2 routes and a supported OS/architecture. Both update availability and download use this selector. The old signed manifest remains a verifier fixture, not an installable new-format update. A `minimum_updater` field alone is ignored. Publishing both keys reopens the unsafe route.
3. Before signing, `scripts/update-manifest.py --verify` requires exactly the approved keys and compares the unsigned bytes with a fresh reconstruction from all six files and the model pins. Generation requires a numeric release newer than 0.5.2 and refuses to overwrite `latest.json`. Apply this gate to every future latest release, including reuploads. An older workflow or release promoted to latest can re-expose old routes. No manifest change can recall a previously staged update.
4. For future releases, test disposable copies of each **released binary** for refusal before transfer, including a skipped release. Then test the manually installed new client against the next signed full and core updates on each native OS. Confirm receipt, restoration and recovery. Native released-binary verification and the distribution review remain open follow-ups; do not treat the synthetic checks below as substitutes for them.

## Migration instructions

New GitHub releases prepend [these user instructions](update-release-note.md) to generated notes. The reupload branch preserves existing notes; check them manually.

- Do not use **Restart & Install** in the old client. Quit all instances and let any running helper finish. Back up your vaults and personal files separately before migration.
- Download the official **full** package for your platform, not `core`. Check the release checksum. On Windows or portable Linux, extract to a new empty, dedicated folder; do not merge files or copy old DLLs. For a distribution-managed Linux install use its package manager instead. On macOS put the new app in a separate folder without replacing the old bundle.
- Launch the new copy explicitly and confirm its version and location. Keep the old installation untouched until satisfied. Update launchers to the new location. This manual step does not create an updater backup or isolate shared user settings. Do not run both versions against the same vault.

## Rehearsal evidence and limits

- `python3 scripts/test-update-manifest.py` (Python 3.11+) runs five offline producer checks, including exact full/core archive names, digests, sizes, current model pins and preservation of the historical fixture, legacy/mixed/missing routes, duplicate fields and modified or missing files. The intentional vision-pin transition is covered by the full-migration requirement above. The release job runs this suite before signing. Six disposable archives with real notices also passed local generation and `--verify`; a repeated generation refused to overwrite the file.
- `python3 scripts/test-update-migration.py` additionally needs a Git checkout with all three tags, Rust and cached Serde dependencies. It checks tagged source hashes, compiles the historical manifest types, version comparison and lookup with simulated target choices and UI reporting stubbed, and imports the production Rust selector. Four tests passed. Each historical client refused the generated bytes on all three simulated platforms; restoring the old key allowed selection even with a minimum-version field. The new selector chose the correct archives. These synthetic manifests are **not signed** or installed. This does not exercise released binaries or live GitHub Actions.

In a separate disposable PowerShell 7 rehearsal on Linux, the unmodified v0.5.2 Windows helper ran with process launch stubbed and synthetic old installations. The actual [candidate](candidate-packaging.md) full and restored-core trees each matched all 34 expected hashes after copying. In **both** cases an unrelated file remained and a pre-existing non-package `avcodec-63.dll` was overwritten. A successful package hash comparison alone therefore misses damage to the old folder. A separate synthetic unreadable model caused a copy error; the executable was replaced and launch still requested despite the incomplete tree. This was not native Windows, a live installation, a signed upgrade or a test of the old ZIP extractor.
