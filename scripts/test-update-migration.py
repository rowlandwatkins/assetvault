"""Offline routing rehearsal against reviewed updater sources. No signing or installation."""

import hashlib
import pathlib
import runpy
import subprocess
import tempfile

ROOT = pathlib.Path(__file__).resolve().parents[1]
SOURCES = {
    '0.5.0': 'a6b0133bb0f1eb6ffc631080a43ad60a80dc62f9211f82b25197c70b3cd5f28d',
    '0.5.1': 'bfde1dfc4c0c9983d9f32209d86ccc7471046cf5c8e635d7ba976fb7db73fe99',
    '0.5.2': 'bfde1dfc4c0c9983d9f32209d86ccc7471046cf5c8e635d7ba976fb7db73fe99',
}


def historical_module(version, digest):
    data = subprocess.check_output(['git', 'show', f'v{version}:src/update.rs'], cwd=ROOT)
    if hashlib.sha256(data).hexdigest() != digest:
        raise ValueError(f'Unreviewed updater source for v{version}')
    source = data.decode()
    structs = source[source.index('#[derive(Debug, Clone, Deserialize)]'):
                     source.index('#[derive(Debug)]\npub(crate) struct PreparedUpdate')]
    functions = source[source.index('fn version_parts('):source.index('fn sha256_file(')]
    # Simulate the three cfg! inputs, not three separate CPU/OS builds.
    functions = functions.replace('fn platform_key()', 'fn platform_key(os: &str)')
    for os_name, arch in [('macos', 'aarch64'), ('windows', 'x86_64')]:
        condition = f'cfg!(all(target_os = "{os_name}", target_arch = "{arch}"))'
        functions = functions.replace(condition, f'os == "{os_name}"')
    # Preserve the old exact lookup and early return. Stub only UI error reporting.
    branch = source[source.index('let Some(assets) = manifest.platforms.get('):
                    source.index('let target = match current_install_target()')]
    if 'return;' not in branch or 'No update archive' not in branch:
        raise ValueError('Unexpected missing-platform path')
    lookup = branch.split(' else {')[0].replace('platform_key()', 'platform_key(os)')
    return f'''
#[allow(dead_code)]
mod released_{version.replace('.', '_')} {{
    use serde::Deserialize;
    use std::collections::HashMap;
    {structs}
    {functions}
    fn selects(bytes: &[u8], os: &str) -> bool {{
        let manifest: Manifest = serde_json::from_slice(bytes).unwrap();
        assert!(newer_version(&manifest.version, "{version}"));
        {lookup} else {{ return false; }};
        !assets.full_file.is_empty() && !assets.core_file.is_empty()
    }}
    #[test]
    fn routes() {{
        let bytes = include_bytes!("latest.json");
        let generated: Manifest = serde_json::from_slice(bytes).unwrap();
        for (os, arch, suffix) in [("macos", "aarch64", "macOS-arm64.zip"),
                                  ("windows", "x86_64", "windows-x86_64.zip"),
                                  ("linux", "x86_64", "linux-x86_64.tar.gz")] {{
            assert!(!selects(bytes, os));
            let assets = crate::routing::select(&generated.platforms, os, arch).unwrap();
            assert!(assets.full_file.ends_with(suffix));
            assert!(assets.core_file.ends_with(suffix));
            let mut candidate: serde_json::Value = serde_json::from_slice(bytes).unwrap();
            let key = platform_key(os);
            let new_key = format!("{{key}}-v2");
            candidate["platforms"][key] = candidate["platforms"][&new_key].clone();
            assert!(selects(&serde_json::to_vec(&candidate).unwrap(), os));
            candidate["platforms"].as_object_mut().unwrap().remove(&new_key);
            candidate["minimum_updater"] = "99.0.0".into();
            assert!(selects(&serde_json::to_vec(&candidate).unwrap(), os));
        }}
    }}
}}
'''


def main():
    modules = ''.join(historical_module(v, digest) for v, digest in SOURCES.items())
    with tempfile.TemporaryDirectory(prefix='assetvault-routing-') as directory:
        project = pathlib.Path(directory)
        (project / 'Cargo.toml').write_text('''[package]
name = "update-routing-review"
version = "0.0.0"
edition = "2024"
[dependencies]
serde = { version = "1", features = ["derive"] }
serde_json = "1"
''')
        src = project / 'src'
        src.mkdir()
        (src / 'lib.rs').write_text('mod routing;\n' + modules)
        (src / 'routing.rs').write_bytes((ROOT / 'src/update/routing.rs').read_bytes())
        fixtures = runpy.run_path(str(ROOT / 'scripts/test-update-manifest.py'))
        fixtures['generate'](src)
        subprocess.run(['cargo', 'test', '--offline', '--lib', '--target-dir', 'target'],
                       cwd=project, check=True)


if __name__ == '__main__':
    main()
