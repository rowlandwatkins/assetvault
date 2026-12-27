# PrismVault MCP capabilities and limits

## Short answer

PrismVault's MCP server can **inspect explicitly allowlisted folders and existing encrypted vaults, list assets, read selected EXIF metadata, list People, and change favorites or keywords**. It can unlock and lock an existing vault when the client supports secure password elicitation.

It **cannot currently add a folder to the running PrismVault GUI, create a vault, import images, return full images or previews, or provide a complete EXIF dump**. It is a headless, local automation interface, not a remote control for the application window.

This document describes published **0.6.0** and clearly marks current-development differences. A capability marked as future work is not available yet. See [the MCP guide](mcp.md) for configuration and protocol details and [TASKS.md](../TASKS.md) for the roadmap.

## Capability matrix

| Requested operation | Available? | Current behavior and boundary |
|---|---|---|
| List allowlisted sources | **Yes** | `list_sources` returns source names, opaque IDs, folder/vault kind, and locked/ready status. Current development omits absolute root paths; published 0.6.0 also returns a `root` field. |
| Add a folder to the MCP server | **At launch only** | Start a new server with `--root /path/to/existing-folder`. There is no tool that adds a root to an already-running server. |
| Add a folder to the running PrismVault GUI | **No** | MCP does not connect to or manipulate GUI state. Use the application's existing **New Source…** workflow. |
| Create a new vault | **No** | Only an existing `.pvlib` explicitly supplied with `--root` can be opened. Vault creation remains a GUI operation. |
| List images and other assets | **Yes** | `search_assets` searches visible items by name, relative path, caption, and keywords, with optional favorites-only filtering and result limits. Folder scanning is non-recursive. |
| Read basic asset metadata | **Yes** | Results include opaque asset ID, name, source-relative path, kind, size, favorite state, caption, and keywords. |
| Read EXIF content | **Selected fields only** | `get_asset_metadata` returns available capture time, camera, aperture, ISO, and focal length. It does not return every EXIF tag. |
| Report missing or bad metadata | **Yes** | Metadata responses distinguish available data from missing, unreadable, unsupported, and oversized inputs rather than substituting filesystem timestamps or estimates. |
| View a full image or preview | **No** | No image, thumbnail, or preview resource is exposed. |
| Change favorite state | **Yes, with opt-in** | `set_favorite` requires `--allow-mutations` and a visible asset in an allowlisted source. |
| Replace user keywords | **Yes, with opt-in** | `set_keywords` requires `--allow-mutations`. Captions and internal vault concepts are preserved. |
| Edit a caption | **No dedicated tool** | Captions can be read and are preserved during keyword edits, but MCP cannot currently replace them. |
| List People | **Yes** | `list_people` reads the existing folder index or current decrypted vault bundles. It does not start a face scan. |
| Unlock an existing vault | **Yes, with opt-in and elicitation** | `unlock_vault` requires `--allow-mutations` and a client that answers `elicitation/create`. The password is never a tool argument. |
| Lock a vault | **Yes** | `lock_vault` clears the MCP process's vault session and releases its writer lease. It is idempotent and allowed even in read-only mode. |
| Import images into a folder or vault | **No** | No import tool or implicit background import exists. |
| Scan faces, rename/merge People, or remove detections | **No** | These operations are deliberately outside the current MCP boundary. |
| Delete assets, compact a vault, or change its password | **No** | No destructive vault-management tools are exposed. |
| Control the running GUI | **No** | Selection, filters, windows, unlocked GUI sessions, and workspace state are independent of MCP. |

## A typical read-only workflow

Start the server with only the roots the client needs:

```sh
assetvault mcp-stdio \
  --root /path/to/Photos \
  --root /path/to/existing.pvlib
```

A client can then:

1. Call `list_sources` and retain the opaque source IDs.
2. Call `search_assets` with a folder source ID to list visible images and supported assets.
3. Call `get_asset_metadata` with the source and asset IDs to read basic fields and selected EXIF values.
4. Call `list_people` if the existing index should be inspected.
5. Call `lock_vault` when finished with any vault session.

A locked vault must be unlocked before its assets or People can be read. Unlocking requires a separate mutation-enabled launch and a client with elicitation support.

For mutations, add `--allow-mutations` at process launch. Without that flag, favorite, keyword, and unlock operations are rejected. Read-only access is the default.

## What mutations change

