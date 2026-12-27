#!/usr/bin/env python3
"""Acceptance-test AssetVault with the official Python MCP SDK.

Install the pinned client in a disposable environment before running:
    python3 -m venv /tmp/assetvault-mcp-sdk-venv
    /tmp/assetvault-mcp-sdk-venv/bin/pip install mcp==1.30.0

Only synthetic project images and a disposable copy of the public test vault are
used. Passwords are supplied only through the SDK elicitation callback, never in
tool arguments, command-line arguments, or evidence.
"""

from __future__ import annotations

import argparse
from contextlib import AsyncExitStack
import hashlib
import importlib.metadata
import json
import os
from pathlib import Path
import shutil
import tempfile
from typing import Any, TextIO

import anyio
from mcp import ClientSession, Implementation, StdioServerParameters
from mcp.client.stdio import stdio_client
from mcp.types import CallToolResult, ElicitResult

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
READ_ONLY = {"list_sources", "search_assets", "get_asset_metadata", "list_people"}
PROTOCOL = "2025-11-25"
SDK_VERSION = "1.30.0"

checks = 0
operations: list[dict[str, Any]] = []
elicitation_actions: list[str] = []


def redact(value: Any) -> Any:
    if isinstance(value, dict):
        return {key: redact(item) for key, item in value.items()}
    if isinstance(value, list):
        return [redact(item) for item in value]
    if isinstance(value, str):
        for secret in SECRETS:
            value = value.replace(secret, "<redacted>")
    return value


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


def structured(result: CallToolResult, label: str) -> dict[str, Any]:
    check(result.isError is not True, f"{label}: tool succeeds")
    content = result.structuredContent
    check(isinstance(content, dict), f"{label}: structured content is an object")
    return content


def tool_error(result: CallToolResult, label: str) -> dict[str, Any]:
    check(result.isError is True, f"{label}: tool reports the expected error")
    content = result.structuredContent
    check(isinstance(content, dict) and bool(content.get("error")), f"{label}: structured error is visible")
    return content


def source(sources: dict[str, Any], kind: str) -> dict[str, Any]:
    return next(item for item in sources["sources"] if item["kind"] == kind)


def asset(items: dict[str, Any], name: str) -> dict[str, Any]:
    return next(item for item in items["items"] if item["name"] == name)


class Client:
    def __init__(self, binary: Path, home: Path, roots: list[Path], mutations: bool, errlog: TextIO):
        arguments = ["mcp-stdio"]
        for root in roots:
            arguments.extend(["--root", str(root)])
        if mutations:
            arguments.append("--allow-mutations")
        env = os.environ.copy()
        env.update(
            {
                "HOME": str(home),
                "XDG_CONFIG_HOME": str(home / ".config"),
                "XDG_DATA_HOME": str(home / "data"),
                "XDG_CACHE_HOME": str(home / "cache"),
            }
        )
        self.parameters = StdioServerParameters(
            command=str(binary), args=arguments, env=env, cwd=str(ROOT)
        )
        self.errlog = errlog
        self.stack: AsyncExitStack | None = None
        self.session: ClientSession | None = None
        self.password = VAULT_PASSWORD
        self.action = "accept"

    async def __aenter__(self) -> "Client":
        self.stack = AsyncExitStack()
        read, write = await self.stack.enter_async_context(
            stdio_client(self.parameters, errlog=self.errlog)
        )
        self.session = await self.stack.enter_async_context(
            ClientSession(
                read,
                write,
                elicitation_callback=self.elicit,
                client_info=Implementation(
                    name="assetvault-official-python-sdk-test", version="1.0"
                ),
            )
        )
        return self

    async def __aexit__(self, exc_type: Any, exc: Any, traceback: Any) -> None:
        assert self.stack is not None
        await self.stack.aclose()

    async def elicit(self, context: Any, params: Any) -> ElicitResult:
        del context
        elicitation_actions.append(self.action)
        check(params.mode == "form", "elicitation uses form mode")
        schema = params.requestedSchema
        check(schema.get("type") == "object", "elicitation schema is an object")
        check(
            schema.get("properties", {}).get("password", {}).get("type") == "string",
            "elicitation requests a string password",
        )
        check(
            "password" in schema.get("required", []),
            "elicitation marks the password as required",
        )
        check(all(secret not in params.message for secret in SECRETS), "elicitation message contains no password")
        content = {"password": self.password} if self.action == "accept" else None
        return ElicitResult(action=self.action, content=content)

    async def initialize(self, expected_version: str | None) -> None:
        assert self.session is not None
        initialized = await self.session.initialize()
        check(initialized.protocolVersion == PROTOCOL, f"official SDK negotiates {PROTOCOL}")
        check(initialized.serverInfo.name == "assetvault", "official SDK identifies AssetVault")
        if expected_version is not None:
            check(
                initialized.serverInfo.version == expected_version,
                f"official SDK observes version {expected_version}",
            )
        tools = await self.session.list_tools()
        check({tool.name for tool in tools.tools} == TOOLS, "official SDK discovers exactly eight tools")
        for tool in tools.tools:
            annotations = tool.annotations
            check(annotations is not None, f"{tool.name}: annotations are present")
            assert annotations is not None
            check(
                annotations.readOnlyHint == (tool.name in READ_ONLY),
                f"{tool.name}: read-only annotation is correct",
            )
            check(annotations.openWorldHint is False, f"{tool.name}: open-world hint is false")
            check(annotations.destructiveHint is False, f"{tool.name}: destructive hint is false")

    async def call(self, name: str, arguments: dict[str, Any]) -> CallToolResult:
        assert self.session is not None
        operations.append({"tool": name, "arguments": redact(arguments)})
        return await self.session.call_tool(name, arguments)


