# Dependency update review — 2026-12-23

## Applied compatible set

`cargo update` applied **47 compatible package updates**. Direct updates:

| Dependency | Previous | Updated |
|---|---:|---:|
| `gpui-kit` | 1.0.0 | **1.1.0** |
| `rustix` | 1.1.6 | **1.1.7** |
| `tokio` | 1.54.2 | **1.55.0** |
| `zip` | 9.10.0 | **9.10.1** |

The set also updates transitive dependencies including `gpui-base`, `gpui-component`, `async-io`, `zbus`, `notify`, `libc`, `thiserror`, and `zune-jpeg`.

Validation on the updated project and an independent temporary copy:

- **343 tests passed, 0 failed, 4 ignored**
- `cargo clippy --locked --all-targets -- -D warnings` passed
- `cargo audit --no-fetch` reported **no vulnerabilities** and the same **6 allowed unmaintained warnings**
- Dependency inventory regenerated: **827 package versions**
- Rust notice inventory regenerated: **496 unique texts, zero unresolved evidence gaps**

The first temporary test run omitted `tests/fixtures`; after restoring them, the complete suite passed. This was a fixture omission, not a dependency failure.

## Applied version-line changes — local candidate

The maintainer approved these seven migrations. They are applied locally with **no push or CI**:

| Dependency | Previous | Applied | Migration review |
|---|---:|---:|---|
| `base64` | 0.22.1 | **0.23.1** | Existing engine API and tests required no code changes. |
| `dirs` | 6.0.0 | **7.0.0** | Version 7 changes Windows `preference_dir` to roaming app data. AssetVault does not call `preference_dir`; its `config_dir`, `data_local_dir`, and cache paths are unchanged. |
| `kamadak-exif` | 0.5.5 | **0.6.2** | Existing reader usage compiles and media tests pass. |
| `png` | 0.17.16 | **0.18.1** | Existing decoder/encoder usage compiles and image tests pass. |
| `rand` | 0.9.5 | **0.10.5** | Updated `vault/crypto.rs` from `RngCore` to `Rng`, and the downloader from `Rng` to `RngExt`. No seeded deterministic output is used; vault tests pass. |
| `reqwest` | 0.12.28 | **0.13.5** | Replaced removed `rustls-tls` feature with `rustls`. This adds AWS-LC and platform-verifier dependencies and changes TLS provider/root handling; loopback tests and a real crates.io HTTPS request passed. |
| `windows-sys` | 0.61.2 | **0.101.0** | `cargo check --locked --target x86_64-pc-windows-gnu` passed. Native Windows runtime testing remains required. |

Older transitive copies remain where other crates require them; no duplicate major version was forcibly unified.

### Version-line validation

- **352 tests passed, 0 failed, 4 ignored**; clippy passed with warnings denied.
- Windows GNU target compile passed, including `windows-sys` 0.101 and the new TLS stack.
- Mac debug build and strict deep codesign passed; fresh GPUI captures were byte-identical to the pre-update captures.
- Real reqwest 0.13.5 HTTPS smoke returned **200 OK** and verified crates.io crate metadata.
- All seven relevant Python suites passed. Cargo audit reported only the same **6 allowed unmaintained warnings**.
- Dependency inventory regenerated: **829 package versions**. Rust notices: **495 unique texts, zero unresolved evidence gaps**.
- `package-rust-notices.py` now emits deterministic LF output. Two regenerations were byte-identical at SHA-256 `432845956bf2062fafb01ca189531948dd96e89995c433627bc9d80c08a78fd6`, with zero CRLF lines.
- Full pinned playback source archives were **not** regenerated because their large artifact caches are not present locally. Regenerate them and repeat clean-recipient/native-runtime checks before any release.

## Maintenance notes

Current and updated audits report no vulnerabilities and six unmaintained warnings: `paste`, `chrono`, `ttf-parser`, `zbus_names`, `zvariant`, and `zvariant_derive`. Unmaintained status is not itself a security vulnerability.

Follow-up validation completed on commit `53d36f5da3bd6eac476b25a8bbcf8b2116c69a79866f3512d5e3a9ed1be40619`: native macOS run **51394056247** and Windows run **51394056347** both succeeded, and fresh GPUI smoke captures covered the main window, narrow layout and AI Browser. Subsequent design-work captures also exercise `gpui-kit` 1.1.0 locally; no further push is authorized until development is complete.
