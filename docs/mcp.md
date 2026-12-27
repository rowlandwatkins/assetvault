# PrismVault MCP (0.6.0)

PrismVault 0.6.0 includes a **headless, local Model Context Protocol server** for scripted access to explicitly allowlisted folders and encrypted vaults. It uses `rust-mcp-sdk` **1.1.1 LTS**, MCP **2025-11-25**, and newline-delimited JSON-RPC over **stdio**. It does not open a window, start an HTTP listener, or contact a remote service.

**Development-status note:** the published 0.6.0 `list_sources` response also contains an absolute `root` field. The current development build removes that field to enforce the opaque-source boundary below; no newer tag or release has been created.

**Non-UTF-8 safety and full raw-path fix:** published 0.6.0 could collapse distinct invalid-byte filenames into one lossy opaque asset ID, making search, metadata, and mutations ambiguous. **Do not use published 0.6.0 MCP with folders containing non-UTF-8 names.** Current development now uses raw Unix bytes or Windows UTF-16 units for source, asset, preference, and face-index identity; ordinary valid UTF-8 keys remain compatible.

Display and search use a reversible encoding rather than Unicode replacement: a literal `§` becomes `§_`, each invalid Unix byte becomes `§xNN;`, and each unpaired Windows UTF-16 unit becomes `§uNNNN;`. Thus raw `0xFF` and `0xFE` display as `§xFF;` and `§xFE;`, while a valid filename literally containing `§xFF;` displays as `§_xFF;`. Search is case-insensitive over this displayed text, so `§xFF;` selects the raw-byte file without also selecting the literal-escape file. Metadata, keyword sidecars, favorites, hidden paths, and People lookups use the same raw identity. Unambiguous legacy keys are resolved in memory without read-only writes; ambiguous or conflicting legacy state fails closed. No published release contains this fix.

For a task-oriented answer to what automation can and cannot do, see **[MCP capabilities and limits](mcp-capabilities.md)**.

## Start a server

```sh
# Read-only access to one folder
assetvault mcp-stdio --root /path/to/Photos

# Folder and vault access, with explicitly enabled mutations
assetvault mcp-stdio \
  --root /path/to/Photos \
  --root /path/to/demo.pvlib \
  --allow-mutations
```

On macOS, replace `assetvault` with the bundle executable path:

```sh
/path/to/AssetVault.app/Contents/MacOS/assetvault mcp-stdio --root /path/to/Photos
```

On Windows, the same `assetvault.exe` serves MCP over redirected stdio without
opening a console. Point your MCP client directly at the executable. To see
help in PowerShell and wait for output, use:

```powershell
& 'C:\Program Files\PrismVault\assetvault.exe' mcp-stdio --help | Out-Host
```

`--root` may be repeated. A root must be a directory or a `.pvlib` file (the extension is case-insensitive). Roots are canonicalized and deduplicated. Starting with no roots is valid and returns an empty source list. `--help` prints command help without starting the protocol.

A generic MCP client configuration looks like:

```json
{
  "mcpServers": {
    "assetvault": {
      "command": "/path/to/assetvault",
      "args": [
        "mcp-stdio",
        "--root", "/path/to/Photos",
        "--root", "/path/to/demo.pvlib",
        "--allow-mutations"
      ]
    }
  }
}
```

Omit `--allow-mutations` for a read-only configuration. The client launches a **new headless process**; this is not a connection to an already-running PrismVault GUI.

## Tools

| Tool | Access | Typical operation |
|---|---|---|
| `list_sources` | Read-only | List allowlisted source names, opaque IDs, and folder/vault status without returning filesystem root paths. |
| `search_assets` | Read-only | Search names, relative paths, captions, and keywords; optionally restrict to favorites. `limit` is 1–100 and defaults to 50. |
| `get_asset_metadata` | Read-only | Return basic fields, caption/keywords, favorite state, and available EXIF capture/camera/aperture/ISO/focal-length data. |
| `list_people` | Read-only | List people and face/photo counts in visible items. |
| `set_favorite` | Mutation | Set or clear one visible asset's favorite state. |
| `set_keywords` | Mutation | Replace user keywords while preserving captions and internal vault concepts. |
| `unlock_vault` | Mutation + elicitation | Unlock a vault in this MCP process after the client supplies its password through MCP elicitation. |
| `lock_vault` | Session operation | Clear the vault session and release its writer lease. This is always allowed, including in a read-only configuration. |

