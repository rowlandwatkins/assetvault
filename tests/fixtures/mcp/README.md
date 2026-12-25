# Synthetic MCP client fixture

`demo.pvlib` is a disposable encrypted AssetVault used only by `scripts/test-mcp-client.py` and the MCP service tests. It contains no personal data.

- Password: `guide` (intentionally public and only for this synthetic fixture)
- `ada.jpg`: project synthetic camera-EXIF image, one Ada face, caption `Existing`, internal concept `assetvault:custom`
- `hidden.jpg`: distinct synthetic image, one Ada face, marked `assetvault:hidden`
- SHA-256: `ad038241d99c2989663b61ab95cc55f5d338cfa90eeaade0a34e3addea5bac1a`

The client copies this file to a temporary directory before every run; the checked-in fixture is never mutated.

Regenerate from the repository root (vault IDs, salts, and therefore the file hash will change):

```sh
ASSETVAULT_MCP_FIXTURE=tests/fixtures/mcp/demo.pvlib \
  cargo test mcp::service::tests::generate_mcp_client_fixture -- --ignored --exact --nocapture
```

Update the hash above after regeneration. The generator exists only under `cfg(test)` and is not included in application binaries.