async def run_read_only(
    binary: Path,
    home: Path,
    folder: Path,
    vault: Path,
    errlog: TextIO,
    expected: str | None,
    published_root: bool,
) -> None:
    with anyio.fail_after(120):
        async with Client(binary, home, [folder, vault], False, errlog) as client:
            await client.initialize(expected)
            sources = structured(await client.call("list_sources", {}), "read-only sources")
            check(sources["mutations_enabled"] is False, "mutations default to disabled")
            check(sources["hidden_items_included"] is False, "hidden inclusion is explicitly false")
            if published_root:
                check(
                    all(isinstance(item.get("root"), str) and item["root"] for item in sources["sources"]),
                    "published 0.6.0 source listing includes root fields",
                )
                check(
                    {str(Path(item["root"]).resolve()) for item in sources["sources"]}
                    == {str(folder.resolve()), str(vault.resolve())},
                    "published 0.6.0 root fields match the explicit allowlist canonically",
                )
            else:
                check(all("root" not in item for item in sources["sources"]), "source listing omits root fields")
                serialized = json.dumps(sources)
                check(
                    all(
                        spelling not in serialized
                        for path in (folder, vault)
                        for spelling in (str(path), str(path.resolve()))
                    ),
                    "source listing discloses no absolute paths or symlink spellings",
                )
            folder_source = source(sources, "folder")
            vault_source = source(sources, "vault")
            check(vault_source["status"] == "locked", "vault starts locked")

            all_items = structured(
                await client.call("search_assets", {"source_id": folder_source["id"], "limit": 100}),
                "folder search",
            )
            check(all_items["total"] == 2, "folder search returns two visible images")
            check(
                all(item["name"] not in {".hidden.jpg", "link.jpg"} for item in all_items["items"]),
                "dotfiles and symlinks are excluded",
            )
            limited = structured(
                await client.call("search_assets", {"source_id": folder_source["id"], "limit": 1}),
                "limited search",
            )
            check(limited["total"] == 2 and limited["count"] == 1, "search limit preserves total")
            check(limited["truncated"] is True, "search reports truncation")
            ada = asset(all_items, "ada.jpg")
            metadata = structured(
                await client.call(
                    "get_asset_metadata", {"source_id": folder_source["id"], "asset_id": ada["id"]}
                ),
                "folder metadata",
            )
            check(metadata["metadata"]["camera"] == "Sample Camera X1", "real EXIF camera returned")
            check(metadata["asset"]["caption"] == "Keep this caption", "folder caption returned")
            people = structured(
                await client.call("list_people", {"source_id": folder_source["id"]}), "folder People"
            )
            check(people["people"] == [], "empty folder People index is truthful")

            tool_error(
                await client.call(
                    "set_favorite",
                    {"source_id": folder_source["id"], "asset_id": ada["id"], "favorite": True},
                ),
                "read-only favorite",
            )
            tool_error(
                await client.call(
                    "set_keywords",
                    {"source_id": folder_source["id"], "asset_id": ada["id"], "keywords": ["tag"]},
                ),
                "read-only keywords",
            )
            tool_error(
                await client.call("unlock_vault", {"source_id": vault_source["id"]}),
                "read-only unlock",
            )
            check(elicitation_actions == [], "disabled unlock does not elicit a password")
            tool_error(
                await client.call("search_assets", {"source_id": vault_source["id"]}),
                "locked vault search",
            )
            tool_error(
                await client.call("search_assets", {"source_id": folder_source["id"], "limit": 0}),
                "invalid search limit",
            )
            tool_error(
                await client.call(
                    "get_asset_metadata", {"source_id": folder_source["id"], "asset_id": "unknown"}
                ),
                "unknown asset",
            )
            assert client.session is not None
            await client.session.send_ping()
            check(True, "official SDK ping succeeds")