Folder scanning is **non-recursive**, matching the Image Browser's current-folder model. Folder results contain supported images and 3D assets. Vault results can also contain other file types. Metadata decoding is limited to 64 MiB per item; larger items return `too_large` rather than being loaded. Missing EXIF is reported as `missing`, unreadable metadata as `unreadable`, and unsupported types as `unsupported`.

`list_people` reads the existing folder index or decrypts current vault face bundles on demand; large vaults can therefore make this call expensive. No tool starts a face scan, import, or other background job implicitly.

All successful tools return both text JSON and `structuredContent`. Expected failures, such as a locked vault or an unknown ID, return `isError: true` with a readable error. Unknown tool names also produce a visible tool error.

## Vault passwords and writer leases

`unlock_vault` accepts **no password argument**. The server sends an `elicitation/create` form request with one required string field named `password`.

Clients **must mask this input and must not log it**. The 2025-11-25 schema has no password-specific format, so the request also describes the field as sensitive. PrismVault does not log tool arguments or elicitation responses and configures no message observer. Passwords are zeroized after the unlock attempt and are never written to preferences, the vault list, or tool results.

Unlocking holds the vault's normal **writer lease** until `lock_vault` or process exit. Do not open that vault in the GUI or another writer while the MCP session is unlocked. `lock_vault` is idempotent and releases the lease. Vault favorites, keywords, captions, and face indexes persist through the existing encrypted storage format; locking and unlocking again reads the saved state back from disk.

The MCP vault session is independent of the GUI. It does not share unlocked GUI sessions, selection, filters, or UI state.

## Privacy and mutation boundaries

- Clients receive and supply **opaque source and asset IDs, never absolute filesystem paths**. Every lookup is resolved inside an allowlisted root. Source listings omit root paths; asset paths are relative to their source.
- Dotfiles, symlinks, and assets marked hidden in folder preferences or with the encrypted `assetvault:hidden` concept are **always excluded in 0.6.0**. There is no `include_hidden` option in this release.
- Malformed or unreadable inspector preferences **fail closed** rather than risking disclosure of hidden paths.
- Mutations and vault unlocking require the explicit `--allow-mutations` process flag. Read-only configurations reject them without requesting a password.
- Keywords are limited to 32 unique values and 64 UTF-8 bytes each. Reserved `caption:` and `assetvault:` prefixes are rejected so automation cannot forge captions or hidden/internal markers.
- Folder favorites use the existing `inspector.json`; folder keywords use atomic `*.assetvault-meta.json` sidecars. Vault favorites and keywords use encrypted star/concept records. Original photo bytes are not rewritten.
- External edits are not pushed into a running GUI. Close the GUI before mutating the same preferences or roots to avoid lost updates and stale views. The vault writer lease independently prevents concurrent GUI/MCP writers.

### Not included in 0.6.0

This release does **not** provide live-GUI control, arbitrary filesystem access, hidden-item access, full-image/preview resources, imports, face scans, person renaming/merging, face or asset deletion, vault compaction, password changes, or other destructive operations. Person renaming is intentionally excluded because existing cluster semantics can cross root or hidden-item boundaries. MCP 2026-07-28/stateless 2.x protocol support is also not included; 0.6.0 targets the 1.x LTS protocol line.

## Tests and synthetic evidence

```sh
cargo test mcp::
python3 scripts/test-mcp-client.py
python3 scripts/test-mcp-pi-client.py  # requires Pi 1.11+ and Node 22+
python3 -m venv /tmp/assetvault-mcp-sdk-venv
/tmp/assetvault-mcp-sdk-venv/bin/pip install mcp==1.30.0
/tmp/assetvault-mcp-sdk-venv/bin/python scripts/test-mcp-official-client.py
/tmp/assetvault-mcp-sdk-venv/bin/python scripts/test-mcp-nonutf8.py
/tmp/assetvault-mcp-sdk-venv/bin/python scripts/test-mcp-large-library.py
# When testing a published 0.6.0 binary, also pass --published-0_6-root.
# On a host that rejects invalid-byte names, request explicit skip evidence with
# --allow-filesystem-skip; never treat that skip as application validation.
```

