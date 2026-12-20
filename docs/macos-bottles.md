# Apple Silicon playback — Homebrew bottles and source edits

**Private engineering review, not a release or a corresponding-source offer.** This covers the specific 21-library software profile in `target/playback.UzLRLRJn/AssetVault.app`, not a future rebuild or the default Homebrew mpv stack. ONNX Runtime is outside the playback count. See [the two Mac profiles](playback-review.md) and [release gates](v0.5.3-readiness.md).

## Evidence and limits

[The bottle lock](macos-bottles.json) pins all 21 bundled playback file hashes, 12 Homebrew bottle hashes and nine additional inputs. The existing [source inventory](playback-macos.json) supplies archive, recipe and version pins; [the software profile](playback-software.json) supplies UUIDs. The collector checked all 15 upstream source archives for this profile and the additional gobject-introspection resource.

| Input | Result |
| --- | --- |
| 12 Homebrew bottles | Digest from the corresponding local Homebrew SPDX record matched the archive. Seven were available locally; all 12 were also retrieved independently by digest from the public registry. |
| 12 recipes and bottle SPDX files | Each `.brew/*.rb` matched the installed formula snapshot; each package's recorded source SHA-256 matched the pinned upstream archive. gettext lists the GNU mirror redirector, while the pinned download uses its declared `ftp.gnu.org` mirror. |
| 13 Homebrew dylibs | Both Mach-O `LC_UUID` and the SHA-256 of `__TEXT,__text` matched between the original bottle and packaged file. Brotli contributes two; dav1d, FreeType, FriBidi, gettext (`libintl`), GLib, Graphite2, HarfBuzz, libass, libpng, libunibreak and PCRE2 contribute one each. |
| Eight private dylibs | FFmpeg (six), mpv and software libplacebo matched recorded UUIDs and the newly pinned packaged bytes. They have no Homebrew bottle comparison. See [build configuration and CoreAudio patch](playback-build.md). |

The text comparison checks the principal machine-code section, not constants, all executable sections, symbol bindings or configuration. Relocation, install-name rewriting and signing can change the complete binary. Whole-file pins identify this particular post-signing specimen. Matching a source digest to a bottle's metadata does **not** prove that compiling the source reproduces the binary. The OCI manifest contains attestation material; this review checked its pinned bytes, revision and layer digest, not a Sigstore trust chain.

## GLib 2.90.2 — recovered inputs

