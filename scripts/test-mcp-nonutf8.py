#!/usr/bin/env python3
"""Verify full current-development MCP support for non-UTF-8 paths.

Uses official Python MCP SDK 1.30.0 and synthetic files only. Identity must use
raw OS bytes, while search uses reversible §xNN; display escapes. Published
0.6.0 is known to collapse these identities and is not the target of this test.

On filesystems that reject invalid-byte names, --allow-filesystem-skip records
an explicit skip rather than claiming application validation.
"""

from __future__ import annotations

import argparse
import hashlib
import importlib.metadata
import json
import os
from pathlib import Path
import tempfile
from typing import Any

import anyio
from mcp import ClientSession, StdioServerParameters
from mcp.client.stdio import stdio_client

ROOT = Path(__file__).resolve().parents[1]
CAMERA = ROOT / "assets/guide/provenance/examples/06-camera-exif.jpg"
SDK_VERSION = "1.30.0"
PROTOCOL = "2025-11-25"
checks = 0


def check(condition: bool, message: str) -> None:
    global checks
    checks += 1
    if not condition:
        raise AssertionError(message)
    print(f"OK {checks:03d} {message}", flush=True)


def sha256(path: Path | bytes) -> str:
    digest = hashlib.sha256()
    with open(path, "rb") as source:
        for chunk in iter(lambda: source.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def structured(result: Any, label: str) -> dict[str, Any]:
    check(result.isError is not True, f"{label}: tool succeeds")
    content = result.structuredContent
    check(isinstance(content, dict), f"{label}: structured content is present")
    return content


async def run(
    binary: Path,
    expected_version: str | None,
    work: Path,
    allow_filesystem_skip: bool,
) -> dict[str, Any]:
    folder = work / "Photos"
    folder.mkdir()
    home = work / "home"
    home.mkdir()
    encoded_root = os.fsencode(folder)
    raw_names = [b"nonutf8-\xff.jpg", b"nonutf8-\xfe.jpg", "nonutf8-§xFF;.jpg".encode()]
    for name in raw_names:
        path = os.path.join(encoded_root, name)
        try:
            with open(path, "wb") as target:
                target.write(CAMERA.read_bytes())
        except OSError as error:
            if allow_filesystem_skip and error.errno in (22, 92):
                return {
                    "status": "skipped-filesystem",
                    "reason": f"errno {error.errno}: {error.strerror}",
                }
            raise
    original_hashes = {name: sha256(os.path.join(encoded_root, name)) for name in raw_names}
    check(len(original_hashes) == 3, "two invalid-byte names and one literal-escape name exist")

    env = os.environ.copy()
    env.update(
        {
            "HOME": str(home),
            "XDG_CONFIG_HOME": str(home / ".config"),
            "XDG_DATA_HOME": str(home / "data"),
            "XDG_CACHE_HOME": str(home / "cache"),
        }
    )
    parameters = StdioServerParameters(
        command=str(binary),
        args=["mcp-stdio", "--root", str(folder), "--allow-mutations"],
        env=env,
        cwd=str(ROOT),
    )
    evidence: dict[str, Any] = {"status": "passed"}
    with anyio.fail_after(90):
        async with stdio_client(parameters) as (read, write):
            async with ClientSession(read, write) as session:
                initialized = await session.initialize()
                check(initialized.protocolVersion == PROTOCOL, f"negotiates {PROTOCOL}")
                check(initialized.serverInfo.name == "assetvault", "identifies AssetVault")
                if expected_version is not None:
                    check(
                        initialized.serverInfo.version == expected_version,
                        f"observes version {expected_version}",
                    )
                sources = structured(await session.call_tool("list_sources", {}), "sources")
                source = sources["sources"][0]
                check("root" not in source, "current development omits absolute root")
                source_id = source["id"]

                all_items = structured(
                    await session.call_tool(
                        "search_assets", {"source_id": source_id, "limit": 100}
                    ),
                    "full search",
                )
                check(all_items["total"] == 3, "all three raw paths are searchable")
                items = all_items["items"]
                ids = {item["id"] for item in items}
                names = {item["name"] for item in items}
                check(len(ids) == 3, "all three opaque asset IDs are distinct")
                expected_names = {
                    "nonutf8-§xFF;.jpg",
                    "nonutf8-§xFE;.jpg",
                    "nonutf8-§_xFF;.jpg",
                }
                check(names == expected_names, "display escapes are reversible and unambiguous")
                by_name = {item["name"]: item for item in items}
                first_id = by_name["nonutf8-§xFF;.jpg"]["id"]
                second_id = by_name["nonutf8-§xFE;.jpg"]["id"]
                literal_id = by_name["nonutf8-§_xFF;.jpg"]["id"]

                query_results: dict[str, str] = {}
                for query, expected_id, expected_name in [
                    ("§xFF;", first_id, "nonutf8-§xFF;.jpg"),
                    ("§XFF;", first_id, "nonutf8-§xFF;.jpg"),
                    ("§xFE;", second_id, "nonutf8-§xFE;.jpg"),
                    ("§_xFF;", literal_id, "nonutf8-§_xFF;.jpg"),
                ]:
                    result = structured(
                        await session.call_tool(
                            "search_assets",
                            {"source_id": source_id, "query": query, "limit": 100},
                        ),
                        f"query {query}",
                    )
                    check(result["total"] == 1, f"{query}: exactly one match")
                    check(result["items"][0]["id"] == expected_id, f"{query}: correct opaque ID")
                    check(
                        result["items"][0]["name"] == expected_name,
                        f"{query}: correct displayed name",
                    )
                    query_results[query] = expected_name
                evidence["queries"] = query_results

                for item_id, expected_name in [
                    (first_id, "nonutf8-§xFF;.jpg"),
                    (second_id, "nonutf8-§xFE;.jpg"),
                    (literal_id, "nonutf8-§_xFF;.jpg"),
                ]:
                    metadata = structured(
                        await session.call_tool(
                            "get_asset_metadata",
                            {"source_id": source_id, "asset_id": item_id},
                        ),
                        f"metadata {expected_name}",
                    )
                    check(metadata["asset"]["id"] == item_id, f"{expected_name}: correct ID")
                    check(
                        metadata["asset"]["name"] == expected_name,
                        f"{expected_name}: correct metadata name",
                    )
                    check(
                        metadata["metadata"]["camera"] == "Sample Camera X1",
                        f"{expected_name}: correct EXIF",
                    )
                    check(
                        metadata["asset"]["size"] == CAMERA.stat().st_size,
                        f"{expected_name}: correct original size",
                    )

                for item_id, keyword in [
                    (first_id, "first"),
                    (second_id, "second"),
                    (literal_id, "literal"),
                ]:
                    structured(
                        await session.call_tool(
                            "set_keywords",
                            {
                                "source_id": source_id,
                                "asset_id": item_id,
                                "keywords": [keyword],
                            },
                        ),
                        f"keywords {keyword}",
                    )
                    metadata = structured(
                        await session.call_tool(
                            "get_asset_metadata",
                            {"source_id": source_id, "asset_id": item_id},
                        ),
                        f"updated metadata {keyword}",
                    )
                    check(
                        metadata["asset"]["keywords"] == [keyword],
                        f"{keyword}: mutation stayed on the selected raw path",
                    )

                structured(
                    await session.call_tool(
                        "set_favorite",
                        {"source_id": source_id, "asset_id": first_id, "favorite": True},
                    ),
                    "favorite first raw path",
                )
                favorites = structured(
                    await session.call_tool(
                        "search_assets",
                        {"source_id": source_id, "favorites_only": True, "limit": 100},
                    ),
                    "favorites search",
                )
                check(favorites["total"] == 1, "only the selected raw path is favorite")
                check(
                    favorites["items"][0]["id"] == first_id,
                    "favorite ID is independent of the other raw paths",
                )

    for name, expected_hash in original_hashes.items():
        check(
            sha256(os.path.join(encoded_root, name)) == expected_hash,
            f"original bytes unchanged for {name!r}",
        )
    sidecars = [name for name in os.listdir(encoded_root) if name.endswith(b".assetvault-meta.json")]
    check(len(sidecars) == 3, "three distinct raw-path sidecars exist")
    check(len(os.listdir(encoded_root)) == 6, "only three originals and three sidecars exist")
    for name, keyword in zip(raw_names, ("first", "second", "literal"), strict=True):
        sidecar = os.path.join(encoded_root, name + b".assetvault-meta.json")
        with open(sidecar, "rb") as handle:
            text = json.load(handle)
        check(text["keywords"] == [keyword], f"sidecar {keyword} has independent content")

    preference_files = list(home.rglob("inspector.json"))
    check(len(preference_files) == 1, "favorite mutation wrote one preferences file")
    preferences = json.loads(preference_files[0].read_text())
    favorite_keys = preferences.get("favorite_paths", [])
    check(len(favorite_keys) == 1, "exactly one raw-path favorite key was stored")
    check(
        all("\ufffd" not in key for key in favorite_keys),
        "preferences contain no lossy replacement-character key",
    )
    check(sha256(CAMERA) == original_hashes[raw_names[0]], "checked-in synthetic JPEG is unchanged")
    evidence.update(
        {
            "display_names": sorted(expected_names),
            "unique_asset_ids": 3,
            "sidecar_count": 3,
            "favorite_key_count": 1,
            "lossy_preference_keys": 0,
            "original_names_and_bytes_unchanged": True,
            "mutations_distinct": True,
        }
    )
    return evidence


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", type=Path, default=ROOT / "target/debug/assetvault")
    parser.add_argument("--evidence", type=Path, default=Path("/tmp/assetvault-nonutf8-full-fix.json"))
    parser.add_argument("--expect-version")
    parser.add_argument(
        "--allow-filesystem-skip",
        action="store_true",
        help="record an explicit skip if the host rejects invalid-byte names (for example macOS APFS errno 92)",
    )
    args = parser.parse_args()
    if os.name != "posix":
        parser.error("non-UTF-8 filename rehearsal requires a POSIX filesystem")
    installed = importlib.metadata.version("mcp")
    check(installed == SDK_VERSION, f"official Python MCP SDK is pinned to {SDK_VERSION}")
    binary = args.binary.resolve()
    check(binary.is_file(), f"binary exists: {binary}")
    check(CAMERA.is_file(), "synthetic JPEG exists")
    camera_hash = sha256(CAMERA)
    with tempfile.TemporaryDirectory(prefix="assetvault-nonutf8-full-fix-") as temporary:
        outcome = anyio.run(
            run, binary, args.expect_version, Path(temporary), args.allow_filesystem_skip
        )
    evidence = {
        "protocol": PROTOCOL,
        "client": f"official Python MCP SDK {installed}",
        "expected_version": args.expect_version,
        "binary": str(binary),
        "binary_sha256": sha256(binary),
        "synthetic_jpeg_sha256": camera_hash,
        **outcome,
    }
    if outcome["status"] == "skipped-filesystem":
        evidence["assertions"] = checks
        args.evidence.write_text(json.dumps(evidence, indent=2, sort_keys=True) + "\n")
        print(f"SKIP {outcome['reason']}; evidence: {args.evidence}", flush=True)
        return
    check(sha256(CAMERA) == camera_hash, "checked-in synthetic JPEG hash is unchanged")
    evidence["assertions"] = checks
    args.evidence.write_text(json.dumps(evidence, indent=2, sort_keys=True) + "\n")
    print(f"PASS {checks} assertions; evidence: {args.evidence}", flush=True)


if __name__ == "__main__":
    main()