async def run_mutations(binary: Path, home: Path, folder: Path, vault: Path, errlog: TextIO, expected: str | None) -> None:
    with anyio.fail_after(180):
        async with Client(binary, home, [folder, vault], True, errlog) as client:
            await client.initialize(expected)
            sources = structured(await client.call("list_sources", {}), "mutation sources")
            check(sources["mutations_enabled"] is True, "mutation opt-in is visible")
            folder_source = source(sources, "folder")
            vault_source = source(sources, "vault")
            folder_items = structured(
                await client.call("search_assets", {"source_id": folder_source["id"]}), "mutation folder search"
            )
            ada = asset(folder_items, "ada.jpg")

            structured(
                await client.call(
                    "set_favorite",
                    {"source_id": folder_source["id"], "asset_id": ada["id"], "favorite": True},
                ),
                "folder favorite",
            )
            favorites = structured(
                await client.call(
                    "search_assets", {"source_id": folder_source["id"], "favorites_only": True}
                ),
                "favorite search",
            )
            check(favorites["total"] == 1, "folder favorite persists in search")
            structured(
                await client.call(
                    "set_favorite",
                    {"source_id": folder_source["id"], "asset_id": ada["id"], "favorite": False},
                ),
                "folder unfavorite",
            )
            favorites = structured(
                await client.call(
                    "search_assets", {"source_id": folder_source["id"], "favorites_only": True}
                ),
                "unfavorite search",
            )
            check(favorites["total"] == 0, "folder unfavorite persists")

            structured(
                await client.call(
                    "set_keywords",
                    {"source_id": folder_source["id"], "asset_id": ada["id"], "keywords": ["new", "tags"]},
                ),
                "folder keywords",
            )
            metadata = structured(
                await client.call(
                    "get_asset_metadata", {"source_id": folder_source["id"], "asset_id": ada["id"]}
                ),
                "updated folder metadata",
            )
            check(metadata["asset"]["keywords"] == ["new", "tags"], "folder keywords updated")
            check(metadata["asset"]["caption"] == "Keep this caption", "keyword edit preserves caption")
            found = structured(
                await client.call("search_assets", {"source_id": folder_source["id"], "query": "TAGS"}),
                "keyword search",
            )
            check(found["total"] == 1, "keyword search is case-insensitive")
            tool_error(
                await client.call(
                    "set_keywords",
                    {
                        "source_id": folder_source["id"],
                        "asset_id": ada["id"],
                        "keywords": ["assetvault:hidden"],
                    },
                ),
                "internal keyword rejection",
            )

            client.password = WRONG_PASSWORD
            tool_error(await client.call("unlock_vault", {"source_id": vault_source["id"]}), "wrong password")
            locked = structured(await client.call("list_sources", {}), "wrong-password sources")
            check(source(locked, "vault")["status"] == "locked", "wrong password leaves vault locked")
            client.action = "cancel"
            client.password = VAULT_PASSWORD
            tool_error(await client.call("unlock_vault", {"source_id": vault_source["id"]}), "cancel elicitation")
            client.action = "decline"
            tool_error(await client.call("unlock_vault", {"source_id": vault_source["id"]}), "decline elicitation")
            client.action = "accept"
            unlocked = structured(
                await client.call("unlock_vault", {"source_id": vault_source["id"]}), "correct password"
            )
            check(unlocked["status"] == "unlocked", "correct elicited password unlocks vault")
            check(all(secret not in json.dumps(unlocked) for secret in SECRETS), "unlock result contains no password")
            check(
                elicitation_actions[-4:] == ["accept", "cancel", "decline", "accept"],
                "wrong-password, cancel, decline, and accept elicitations all arrive",
            )

            vault_items = structured(
                await client.call("search_assets", {"source_id": vault_source["id"]}), "vault search"
            )
            check(vault_items["total"] == 1, "hidden vault item is excluded")
            vault_ada = asset(vault_items, "ada.jpg")
            metadata = structured(
                await client.call(
                    "get_asset_metadata", {"source_id": vault_source["id"], "asset_id": vault_ada["id"]}
                ),
                "vault metadata",
            )
            check(metadata["metadata"]["camera"] == "Sample Camera X1", "decrypted vault EXIF returned")
            check(metadata["asset"]["caption"] == "Existing", "vault caption returned")
            people = structured(
                await client.call("list_people", {"source_id": vault_source["id"]}), "vault People"
            )
            check(people["people"][0]["name"] == "Ada", "encrypted People index returned")
            check(people["people"][0]["face_count"] == 1, "hidden vault face is excluded")

            structured(
                await client.call(
                    "set_favorite",
                    {"source_id": vault_source["id"], "asset_id": vault_ada["id"], "favorite": True},
                ),
                "vault favorite",
            )
            structured(
                await client.call(
                    "set_keywords",
                    {
                        "source_id": vault_source["id"],
                        "asset_id": vault_ada["id"],
                        "keywords": ["vault", "tags"],
                    },
                ),
                "vault keywords",
            )
            metadata = structured(
                await client.call(
                    "get_asset_metadata", {"source_id": vault_source["id"], "asset_id": vault_ada["id"]}
                ),
                "updated vault metadata",
            )
            check(metadata["asset"]["favorite"] is True, "vault favorite updated")
            check(metadata["asset"]["keywords"] == ["tags", "vault"], "vault keywords sorted")
            check(metadata["asset"]["caption"] == "Existing", "vault keyword edit preserves caption")

            locked_result = structured(
                await client.call("lock_vault", {"source_id": vault_source["id"]}), "vault lock"
            )
            check(locked_result["status"] == "locked", "lock_vault clears session")
            tool_error(
                await client.call("search_assets", {"source_id": vault_source["id"]}), "locked vault after lock"
            )
            structured(await client.call("unlock_vault", {"source_id": vault_source["id"]}), "vault reopen")
            metadata = structured(
                await client.call(
                    "get_asset_metadata", {"source_id": vault_source["id"], "asset_id": vault_ada["id"]}
                ),
                "reopened vault metadata",
            )
            check(metadata["asset"]["favorite"] is True, "vault favorite survives lock and reopen")
            check(metadata["asset"]["keywords"] == ["tags", "vault"], "vault keywords survive lock and reopen")
            check(metadata["asset"]["caption"] == "Existing", "vault caption survives lock and reopen")
            structured(await client.call("lock_vault", {"source_id": vault_source["id"]}), "final vault lock")

            structured(
                await client.call(
                    "set_keywords",
                    {"source_id": folder_source["id"], "asset_id": ada["id"], "keywords": []},
                ),
                "clear folder keywords",
            )
            metadata = structured(
                await client.call(
                    "get_asset_metadata", {"source_id": folder_source["id"], "asset_id": ada["id"]}
                ),
                "cleared folder metadata",
            )
            check(metadata["asset"]["keywords"] == [], "keyword clearing works")
            check(metadata["asset"]["caption"] == "Keep this caption", "clearing preserves caption")

            concurrent: dict[str, CallToolResult] = {}

            async def invoke(key: str, name: str, arguments: dict[str, Any]) -> None:
                concurrent[key] = await client.call(name, arguments)

            async with anyio.create_task_group() as tasks:
                tasks.start_soon(invoke, "sources", "list_sources", {})
                tasks.start_soon(
                    invoke, "search", "search_assets", {"source_id": folder_source["id"], "limit": 1}
                )
            check("sources" in structured(concurrent["sources"], "concurrent sources"), "concurrent list_sources completes")
            check(
                structured(concurrent["search"], "concurrent search")["count"] == 1,
                "concurrent search completes",
            )

            unknown = await client.call("not_a_tool", {})
            check(unknown.isError is True, "unknown tool returns a tool error")
            check(
                any("Unknown tool" in getattr(item, "text", "") for item in unknown.content),
                "unknown tool error is visible through the SDK",
            )


