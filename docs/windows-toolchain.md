# Windows playback toolchain — provenance review

**Engineering evidence, not redistribution clearance.** This covers the three compiler DLLs in the [experimental MinGW x64 playback build](playback-windows.md), plus selected header and embedded-source material. It does not describe the shinchiro binary in the current workflows, every input to the Rust executable, or every DLL in a future build. New AssetVault releases are being prepared under GPL-3.0-or-later; this evidence is not redistribution clearance.

## What the package evidence establishes

| Staged file | Arch Linux package | Direct importers in the 16-DLL specimen |
| --- | --- | --- |
| `libgcc_s_seh-1.dll` | `mingw-w64-gcc` 16.2.0-2 | HarfBuzz, libplacebo, libstdc++, swscale |
| `libstdc++-6.dll` | `mingw-w64-gcc` 16.2.0-2 | libplacebo |
| `libwinpthread-1.dll` | `mingw-w64-winpthreads` 14.0.0-1 | avutil, libgcc, libstdc++ |

The PE graph is from `scripts/playback-pe.py`, not an assertion about runtime loading on a clean Windows machine. All three specimens matched the installed cross-toolchain DLLs **and** the corresponding `usr/x86_64-w64-mingw32/bin/` bytes from the signed Arch packages. The four installed packages, including `mingw-w64-crt` and `mingw-w64-headers` 14.0.0-1, passed `pacman -Qkk`. Their archive digests matched the local package database.

[The lock](windows-toolchain.json) records the exact package filenames, source and recipe URLs, digests, signers and DLL hashes. The package URL is `https://archive.archlinux.org/packages/m/<package>/<filename>`; detached signatures append `.sig`. Each `.BUILDINFO` identifies the package version and SHA-256 of the matching tagged Arch `PKGBUILD`. Each recipe's SHA-512 source pin matched the upstream tarball. The collector reads the recipes as data; it never runs them.

- GCC's recipe edits `libbacktrace/configure` and `gcc/ada/rtinit.c`, enables shared and static libraries, POSIX threads and TLS, disables SJLJ and multilib, strips binaries and removes `/usr/share`. Keep the recipe, not just vanilla GCC. GCC's build environment lists MinGW binutils 2.47-1 and CRT, headers and winpthreads 14.0.0-1.
- The winpthreads package was **not built in that same environment**. Its build record lists MinGW GCC 15.2.0-1, binutils 2.46.0-1, CRT and headers 14.0.0-1 and a prior winpthreads 13.0.0-1. The recipe builds both shared and static libraries and strips the DLLs. These are recorded build dependencies, not evidence that all those binaries entered the result.
- Package signatures were checked using Arch's public keyring (observed `archlinux-keyring` 20260909-1) and expected primary fingerprints. GCC 16.2.0 was signed by subkey `7F74F97C103468EE5D750B583AB00996FC26A641` of the pinned Richard Guenther key. The MinGW-w64 14.0.0 recipe's bundled JonY key had expired in 2024 and was **rejected**. Updated public key material from Ubuntu's keyserver for the same `CAF5641F74F7DFBA88AE205693BDB53CD4EBC740` primary fingerprint extended validity to 2034. Reverification returned `GOODSIG` and `VALIDSIG`. No expiry override, personal keyring or private key was used. These are checks against reviewed pins, not independent certification of the publishers or ongoing revocation monitoring.

## Candidate texts and decisions still needed