The service tests use temporary folders, SQLite indexes, sidecars, and encrypted vaults. They cover search limits, real EXIF, hidden-file and symlink exclusion, malformed-preference fail-closed behavior, favorite/keyword persistence, People filtering, wrong passwords, lock/reopen behavior, and byte-identical original photos.

`scripts/test-mcp-client.py` is an **independent Python JSON-RPC client** and does not import `rust-mcp-sdk`. It launches the real binary in read-only and mutation-enabled modes and checks initialization, tool schemas/annotations, typical operations, ping, concurrent requests, elicitation, cancellation, wrong passwords, lock/reunlock persistence, clean EOF, and password redaction. Its evidence is written to `/tmp/assetvault-mcp-client-evidence.json` by default.

`scripts/test-mcp-pi-client.py` uses the **real Pi CLI, Pi SDK extension, and `@earendil-works/pi-mcp` low-level client**, not PrismVault's Rust SDK and not a model prompt. It checks CLI discovery, annotations, text/structured-result preservation, folder mutations, read-only enforcement, concurrent calls, vault elicitation, cancellation, wrong passwords, lock/reopen persistence, process-exit writer-lease release, and disconnect during elicitation. Evidence is written to `/tmp/assetvault-pi-mcp-client-evidence.json` by default. Pi **1.11.0's built-in extension does not register an elicitation handler**, so its `unlock_vault` call fails cleanly and leaves the vault locked. The low-level Pi client passes when the test supplies an explicit masked elicitation handler. This is a client-capability limitation; PrismVault deliberately does not add a password tool argument as a fallback. Final local runs passed **637 Pi assertions on Linux and 637 on macOS**, with zero unexpected client errors. Acceptance with other third-party clients remains separate.

`scripts/test-mcp-official-client.py` uses the **official Python MCP SDK 1.30.0**, not PrismVault's Rust SDK. Its default mode asserts the current-development omission of absolute `list_sources.root` fields; `--published-0_6-root` separately requires and checks the absolute root field returned by published 0.6.0. This keeps the released/current-development discrepancy explicit rather than weakening either expectation. Root checks compare canonical paths on both sides and check both raw and resolved spellings for leaks, covering macOS `/var` versus `/private/var` without substring false positives.

Against the **published v0.6.0 release 497301849**, the official client passed **283 assertions on Linux and 283 on macOS**. Both core archives matched their GitHub API digest, SHA-256 sidecar, signed `latest.json` route, size, and archive hash; the manifest Ed25519 signature and expected manifest SHA-256 `1765403bb4e89920c127232a24f5b8dfb34eabb03e820dee3295396c7eaa866f` were verified before extraction.

| Published core artifact | Archive SHA-256 | Extracted executable SHA-256 | Client evidence |
|---|---|---|---|
| Linux x86-64 | `407c2ba009379eadcee309a34a91dd90c3a8e52c6fd86d8b8d770508e9ebb4a5` | `976ccf83ea43e7120dc068235b6cb050232e16d7393c317e1554f1d288db4a17` | `/tmp/assetvault-official-mcp-linux-release.json` |
| macOS arm64 | `d391e877612a59e810aed73ffceacb57285b67025f2c3de0dd7c87492e03c9f9` | `aab215b6398acd4ad8fcb4c2727297d188ec3c708296eddf45d4597cd98f364e` | `/tmp/assetvault-official-mcp-macos-release.json` |

The runs cover protocol negotiation, exact tool discovery and annotations, structured results/errors, read-only enforcement, hidden-item exclusion, EXIF/People reads, folder and encrypted-vault mutations, wrong-password/cancel/decline/accept elicitation, concurrent calls, lock/reopen persistence, and a fresh reconnect proving writer-lease release. They also verify unchanged original bytes and checked-in fixture hash, no passwords in tool arguments/logs/evidence, and the explicitly selected released `root` behavior. Archive verification records are `/tmp/assetvault-official-release-linux/verification.json` and `/tmp/assetvault-official-release-macos/verification.json`.

