//! Build metadata: embed the short git hash of the current build for the
//! About dialog.
//!
//! Resolution order:
//! 1. `ASSETVAULT_BUILD_HASH` env var (set by CI / build scripts),
//! 2. `git rev-parse --short=7 HEAD` (local builds; appends `-dirty` when the
//!    tree has uncommitted changes),
//! 3. `.build-hash` file next to Cargo.toml (used on machines without `.git`,
//!    e.g. the rsynced macOS build tree).

use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=.build-hash");
    println!("cargo:rerun-if-changed=.git/HEAD");
    println!("cargo:rerun-if-changed=.git/index");
    for r in ["refs/heads/main", "refs/heads/master"] {
        let p = format!(".git/{r}");
        if std::path::Path::new(&p).exists() {
            println!("cargo:rerun-if-changed={p}");
        }
    }
    println!("cargo:rerun-if-env-changed=ASSETVAULT_BUILD_HASH");
    println!("cargo:rerun-if-env-changed=LIBMPV_LIB_DIR");

    // libmpv is linked with `-lmpv`. On macOS, Homebrew's libmpv lives in
    // /opt/homebrew/lib (Apple silicon) or /usr/local/lib (Intel); add the
    // search path and rpath automatically when present. Windows CI passes
    // LIBMPV_LIB_DIR pointing at the downloaded mpv-dev libmpv.dll.a.
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os == "macos" {
        for dir in [
            "/opt/homebrew/lib",
            "/opt/homebrew/opt/mpv/lib",
            "/usr/local/lib",
            "/usr/local/opt/mpv/lib",
        ] {
            if std::path::Path::new(dir).join("libmpv.dylib").exists() {
                println!("cargo:rustc-link-search=native={dir}");
                println!("cargo:rustc-link-arg-bins=-Wl,-rpath,{dir}");
            }
        }
    } else if target_os == "windows" {
        if let Ok(dir) = std::env::var("LIBMPV_LIB_DIR")
            && !dir.trim().is_empty()
        {
            println!("cargo:rustc-link-search=native={}", dir.trim());
        }
        embed_windows_icon();
    }

    let hash = std::env::var("ASSETVAULT_BUILD_HASH")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(git_short_hash)
        .or_else(|| {
            std::fs::read_to_string(".build-hash")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        })
        .unwrap_or_else(|| "unknown".to_string());

    println!("cargo:rustc-env=ASSETVAULT_BUILD_HASH={}", hash.trim());
}

/// GPUI uses icon resource 1 for the title bar; Explorer uses it for the file.
fn embed_windows_icon() {
    const ICON: &str = "packaging/assetvault.ico";
    println!("cargo:rerun-if-changed={ICON}");
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR"));
    let (script, object) = (out.join("icon.rc"), out.join("icon.o"));
    std::fs::write(&script, format!("1 ICON \"{ICON}\"\n")).expect("write icon script");
    let built = ["x86_64-w64-mingw32-windres", "windres"]
        .iter()
        .any(|tool| {
            Command::new(tool)
                .args(["--target=pe-x86-64", "-O", "coff", "-i"])
                .arg(&script)
                .arg("-o")
                .arg(&object)
                .status()
                .is_ok_and(|status| status.success())
        });
    assert!(built, "windres from MinGW-w64 is needed to embed {ICON}");
    println!("cargo:rustc-link-arg-bins={}", object.display());
}

fn git_short_hash() -> Option<String> {
    // Only trust git when this package's Cargo.toml is actually tracked by the
    // enclosing repository; otherwise an unrelated parent repo (e.g. a stale
    // checkout higher up the tree on a rsynced build machine) supplies a bogus
    // hash — fall back to `.build-hash` instead.
    let tracked = Command::new("git")
        .args(["ls-files", "--error-unmatch", "Cargo.toml"])
        .output()
        .ok()
        .is_some_and(|o| o.status.success());
    if !tracked {
        return None;
    }
    let out = Command::new("git")
        .args(["rev-parse", "--short=7", "HEAD"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let mut hash = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if hash.is_empty() {
        return None;
    }
    let dirty = Command::new("git")
        .args(["status", "--porcelain", "--untracked-files=no"])
        .output()
        .ok()
        .is_some_and(|o| o.status.success() && !o.stdout.is_empty());
    if dirty {
        hash.push_str("-dirty");
    }
    Some(hash)
}