1. **GCC:** preserve `COPYING3` and `COPYING.RUNTIME` (GCC Runtime Library Exception 3.1). Sampled `libgcc2.c`, the MinGW execute-stack implementation, `stl_vector.h` and `thread.cc` explicitly refer to the exception. The [exception](https://www.gnu.org/licenses/gcc-exception-3.1.html) applies to files carrying the grant and has conditions on Independent Modules, Target Code and Eligible Compilation Processes. It is not a blanket permissive licence for GCC or proof that every object in either prebuilt DLL qualifies. Review the exact runtime files, header instantiations, compiler/plugins, build path and redistribution of standalone DLLs separately. Do not assume that a package licence label resolves corresponding-source obligations.
2. **winpthreads:** `mingw-w64-libraries/winpthreads/COPYING` is **not** among the three notice files installed by the Arch package. It includes the MinGW project permission text and Lockless Inc. binary reproduction, disclaimer and non-endorsement conditions. Preserve those, plus file-specific credits: `mutex.c` and `spinlock.c` name Intel, and headers have differing years. `Makefile.am` builds a bootstrap `fakelib/libgcc.a` including `src/libgcc/dll_math.c`, which has a separate Regents of the University of California notice. Keep it for review; compilation into an archive does not establish which members were linked into the shipped DLL.
3. **CRT and headers:** preserve both `COPYING.MinGW-w64.txt` and the complete `COPYING.MinGW-w64-runtime.txt`. The latter is intended for linked programs. It covers multiple sources, including a Cephes discussion and Wine-derived headers/IDLs under LGPL terms. Trace actual use, including static startup objects and header code. This is distinct from shipping the Wine test environment or a Microsoft UCRT binary.
4. **FreeType:** the sampled generated `ftoption.h` enables `FT_CONFIG_OPTION_USE_ZLIB` without `FT_CONFIG_OPTION_SYSTEM_ZLIB`. `src/gzip/README.freetype` identifies embedded zlib 1.3.1 plus `ba829a4` and local modifications. Preserve `zlib.h`, the README and `patches/freetype-zlib.diff` with the complete FreeType source. The upstream README references CVE-2026-27171; that is not a security audit. If using FTL, include the required FreeType project credit in distribution documentation; the zlib notice does not substitute for it.
5. **HarfBuzz:** `src/ms-use/COPYING` is a separate Microsoft MIT notice. UCD, USE and emoji table headers identify Unicode 18.0 inputs. The packet includes a pinned snapshot of [Unicode License V3](https://www.unicode.org/license.txt), the table regeneration makefile and sample generated files. Confirm applicable input terms and collect exact Unicode data, Microsoft overrides, generation tools, language tags and registry snapshots. The OpenType tag table reports a 2024-12-06 update and a 2026-09-17 registry date. A current web licence is not the original data archive.

## Reproduce without touching an install

On Linux use Python 3.11+, `bsdtar` with zstd support, GnuPG, an independently provisioned Arch keyring and `curl` for optional downloads. Use the **same staged DLLs** and verified playback source cache as the [candidate rehearsal](candidate-packaging.md). `--playback` points to the directory containing `freetype.tar` and `harfbuzz.tar`. `--keyring` overrides `/usr/share/pacman/keyrings/archlinux.gpg`.

```sh
python3 scripts/test-windows-toolchain.py
work=$(mktemp -d)
python3 scripts/review-windows-toolchain.py --dlls "$DLLS" --playback "$PLAYBACK_ARCHIVES" \
  --cache "$work/cache" --out "$work/review" --fetch
(cd "$work/review" && sha256sum -c SHA256SUMS)
python3 scripts/review-windows-toolchain.py --dlls "$DLLS" --playback "$PLAYBACK_ARCHIVES" \
  --cache "$work/cache" --out "$work/repeat"
diff -qr "$work/review" "$work/repeat"
```

Keep both caches, the lock, scripts and output privately together. The tool pins 19 cached inputs (~414 MiB), uses an isolated temporary GPG home and requires a fresh output folder. Without `--fetch` it only reads local inputs. A changed key export, licence page, package, source, recipe or candidate requires review, not an automatic pin update. A checksum list detects changes; it is not a signature. A failed output is not usable.

The output is **not** a notice bundle or complete corresponding source. It contains selected source excerpts, build metadata and candidate texts. Do not include the review folder, toolchain packages or temporary public keyring in the application ZIP. Before publication, reconcile native and Rust link maps, recover remaining header/generated inputs (including Vulkan-Headers), reproduce or document the exact builds, review security advisories, and have the licence, attribution, source delivery and relinking arrangements reviewed for the actual release binaries.