The installed `.brew` directory lacked the local patch, and the installation receipt did not supply a tap commit. The cached `arm64_golden_gate` OCI manifest did. Its `org.opencontainers.image.revision` is `775ae0f605dbe5374496f49587c36e195ce3c978`. The public manifest retrieved by digest matched the cached copy. The [formula at that revision](https://github.com/Homebrew/homebrew-core/blob/775ae0f605dbe5374496f49587c36e195ce3c978/Formula/g/glib.rb) includes a different `bottle do` block; removing **only** that block yields the exact formula inside this bottle. Do not take the older bottle digests from that block.

- [Homebrew patch](https://github.com/Homebrew/homebrew-core/blob/775ae0f605dbe5374496f49587c36e195ce3c978/Patches/glib/hardcoded-paths.diff): `d846efd0bf62918350da94f850db33b0f8727fece9bfaf8164566e3094e80c97`. Retain it with the Homebrew BSD 2-Clause licence. The collector preserves the unmodified patch, formula, metadata and selected Homebrew implementation files; none are evaluated as Ruby.
- The bottle records Homebrew `7.0.16-42-gcc5db66`, resolved from the Mac's Homebrew Git checkout to `cc5db66abe5cf301baa1f3b618824e1e20f11ceb`. `LocalPatch` inherits `EmbeddedPatch`: replace `@@HOMEBREW_PREFIX@@` with `/opt/homebrew`, then strip one path component. This changes XDG data-directory defaults in `gio/xdgmime/xdgmime.c` and `glib/gutils.c` and adds a typelib search directory in `girepository/girepository.c`. The formula also removes `install_emptydir(glib_giomodulesdir)` from `gio/meson.build`.
- The collector used `git apply --no-index` on a temporary subset of the pinned source. Two hunks moved by +6 and −94 lines. A second replay with macOS `/usr/bin/patch -g 0 -f -p1` and the Meson edit produced byte-identical results for all four files. Only `libglib` is bundled here, not the entire GLib tool suite.
- The extra [gobject-introspection 1.86.0 archive](https://download.gnome.org/sources/gobject-introspection/1.86/gobject-introspection-1.86.0.tar.xz) matched the resource pin `920d1a3fcedeadc32acff95c2e203b319039dd4b4a08dd1a2dfd283d19c0b9ae`. Its `COPYING` distinguishes the typelib library from the tools. This is a build input, not an additional playback dylib.
- Recipe order: first stage GLib with introspection disabled, add staged pkg-config and binary paths, stage gobject-introspection with Cairo, documentation tools and tests disabled, then install GLib with introspection enabled and both library types. The recipe sets `gio_module_dir`, local state and runtime paths, disables dtrace, tests and symbolic functions. Homebrew's standard Meson arguments set the prefix, `lib` directory, release build and `--wrap-mode=nofallback`. The bottle metadata reports macOS 27, Xcode 27.2 and CLT 27.2.0.0.1792721180. These are not a complete compiler command log.
- The collector checks the final GIO module variable and gettext linker/include edits in the bottle's two `.pc` files. It also replays FreeType's `%PKG_CONFIG%` replacement in `builds/unix/freetype-config.in`. Preserve the other recipes, including FreeType, Graphite2 and libpng post-install prefix changes; these checks are not a replay of all Homebrew installation steps.

## Remaining clean-host check

The Mac bundle passed strict deep ad-hoc signature verification. `otool -L` on the packaged GLib points at bundled `libintl` and PCRE2. However, a byte scan of all 21 libraries found `/opt/homebrew/` in **two**: GLib has the Cellar locale and library directories and `/opt/homebrew/share/:/usr/share/`; `libintl` has its Cellar locale directory. Data search paths are not dyld load commands. This does not demonstrate a file read or a failure. Test under a non-English locale on a Mac without Homebrew and check actual lookups, module behaviour, captions and fallback. If needed, use controlled relocatable builds rather than editing signed bytes. Still review the exact SDK, dependency versions, generated code, notices, security and relinking/source-delivery terms for the release specimen.

## Reproduction

Use Python 3.11+, Git and, for missing downloads, curl. Start with the 15 verified software-profile archives from `scripts/playback-review.py --software --fetch --out NEW_DIR` and the original Frameworks folder or an exact isolated copy. `--fetch` below only fills missing bottle-review inputs (~30 MiB). A different build or signed copy requires a new review, not regeneration of pins to make a check pass.

```sh
python3 scripts/test-macos-bottles.py
work=$(mktemp -d)
python3 scripts/review-macos-bottles.py --archives "$SOFTWARE_ARCHIVES" \
  --frameworks "$FRAMEWORKS" --cache "$work/cache" --out "$work/review" --fetch
python3 scripts/review-macos-bottles.py --archives "$SOFTWARE_ARCHIVES" \
  --frameworks "$FRAMEWORKS" --cache "$work/cache" --out "$work/repeat"
diff -qr "$work/review" "$work/repeat"
(cd "$work/review" && shasum -a 256 -c SHA256SUMS)
```

The new output directory holds 44 evidence files plus checksums. Keep **both caches** separately; the packet is intentionally not a complete source tree. `core/` contains the raw Homebrew inputs, `bottles/` the actual bottle recipes and selected metadata, `replayed/` the five edited files, and `libraries.json` the comparison results. Linux and the native Mac produced identical checksums. Modified patch and GLib files were rejected. Do not put this evidence in application archives or treat the checksum list as a signature.
