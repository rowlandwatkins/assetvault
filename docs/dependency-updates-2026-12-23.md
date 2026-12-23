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

## Deferred version-line changes

These were **not applied** and need separate API/behavior migration review:

| Dependency | Current | Latest stable |
|---|---:|---:|
| `base64` | 0.22.1 | 0.23.1 |
| `dirs` | 6.0.0 | 7.0.0 |
| `kamadak-exif` | 0.5.5 | 0.6.2 |
| `png` | 0.17.16 | 0.18.1 |
| `rand` | 0.9.5 | 0.10.5 |
| `reqwest` | 0.12.28 | 0.13.5 |
| `windows-sys` | 0.61.2 | 0.101.0 |

All other direct dependencies queried were current on latest stable. Duplicate transitive major versions (`base64`, `png`, `bitflags`, `ashpd`, `harfrust`, and others) should not be forcibly unified without checking each dependent crate.

## Maintenance notes

Current and updated audits report no vulnerabilities and six unmaintained warnings: `paste`, `chrono`, `ttf-parser`, `zbus_names`, `zvariant`, and `zvariant_derive`. Unmaintained status is not itself a security vulnerability.

Follow-up validation completed on commit `53d36f5da3bd6eac476b25a8bbcf8b2116c69a79866f3512d5e3a9ed1be40619`: native macOS run **51394056247** and Windows run **51394056347** both succeeded, and fresh GPUI smoke captures covered the main window, narrow layout and AI Browser. Subsequent design-work captures also exercise `gpui-kit` 1.1.0 locally; no further push is authorized until development is complete.
