#!/usr/bin/env python3
"""Exercise MCP search/metadata over 1,200 synthetic images.

Uses official Python MCP SDK 1.30.0 and hardlinks to one temporary JPEG copy
when the filesystem supports them. This is a correctness/boundedness rehearsal,
not a latency SLO or a native GUI test. No personal media is used.
"""

from __future__ import annotations

import argparse
import hashlib
import importlib.metadata
import json
import os
from pathlib import Path
import shutil
import tempfile
import time
from typing import Any

import anyio
from mcp import ClientSession, StdioServerParameters
from mcp.client.stdio import stdio_client

ROOT = Path(__file__).resolve().parents[1]
CAMERA = ROOT / "assets/guide/provenance/examples/06-camera-exif.jpg"
SDK_VERSION = "1.30.0"
PROTOCOL = "2025-11-25"
FILE_COUNT = 1200
PARTITION_SIZE = 100
TIMEOUT_SECONDS = 240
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


def structured(result: Any, label: str) -> dict[str, Any]:
    check(result.isError is not True, f"{label}: tool succeeds")
    content = result.structuredContent
    check(isinstance(content, dict), f"{label}: structured content is present")
    return content


def inventory(folder: Path) -> dict[str, str]:
    return {path.name: sha256(path) for path in folder.iterdir() if path.is_file()}