async def run_reconnect(binary: Path, home: Path, folder: Path, vault: Path, errlog: TextIO, expected: str | None) -> None:
    """A fresh SDK session proves clean disconnect released the vault writer."""
    with anyio.fail_after(120):
        async with Client(binary, home, [folder, vault], True, errlog) as client:
            await client.initialize(expected)
            sources = structured(await client.call("list_sources", {}), "reconnect sources")
            vault_source = source(sources, "vault")
            check(vault_source["status"] == "locked", "fresh session starts with a locked vault")
            structured(await client.call("unlock_vault", {"source_id": vault_source["id"]}), "reconnect unlock")
            items = structured(
                await client.call("search_assets", {"source_id": vault_source["id"]}), "reconnect search"
            )
            ada = asset(items, "ada.jpg")
            metadata = structured(
                await client.call(
                    "get_asset_metadata", {"source_id": vault_source["id"], "asset_id": ada["id"]}
                ),
                "reconnect metadata",
            )
            check(metadata["asset"]["favorite"] is True, "encrypted favorite survives SDK reconnect")
            check(metadata["asset"]["keywords"] == ["tags", "vault"], "encrypted keywords survive SDK reconnect")
            structured(await client.call("lock_vault", {"source_id": vault_source["id"]}), "reconnect lock")


