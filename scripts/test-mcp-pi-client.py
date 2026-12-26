#!/usr/bin/env python3
"""Acceptance-test AssetVault MCP with the real Pi CLI and Pi MCP client.

Only synthetic project images and a disposable copy of the public test vault are
used. The wrapper creates an isolated Pi agent directory, checks `pi mcp list`,
then runs the companion Node script against Pi's built-in extension and its
low-level MCP transport. No model prompt or network service is used.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
from typing import Any

ROOT = Path(__file__).resolve().parents[1]
CAMERA = ROOT / "assets/guide/provenance/examples/06-camera-exif.jpg"
LONDON = ROOT / "assets/guide/provenance/examples/01-london.jpg"
VAULT_PASSWORD = "guide"
WRONG_PASSWORD = "wrong-7f3a9c2e"
SECRETS = (VAULT_PASSWORD, WRONG_PASSWORD)
TOOLS = {
    "list_sources",
    "search_assets",
    "get_asset_metadata",
    "list_people",
    "set_favorite",
    "set_keywords",
    "unlock_vault",
    "lock_vault",
}

checks = 0


def check(condition: bool, message: str) -> None:
    global checks
    checks += 1
    if not condition:
        raise AssertionError(message)
    print(f"OK {checks:03d} {message}", flush=True)


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as source:
        for chunk in iter(lambda: source.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def redact(text: str) -> str:
    for secret in SECRETS:
        text = text.replace(secret, "<redacted>")
    return text


def run(command: list[str], *, env: dict[str, str], cwd: Path, timeout: int = 120) -> subprocess.CompletedProcess[str]:
    result = subprocess.run(command, cwd=cwd, env=env, text=True, capture_output=True, timeout=timeout)
    if result.returncode != 0:
        raise AssertionError(
            f"Command failed ({result.returncode}): {command}\n"
            f"stdout:\n{redact(result.stdout)}\nstderr:\n{redact(result.stderr)}"
        )
    return result


def package_module(pi: Path, version: str) -> tuple[Path, Path, Path]:
    """Locate the managed Pi SDK, shutdown helper, and low-level MCP package."""
    override = os.environ.get("PI_CODING_AGENT_MODULE")
    candidates = [Path(override)] if override else []
    candidates.append(
        pi.parent.parent
        / "install"
        / "releases"
        / version
        / "node_modules"
        / "@earendil-works"
        / "pi-coding-agent"
        / "dist"
        / "index.js"
    )
    resolved = pi.resolve()
    for parent in resolved.parents:
        package = parent / "package.json"
        if not package.is_file():
            continue
        try:
            name = json.loads(package.read_text()).get("name")
        except (OSError, ValueError):
            continue
        if name == "@earendil-works/pi-coding-agent":
            candidates.append(parent / "dist" / "index.js")
            break
    for module in candidates:
        if not module.is_file():
            continue
        runner = module.parent / "core" / "extensions" / "runner.js"
        pi_mcp = module.parent.parent.parent / "pi-mcp" / "dist" / "index.js"
        if runner.is_file() and pi_mcp.is_file():
            return module.resolve(), runner.resolve(), pi_mcp.resolve()
    raise AssertionError(
        "Could not locate the Pi SDK and @earendil-works/pi-mcp. "
        "Set PI_CODING_AGENT_MODULE to the installed dist/index.js."
    )


def write_config(agent: Path, binary: Path, folder: Path, vault: Path, home: Path, mutations: bool) -> Path:
    args = ["mcp-stdio", "--root", str(folder), "--root", str(vault)]
    if mutations:
        args.append("--allow-mutations")
    config = {
        "mcpServers": {
            "assetvault": {
                "command": str(binary),
                "args": args,
                "cwd": str(ROOT),
                "env": {
                    "HOME": str(home),
                    "XDG_CONFIG_HOME": str(home / ".config"),
                    "XDG_DATA_HOME": str(home / "data"),
                    "XDG_CACHE_HOME": str(home / "cache"),
                },
                "exposure": "direct",
                "timeout": 20,
            }
        }
    }
    path = agent / "mcp.json"
    path.write_text(json.dumps(config, indent=2) + "\n")
    return path


def check_cli_list(pi: Path, agent: Path, env: dict[str, str], work: Path, label: str) -> dict[str, Any]:
    result = run(
        [str(pi), "--agent-dir", str(agent), "mcp", "list", "--json"],
        env=env,
        cwd=work,
    )
    listing = json.loads(result.stdout)
    check(listing.get("errors") == [], f"{label}: pi mcp list has no errors")
    servers = listing.get("servers", [])
    check(len(servers) == 1, f"{label}: one AssetVault server")
    server = servers[0]
    check(server.get("state") == "connected", f"{label}: real Pi CLI connects")
    check(set(server.get("tools", [])) == TOOLS, f"{label}: real Pi CLI discovers all eight tools")
    check(all(secret not in result.stdout + result.stderr for secret in SECRETS), f"{label}: CLI output redacts passwords")
    return listing


def run_node(
    node: Path,
    script: Path,
    *,
    work: Path,
    config: Path,
    env: dict[str, str],
    mode: str,
    mutations: bool,
) -> dict[str, Any]:
    child_env = env.copy()
    child_env.update(
        {
            "ASSETVAULT_PI_WORK": str(work),
            "ASSETVAULT_PI_CONFIG": str(config),
            "ASSETVAULT_PI_MODE": mode,
            "ASSETVAULT_PI_MUTATIONS": "1" if mutations else "0",
        }
    )
    result = run([str(node), str(script)], env=child_env, cwd=work, timeout=180)
    check(all(secret not in result.stderr for secret in SECRETS), f"{mode} mutations={mutations}: Node stderr redacts passwords")
    check(all(secret not in result.stdout for secret in SECRETS), f"{mode} mutations={mutations}: Node evidence contains no password values")
    evidence = json.loads(result.stdout)
    check(evidence.get("ok") is True, f"{mode} mutations={mutations}: Pi client acceptance passes")
    check(evidence.get("assertions", 0) > 0, f"{mode} mutations={mutations}: assertions were executed")
    return evidence


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", type=Path, default=ROOT / "target/debug/assetvault")
    parser.add_argument("--fixture", type=Path, default=ROOT / "tests/fixtures/mcp/demo.pvlib")
    parser.add_argument("--pi", type=Path, default=None, help="Pi launcher (default: ~/.pi/agent/bin/pi or PATH)")
    parser.add_argument("--node", type=Path, default=None, help="Node 22+ (default: NODE, PATH, or /opt/homebrew/bin/node)")
    parser.add_argument("--evidence", type=Path, default=Path("/tmp/assetvault-pi-mcp-client-evidence.json"))
    args = parser.parse_args()

    binary = args.binary.resolve()
    fixture = args.fixture.resolve()
    pi = (args.pi or os.environ.get("PI_BIN") or shutil.which("pi") or str(Path.home() / ".pi/agent/bin/pi"))
    pi = Path(pi).resolve()
    node = args.node or os.environ.get("NODE") or shutil.which("node")
    if not node and Path("/opt/homebrew/bin/node").is_file():
        node = "/opt/homebrew/bin/node"
    check(binary.is_file(), f"AssetVault binary exists: {binary}")
    check(fixture.is_file(), f"synthetic vault exists: {fixture}")
    check(pi.is_file(), f"Pi launcher exists: {pi}")
    check(bool(node and Path(node).is_file()), f"Node exists: {node}")
    node = Path(node).resolve()
    fixture_hash = sha256(fixture)
    binary_hash = sha256(binary)
    version = run([str(pi), "--version"], env=os.environ.copy(), cwd=ROOT).stdout.strip()
    module, runner, pi_mcp = package_module(pi, version)
    check(True, f"Pi {version} SDK and low-level MCP package located")

    with tempfile.TemporaryDirectory(prefix="assetvault-pi-mcp-") as temporary:
        work = Path(temporary)
        folder = work / "Photos"
        folder.mkdir()
        home = work / "home"
        home.mkdir()
        agent = work / "agent"
        agent.mkdir()
        shutil.copy(CAMERA, folder / "ada.jpg")
        shutil.copy(LONDON, folder / "other.jpg")
        shutil.copy(CAMERA, folder / ".hidden.jpg")
        (folder / "ada.jpg.assetvault-meta.json").write_text(
            json.dumps({"version": 1, "caption": "Keep this caption", "keywords": ["old"]})
        )
        try:
            (folder / "link.jpg").symlink_to(folder / "ada.jpg")
        except (OSError, NotImplementedError):
            pass
        vault = work / "demo.pvlib"
        shutil.copy(fixture, vault)
        original_hashes = {path.name: sha256(path) for path in (folder / "ada.jpg", folder / "other.jpg")}

        env = os.environ.copy()
        env.update(
            {
                "HOME": str(home),
                "XDG_CONFIG_HOME": str(home / ".config"),
                "XDG_DATA_HOME": str(home / "data"),
                "XDG_CACHE_HOME": str(home / "cache"),
                "PI_OFFLINE": "1",
                "PI_CODING_AGENT_DIR": str(agent),
                "PI_CODING_AGENT_MODULE": str(module),
                "PI_CODING_AGENT_RUNNER": str(runner),
                "PI_MCP_MODULE": str(pi_mcp),
            }
        )
        script = ROOT / "scripts/test-mcp-pi-client.mjs"
        evidence: dict[str, Any] = {"runs": []}

        config = write_config(agent, binary, folder, vault, home, True)
        cli_mutations = check_cli_list(pi, agent, env, work, "mutation-enabled CLI")
        extension_mutations = run_node(node, script, work=work, config=config, env=env, mode="extension", mutations=True)
        evidence["runs"].append({"cli": cli_mutations, "node": extension_mutations})

        config = write_config(agent, binary, folder, vault, home, False)
        cli_read_only = check_cli_list(pi, agent, env, work, "read-only CLI")
        extension_read_only = run_node(node, script, work=work, config=config, env=env, mode="extension", mutations=False)
        evidence["runs"].append({"cli": cli_read_only, "node": extension_read_only})

        config = write_config(agent, binary, folder, vault, home, True)
        low_level = run_node(node, script, work=work, config=config, env=env, mode="low-level", mutations=True)
        evidence["runs"].append({"node": low_level})

        for name, expected in original_hashes.items():
            check(sha256(folder / name) == expected, f"original folder photo is byte-identical: {name}")
        check(sha256(fixture) == fixture_hash, "checked-in vault fixture was not mutated")
        node_assertions = sum(run["node"]["assertions"] for run in evidence["runs"])
        evidence.update(
            {
                "protocol": "2025-11-25",
                "client": "Pi CLI mcp list + Pi SDK built-in extension + @earendil-works/pi-mcp low-level client",
                "pi_version": version,
                "pi_module": str(module),
                "binary": str(binary),
                "binary_sha256": binary_hash,
                "fixture_sha256": fixture_hash,
                "wrapper_assertions": checks,
                "node_assertions": node_assertions,
                "assertions": checks + node_assertions,
                "known_client_limitation": "Pi 1.11.0's built-in extension has no elicitation UI; the low-level Pi client passes with an explicit masked test handler.",
            }
        )

    args.evidence.write_text(json.dumps(evidence, indent=2) + "\n")
    print(f"PASS {evidence['assertions']} assertions; evidence: {args.evidence}", flush=True)


if __name__ == "__main__":
    main()
