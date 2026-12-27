# AssetVault MCP (0.6.0)

AssetVault 0.6.0 includes a **headless, local Model Context Protocol server** for scripted access to explicitly allowlisted folders and encrypted vaults. It uses `rust-mcp-sdk` **1.1.1 LTS**, MCP **2025-11-25**, and newline-delimited JSON-RPC over **stdio**. It does not open a window, start an HTTP listener, or contact a remote service.

**Development-status note:** the published 0.6.0 `list_sources` response also contains an absolute `root` field. The current development build removes that field to enforce the opaque-source boundary below; no newer tag or release has been created.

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
& 'C:\Program Files\AssetVault\assetvault.exe' mcp-stdio --help | Out-Host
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

Omit `--allow-mutations` for a read-only configuration. The client launches a **new headless process**; this is not a connection to an already-running AssetVault GUI.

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

Clients **must mask this input and must not log it**. The 2025-11-25 schema has no password-specific format, so the request also describes the field as sensitive. AssetVault does not log tool arguments or elicitation responses and configures no message observer. Passwords are zeroized after the unlock attempt and are never written to preferences, the vault list, or tool results.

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
```

The service tests use temporary folders, SQLite indexes, sidecars, and encrypted vaults. They cover search limits, real EXIF, hidden-file and symlink exclusion, malformed-preference fail-closed behavior, favorite/keyword persistence, People filtering, wrong passwords, lock/reopen behavior, and byte-identical original photos.

`scripts/test-mcp-client.py` is an **independent Python JSON-RPC client** and does not import `rust-mcp-sdk`. It launches the real binary in read-only and mutation-enabled modes and checks initialization, tool schemas/annotations, typical operations, ping, concurrent requests, elicitation, cancellation, wrong passwords, lock/reunlock persistence, clean EOF, and password redaction. Its evidence is written to `/tmp/assetvault-mcp-client-evidence.json` by default.

`scripts/test-mcp-pi-client.py` uses the **real Pi CLI, Pi SDK extension, and `@earendil-works/pi-mcp` low-level client**, not AssetVault's Rust SDK and not a model prompt. It checks CLI discovery, annotations, text/structured-result preservation, folder mutations, read-only enforcement, concurrent calls, vault elicitation, cancellation, wrong passwords, lock/reopen persistence, process-exit writer-lease release, and disconnect during elicitation. Evidence is written to `/tmp/assetvault-pi-mcp-client-evidence.json` by default. Pi **1.11.0's built-in extension does not register an elicitation handler**, so its `unlock_vault` call fails cleanly and leaves the vault locked. The low-level Pi client passes when the test supplies an explicit masked elicitation handler. This is a client-capability limitation; AssetVault deliberately does not add a password tool argument as a fallback. Final local runs passed **637 Pi assertions on Linux and 637 on macOS**, with zero unexpected client errors. Acceptance with other third-party clients remains separate.

The checked-in `tests/fixtures/mcp/demo.pvlib` is synthetic and uses the intentionally public password `guide`. The client copies it before testing; the checked-in file is never mutated. See `tests/fixtures/mcp/README.md` for contents, hash, and the test-only regeneration command.