async def async_main(args: argparse.Namespace, binary: Path, fixture: Path, work: Path) -> None:
    folder = work / "Photos"
    folder.mkdir()
    home = work / "home"
    home.mkdir()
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

    with (work / "server.log").open("a+") as errlog:
        await run_read_only(
            binary, home, folder, vault, errlog, args.expect_version, args.published_0_6_root
        )
        await run_mutations(binary, home, folder, vault, errlog, args.expect_version)
        await run_reconnect(binary, home, folder, vault, errlog, args.expect_version)
        errlog.flush()
        errlog.seek(0)
        log = errlog.read()
    check(all(secret not in log for secret in SECRETS), "SDK/server log contains no password values")
    check(
        all(
            set(operation["arguments"]) == {"source_id"}
            for operation in operations
            if operation["tool"] == "unlock_vault"
        ),
        "passwords never appear in unlock tool arguments",
    )
    check(
        original_hashes == {path.name: sha256(path) for path in (folder / "ada.jpg", folder / "other.jpg")},
        "original folder image bytes remain unchanged",
    )


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", type=Path, default=ROOT / "target/debug/assetvault")
    parser.add_argument("--fixture", type=Path, default=ROOT / "tests/fixtures/mcp/demo.pvlib")
    parser.add_argument("--evidence", type=Path, default=Path("/tmp/assetvault-official-mcp-client-evidence.json"))
    parser.add_argument("--expect-version")
    parser.add_argument(
        "--published-0_6-root",
        action="store_true",
        help="require the absolute root field returned by published 0.6.0 instead of current-development omission",
    )
    args = parser.parse_args()
    installed = importlib.metadata.version("mcp")
    check(installed == SDK_VERSION, f"official Python MCP SDK is pinned to {SDK_VERSION}")
    binary = args.binary.resolve()
    fixture = args.fixture.resolve()
    check(binary.is_file(), f"binary exists: {binary}")
    check(fixture.is_file(), f"synthetic vault exists: {fixture}")
    fixture_hash = sha256(fixture)

    with tempfile.TemporaryDirectory(prefix="assetvault-official-mcp-") as temporary:
        anyio.run(async_main, args, binary, fixture, Path(temporary))

    check(sha256(fixture) == fixture_hash, "checked-in vault fixture was not mutated")
    evidence = {
        "protocol": PROTOCOL,
        "client": f"official Python MCP SDK {installed}",
        "expected_version": args.expect_version,
        "source_root_field": "required-published-0.6.0" if args.published_0_6_root else "omitted-current-development",
        "binary": str(binary),
        "binary_sha256": sha256(binary),
        "fixture_sha256": fixture_hash,
        "elicitation_actions": elicitation_actions,
        "operations": operations,
        "clean_reconnect": True,
    }
    rendered = json.dumps(redact(evidence), indent=2, sort_keys=True) + "\n"
    check(all(secret not in rendered for secret in SECRETS), "evidence contains no password values")
    evidence["assertions"] = checks
    rendered = json.dumps(redact(evidence), indent=2, sort_keys=True) + "\n"
    args.evidence.write_text(rendered)
    print(f"PASS {checks} assertions; evidence: {args.evidence}", flush=True)


if __name__ == "__main__":
    main()