async def run(binary: Path, expected: str | None, published_root: bool, work: Path) -> dict[str, Any]:
    folder = work / "Photos"
    folder.mkdir()
    home = work / "home"
    home.mkdir()
    temporary_source = work / "source.jpg"
    shutil.copyfile(CAMERA, temporary_source)
    for index in range(FILE_COUNT):
        destination = folder / f"bulk-{index:04d}.jpg"
        try:
            os.link(temporary_source, destination)
        except OSError:
            shutil.copyfile(temporary_source, destination)
    before = inventory(folder)
    check(len(before) == FILE_COUNT, f"created {FILE_COUNT} synthetic directory entries")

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
        args=["mcp-stdio", "--root", str(folder)],
        env=env,
        cwd=str(ROOT),
    )
    timings: dict[str, float] = {}
    with anyio.fail_after(TIMEOUT_SECONDS):
        async with stdio_client(parameters) as (read, write):
            async with ClientSession(read, write) as session:
                initialized = await session.initialize()
                check(initialized.protocolVersion == PROTOCOL, f"negotiates {PROTOCOL}")
                check(initialized.serverInfo.name == "assetvault", "identifies AssetVault")
                if expected is not None:
                    check(initialized.serverInfo.version == expected, f"observes version {expected}")
                sources = structured(await session.call_tool("list_sources", {}), "sources")
                check(sources["mutations_enabled"] is False, "large-library rehearsal is read-only")
                source = sources["sources"][0]
                if published_root:
                    check(
                        Path(source["root"]).resolve() == folder.resolve(),
                        "published root matches the allowlist canonically",
                    )
                else:
                    check("root" not in source, "current development omits absolute root")
                    serialized = json.dumps(sources)
                    check(
                        str(folder) not in serialized and str(folder.resolve()) not in serialized,
                        "source response has no absolute path or symlink spelling",
                    )
                source_id = source["id"]

                started = time.monotonic()
                initial = structured(
                    await session.call_tool(
                        "search_assets", {"source_id": source_id, "limit": PARTITION_SIZE}
                    ),
                    "initial bounded search",
                )
                timings["initial_search_seconds"] = time.monotonic() - started
                check(initial["total"] == FILE_COUNT, "initial search preserves the full total")
                check(initial["count"] == PARTITION_SIZE, "initial search honors the 100-item limit")
                check(initial["truncated"] is True, "initial search reports truncation")
                serialized = json.dumps(initial)
                check(
                    str(folder) not in serialized and str(folder.resolve()) not in serialized,
                    "asset results contain no absolute root or symlink spelling",
                )

                started = time.monotonic()
                items: list[dict[str, Any]] = []
                for partition in range(FILE_COUNT // PARTITION_SIZE):
                    query = f"bulk-{partition:02d}"
                    result = structured(
                        await session.call_tool(
                            "search_assets",
                            {"source_id": source_id, "query": query, "limit": PARTITION_SIZE},
                        ),
                        f"partition {query}",
                    )
                    check(result["total"] == PARTITION_SIZE, f"{query}: complete partition total")
                    check(result["count"] == PARTITION_SIZE, f"{query}: complete partition returned")
                    check(result["truncated"] is False, f"{query}: no truncation")
                    items.extend(result["items"])
                timings["partition_searches_seconds"] = time.monotonic() - started
                check(len(items) == FILE_COUNT, "partition queries cover every synthetic image")
                check(len({item["id"] for item in items}) == FILE_COUNT, "all 1,200 opaque IDs are unique")
                check(len({item["name"] for item in items}) == FILE_COUNT, "all 1,200 names are unique")

                exact = structured(
                    await session.call_tool(
                        "search_assets",
                        {"source_id": source_id, "query": "bulk-0750.jpg", "limit": 100},
                    ),
                    "exact search",
                )
                check(exact["total"] == 1 and exact["count"] == 1, "exact filename search returns one item")
                check(exact["items"][0]["name"] == "bulk-0750.jpg", "exact search returns the requested name")

                by_name = {item["name"]: item for item in items}
                selected = [by_name[f"bulk-{index:04d}.jpg"] for index in (0, 1, 50, 100, 300, 600, 900, 1199)]
                concurrent: dict[str, Any] = {}

                async def metadata(item: dict[str, Any]) -> None:
                    name = item["name"]
                    concurrent[name] = await session.call_tool(
                        "get_asset_metadata", {"source_id": source_id, "asset_id": item["id"]}
                    )

                started = time.monotonic()
                async with anyio.create_task_group() as tasks:
                    for item in selected:
                        tasks.start_soon(metadata, item)
                timings["concurrent_metadata_seconds"] = time.monotonic() - started
                check(len(concurrent) == len(selected), "all concurrent metadata calls complete")
                for name, result in concurrent.items():
                    content = structured(result, f"metadata {name}")
                    check(content["metadata"]["camera"] == "Sample Camera X1", f"{name}: real EXIF returned")
                    check(content["asset"]["size"] == CAMERA.stat().st_size, f"{name}: correct original size")

    after = inventory(folder)
    check(before == after, "all original names and bytes are unchanged; no sidecars appear")
    check(not list(home.rglob("inspector.json")), "read-only rehearsal writes no preferences")
    check(sha256(CAMERA) == sha256(temporary_source), "checked-in synthetic JPEG remains unchanged")
    return {"timings": timings, "partition_queries": FILE_COUNT // PARTITION_SIZE}


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", type=Path, default=ROOT / "target/debug/assetvault")
    parser.add_argument("--evidence", type=Path, default=Path("/tmp/assetvault-mcp-large-library.json"))
    parser.add_argument("--expect-version")
    parser.add_argument("--published-0_6-root", action="store_true")
    args = parser.parse_args()
    installed = importlib.metadata.version("mcp")
    check(installed == SDK_VERSION, f"official Python MCP SDK is pinned to {SDK_VERSION}")
    binary = args.binary.resolve()
    check(binary.is_file(), f"binary exists: {binary}")
    check(CAMERA.is_file(), "synthetic JPEG exists")
    camera_hash = sha256(CAMERA)
    with tempfile.TemporaryDirectory(prefix="assetvault-large-mcp-") as temporary:
        outcome = anyio.run(run, binary, args.expect_version, args.published_0_6_root, Path(temporary))
    check(sha256(CAMERA) == camera_hash, "checked-in synthetic JPEG hash is unchanged")
    evidence = {
        "protocol": PROTOCOL,
        "client": f"official Python MCP SDK {installed}",
        "expected_version": args.expect_version,
        "source_root_field": "required-published-0.6.0" if args.published_0_6_root else "omitted-current-development",
        "binary": str(binary),
        "binary_sha256": sha256(binary),
        "synthetic_jpeg_sha256": camera_hash,
        "file_count": FILE_COUNT,
        "unique_asset_ids": FILE_COUNT,
        "original_names_and_bytes_unchanged": True,
        "timeout_seconds": TIMEOUT_SECONDS,
        "performance_slo": False,
        **outcome,
    }
    evidence["assertions"] = checks
    args.evidence.write_text(json.dumps(evidence, indent=2, sort_keys=True) + "\n")
    print(f"PASS {checks} assertions; evidence: {args.evidence}", flush=True)


if __name__ == "__main__":
    main()