A separate two-file probe against published Linux 0.6.0 exposed the non-UTF-8 ID collision described above. The full raw-path implementation replaces the earlier fail-closed guard. `scripts/test-mcp-nonutf8.py` passed **87 assertions** on final Linux binary `23368dfa08d45c195b8ff462a9e9f44f3ab021a01479e6f5924204fe1474b989`, proving three distinct IDs and display names, case-insensitive byte-exact queries, correct EXIF, independent keyword sidecars, favorites without lossy preference keys, and unchanged original bytes. Evidence: `/tmp/assetvault-staged-nonutf8-linux.json` and `.log`.

Final Linux validation also passed **445 Rust tests with 7 ignored**, strict Clippy, the no-link Windows test check, **283 official-client**, **122 large-library**, **187 independent-client**, and **637 Pi 1.12.0 assertions** (`/tmp/assetvault-staged-full-test2.log`, `/tmp/assetvault-staged-official-linux.json`, `/tmp/assetvault-staged-large-linux.json`, `/tmp/assetvault-staged-independent-linux.json`, and `/tmp/assetvault-staged-pi-linux.json`). Five focused raw-path tests cover reversible display round-trips, distinct search/metadata/mutations, legacy preference migration or refusal, distinct roots, and face-index ambiguity/conflict handling.

macOS APFS rejected the invalid-byte fixture with **Errno 92**, so the four filesystem-dependent service tests were explicitly **ignored** and the Python rehearsal recorded **`skipped-filesystem`**, not a pass (`/tmp/assetvault-staged-nonutf8-macos.json`). Pure encoding tests still ran. Final Mac binary `548674741789ad116e728c3a1d0aec2a3bc9597722c4f849700202b83746f053` passed **431 Rust tests with 10 ignored**, strict Clippy, **283 official-client**, **122 large-library**, and **187 independent-client assertions** (`/tmp/assetvault-staged-full-mac.log`, `/tmp/assetvault-staged-official-macos.json`, `/tmp/assetvault-staged-large-macos.json`, and `/tmp/assetvault-staged-independent-macos.json`). Non-UTF-8 filesystem behavior is therefore validated on Linux only; macOS filesystem acceptance remains unproven. The Mac Pi launcher was unavailable for a new Pi rerun, so no new Mac Pi result is claimed.

`scripts/test-mcp-large-library.py` builds **1,200 synthetic directory entries** from one temporary JPEG copy and verifies complete coverage through **12 bounded partition queries**. Published Linux and macOS binaries each passed **121 assertions**; fixed current-development binaries each passed **122** (the additional root-privacy check). Every run proved 1,200 unique names and opaque IDs, exact filename search, eight concurrent EXIF/metadata reads with correct sizes, unchanged original names/bytes, no sidecars or preferences, and an unchanged checked-in JPEG. Evidence: `/tmp/assetvault-mcp-large-library-linux-release.json`, `/tmp/assetvault-mcp-large-library-macos-release.json`, `/tmp/assetvault-staged-large-linux.json`, and `/tmp/assetvault-staged-large-macos.json`. Timings are recorded for information only with `performance_slo: false`; the 240-second timeout is a hang guard, not an approved latency threshold.

Counts and binary hashes in this section come from the exact archived staging tree, not the mixed working directory, which contains unrelated concurrent changes and additional tests.

These are headless MCP results plus folder-card/name-filter coverage, not real-window native acceptance. Core archives omit tag models, so tag inference was not exercised. A full Windows test link was not produced because the host lacks the `libmpv` import library; the no-link Windows test check passed. Large-library mutations, active-mutation disconnects, real-window GUI acceptance, and macOS non-UTF-8 filesystem acceptance remain open.

The checked-in `tests/fixtures/mcp/demo.pvlib` is synthetic and uses the intentionally public password `guide`. The client copies it before testing; the checked-in file is never mutated. See `tests/fixtures/mcp/README.md` for contents, hash, and the test-only regeneration command.