| Operation | Folder storage | Encrypted vault storage | Original photo bytes |
|---|---|---|---|
| `set_favorite` | Updates the existing `inspector.json` favorites set | Appends encrypted star state | Unchanged |
| `set_keywords` | Atomically updates the asset's `*.assetvault-meta.json` sidecar | Appends encrypted concept state while preserving captions and internal concepts | Unchanged |
| `unlock_vault` / `lock_vault` | Not applicable | Opens or clears the independent MCP vault session | Unchanged |

Keywords are limited to 32 unique values and 64 UTF-8 bytes each. Reserved `caption:` and `assetvault:` prefixes are rejected so automation cannot forge captions, hidden markers, or other internal state.

External edits are **not pushed into a running GUI**. Close the GUI before mutating the same folder preferences or roots to avoid stale views and lost updates. An unlocked MCP vault retains the normal writer lease until `lock_vault` or process exit, so the same vault must not simultaneously be opened by another writer.

## Privacy and security boundaries

- **Explicit roots only:** clients cannot supply arbitrary filesystem paths. Every asset lookup is resolved inside a launch-time allowlisted root.
- **Opaque IDs:** source and asset IDs replace absolute paths in lookups. Asset paths in results are source-relative. Current development also omits absolute root paths from `list_sources`; published 0.6.0 includes that field.
- **Raw-path identity and reversible display:** current development hashes raw Unix bytes or Windows UTF-16 units for source/asset/preference/face-index identity instead of using lossy Unicode. Ordinary valid UTF-8 keys remain compatible. Display text escapes `§` as `§_`, invalid Unix bytes as `§xNN;`, and unpaired UTF-16 units as `§uNNNN;`, so search, metadata, favorites, keywords, and hidden state remain distinct. For example, raw `0xFF` displays as `§xFF;` while a valid literal `§xFF;` displays as `§_xFF;`. **Published 0.6.0 could collapse these identities; do not use its MCP metadata or mutations on such folders. No published release contains the fix.**
- **Legacy collision handling:** unambiguous legacy preference and face-index keys are resolved in memory without writes during read-only operations. Ambiguous or conflicting legacy state fails closed rather than risking cross-file disclosure or mutation. GUI preference lookups retain legacy aliases so old hidden entries cannot become visible after the identity change; ambiguous legacy GUI entries can over-match and require review.
- **Hidden content stays excluded:** dotfiles, symlinks, folder-preference-hidden files, and vault items marked `assetvault:hidden` are not exposed. There is no `include_hidden` option.
- **Fail closed:** malformed or unreadable folder preferences produce an error rather than risking disclosure of hidden paths.
- **Passwords use elicitation:** clients must mask password input and avoid logging it. PrismVault zeroizes the password after the unlock attempt and does not return or persist it in preferences or tool results.
- **Local stdio only:** the server opens no HTTP listener and contacts no remote service. It does not embed itself in the GUI process.
- **Metadata size limit:** metadata decoding is capped at 64 MiB per item; larger items report `too_large` instead of being loaded without a bound.

Pi 1.11.0's built-in MCP extension currently has no elicitation UI, so its `unlock_vault` call fails cleanly and leaves the vault locked. Pi's low-level client works when given an explicit masked elicitation handler. This is a client-capability limitation, not a reason to accept passwords as ordinary tool arguments.

The **official Python MCP SDK 1.30.0** also passed **283 assertions against each published v0.6.0 core binary on Linux and macOS**, including form elicitation, encrypted persistence, concurrency, and clean reconnect/writer-lease release. Separate 1,200-image rehearsals passed **121 assertions per published binary** and **122 per fixed current-development binary**, covering complete search partitions, unique IDs, exact search, and concurrent metadata. The full raw-path rehearsal passed **87 assertions on Linux**, proving distinct IDs, byte-exact queries, metadata, independent keyword sidecars, favorites, and unchanged originals. The tests have separate modes for published 0.6.0's absolute `root` field and current development's omission of that field, with canonical path comparisons. See [Tests and synthetic evidence](mcp.md#tests-and-synthetic-evidence) for final hashes, evidence paths, the published non-UTF-8 warning, macOS filesystem limits, and remaining mutation/disconnect work.

## Future work, not current features

The roadmap in [TASKS.md](../TASKS.md) separately tracks:

- source/root lifecycle and vault-creation semantics, including consent, password setup, failure atomicity, and writer leases;
- richer EXIF and caption editing with explicit field, privacy, and storage rules;
- consented previews and imports with size limits, cancellation, and encrypted-vault plaintext protections;
- People/face and destructive-operation semantics, including hidden-item and cross-root cluster boundaries;
- whether independent headless sessions are sufficient or an opt-in, authenticated local GUI bridge is required.

None of those items should be inferred from the existing eight tools.
