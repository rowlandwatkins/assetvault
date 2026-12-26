#!/usr/bin/env python3
"""Independent newline-delimited JSON-RPC client for AssetVault MCP.

This deliberately does not use rust-mcp-sdk. It exercises the production binary
through initialize, tools/list, tools/call, ping, concurrent requests, and
server→client elicitation. Only synthetic project fixtures are used.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import select
import shutil
import subprocess
import tempfile
import time
from typing import Any

ROOT = Path(__file__).resolve().parents[1]
CAMERA = ROOT / "assets/guide/provenance/examples/06-camera-exif.jpg"
LONDON = ROOT / "assets/guide/provenance/examples/01-london.jpg"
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
EXPECTED_VERSION: str | None = None

checks = 0
operations: list[dict[str, Any]] = []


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


class Client:
    def __init__(self, binary: Path, home: Path, roots: list[Path], allow_mutations: bool):
        arguments = [str(binary), "mcp-stdio"]
        for root in roots:
            arguments.extend(["--root", str(root)])
        if allow_mutations:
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
        self.process = subprocess.Popen(
            arguments,
            cwd=ROOT,
            env=env,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            bufsize=0,
        )
        self.buffer = b""
        self.next_id = 0
        self.pending: dict[int, dict[str, Any]] = {}
        self.password = "guide"
        self.action = "accept"
        self.elicitations: list[dict[str, Any]] = []
        self.transcript: list[dict[str, Any]] = []
        self.stderr = ""

    def _redacted(self, value: Any) -> Any:
        if isinstance(value, dict):
            return {key: self._redacted(item) for key, item in value.items()}
        if isinstance(value, list):
            return [self._redacted(item) for item in value]
        if isinstance(value, str) and value in {"guide", "wrong"}:
            return "<redacted>"
        return value

    def send(self, message: dict[str, Any]) -> None:
        self.transcript.append({"direction": "send", "message": self._redacted(message)})
        assert self.process.stdin is not None
        self.process.stdin.write(json.dumps(message, separators=(",", ":")).encode() + b"\n")
        self.process.stdin.flush()

    def read(self, timeout: float = 30) -> dict[str, Any]:
        deadline = time.monotonic() + timeout
        while b"\n" not in self.buffer:
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                raise TimeoutError("Timed out waiting for MCP output")
            assert self.process.stdout is not None
            ready, _, _ = select.select([self.process.stdout], [], [], remaining)
            if not ready:
                raise TimeoutError("Timed out waiting for MCP output")
            chunk = os.read(self.process.stdout.fileno(), 65536)
            if not chunk:
                raise EOFError(f"MCP server exited early: {self.process.poll()}")
            self.buffer += chunk
        line, self.buffer = self.buffer.split(b"\n", 1)
        message = json.loads(line)
        self.transcript.append({"direction": "receive", "message": self._redacted(message)})
        return message

    def send_request(self, method: str, params: dict[str, Any]) -> int:
        self.next_id += 1
        request_id = self.next_id
        self.send(
            {
                "jsonrpc": "2.0",
                "id": request_id,
                "method": method,
                "params": params,
            }
        )
        return request_id

    def wait_for(self, request_id: int, allow_error: bool = False) -> Any:
        if request_id in self.pending:
            return self.pending.pop(request_id)
        while True:
            message = self.read()
            if message.get("method") == "elicitation/create":
                self.handle_elicitation(message)
                continue
            if message.get("id") != request_id:
                if "id" in message:
                    self.pending[message["id"]] = message
                continue
            if "error" in message:
                if allow_error:
                    return message["error"]
                raise AssertionError(f"Unexpected JSON-RPC error: {message['error']}")
            return message.get("result", {})

    def request(self, method: str, params: dict[str, Any], allow_error: bool = False) -> Any:
        return self.wait_for(self.send_request(method, params), allow_error)

    def handle_elicitation(self, message: dict[str, Any]) -> None:
        params = message["params"]
        schema = params["requestedSchema"]
        check(schema["type"] == "object", "elicitation uses a form object")
        check(
            schema["properties"]["password"]["type"] == "string",
            "elicitation requests a string password",
        )
        check(
            "password" in schema.get("required", []),
            "elicitation marks the password as required",
        )
        check("guide" not in params.get("message", ""), "elicitation message contains no password")
        self.elicitations.append(params)
        result: dict[str, Any] = {"action": self.action}
        if self.action == "accept":
            result["content"] = {"password": self.password}
        self.send({"jsonrpc": "2.0", "id": message["id"], "result": result})

    def initialize(self) -> dict[str, Any]:
        result = self.request(
            "initialize",
            {
                "protocolVersion": "2025-11-25",
                "capabilities": {"elicitation": {"form": {}}},
                "clientInfo": {"name": "assetvault-independent-test-client", "version": "1.0"},
            },
        )
        check(result["protocolVersion"] == "2025-11-25", "protocol version negotiated")
        check(result["serverInfo"]["name"] == "assetvault", "AssetVault server identified")
        if EXPECTED_VERSION is not None:
            check(
                result["serverInfo"]["version"] == EXPECTED_VERSION,
                f"server version is {EXPECTED_VERSION}",
            )
        self.send({"jsonrpc": "2.0", "method": "notifications/initialized", "params": {}})
        tools = self.request("tools/list", {})["tools"]
        check({tool["name"] for tool in tools} == TOOLS, "exact eight tools listed")
        for tool in tools:
            expected = tool["name"] in READ_ONLY
            check(
                tool["annotations"]["readOnlyHint"] == expected,
                f"{tool['name']} has correct read-only annotation",
            )
            check(
                tool["annotations"]["openWorldHint"] is False,
                f"{tool['name']} is local-only",
            )
        return result

    def call(self, name: str, arguments: dict[str, Any]) -> dict[str, Any]:
        operations.append({"tool": name, "arguments": self._redacted(arguments)})
        return self.request("tools/call", {"name": name, "arguments": arguments})

    def close(self) -> None:
        if self.process.poll() is None:
            assert self.process.stdin is not None
            self.process.stdin.close()
        self.process.wait(timeout=15)
        assert self.process.stderr is not None
        self.stderr = self.process.stderr.read().decode(errors="replace")
        check(self.process.returncode == 0, "server exits cleanly on stdio EOF")
        check("guide" not in self.stderr, "stderr does not contain the vault password")
        check("wrong" not in self.stderr, "stderr does not contain the wrong password")

    def __enter__(self) -> "Client":
        return self

    def __exit__(self, exc_type: Any, exc: Any, traceback: Any) -> None:
        if self.process.poll() is None:
            self.process.terminate()
            try:
                self.process.wait(timeout=5)
            except subprocess.TimeoutExpired:
                self.process.kill()
                self.process.wait(timeout=5)


def structured(result: dict[str, Any]) -> dict[str, Any]:
    check(result.get("isError") is not True, f"tool succeeds: {result}")
    content = result.get("structuredContent")
    check(isinstance(content, dict), "tool returns structured content")
    return content


def tool_error(result: dict[str, Any]) -> dict[str, Any]:
    check(result.get("isError") is True, f"tool reports expected error: {result}")
    content = result.get("structuredContent")
    check(isinstance(content, dict) and bool(content.get("error")), "error is visible to the client")
    return content


def source(sources: dict[str, Any], kind: str) -> dict[str, Any]:
    return next(item for item in sources["sources"] if item["kind"] == kind)


def asset(items: dict[str, Any], name: str) -> dict[str, Any]:
    return next(item for item in items["items"] if item["name"] == name)


def run_read_only(binary: Path, home: Path, folder: Path, vault: Path) -> None:
    with Client(binary, home, [folder, vault], False) as client:
        client.initialize()
        sources = structured(client.call("list_sources", {}))
        check(sources["mutations_enabled"] is False, "mutations default to disabled")
        check(sources["hidden_items_included"] is False, "hidden inclusion is explicitly false")
        check(
            all("root" not in item for item in sources["sources"]),
            "source listing omits filesystem root fields",
        )
        check(
            str(folder) not in json.dumps(sources) and str(vault) not in json.dumps(sources),
            "source listing discloses no absolute root paths",
        )
        folder_source = source(sources, "folder")
        vault_source = source(sources, "vault")
        check(vault_source["status"] == "locked", "vault starts locked")

        all_items = structured(
            client.call("search_assets", {"source_id": folder_source["id"], "limit": 100})
        )
        check(all_items["total"] == 2, "folder search returns two visible images")
        check(
            all(item["name"] not in {".hidden.jpg", "link.jpg"} for item in all_items["items"]),
            "dotfiles and symlinks are excluded",
        )
        limited = structured(
            client.call("search_assets", {"source_id": folder_source["id"], "limit": 1})
        )
        check(limited["total"] == 2 and limited["count"] == 1, "search limit preserves total")
        check(limited["truncated"] is True, "search reports truncation")
        ada = asset(all_items, "ada.jpg")
        metadata = structured(
            client.call(
                "get_asset_metadata",
                {"source_id": folder_source["id"], "asset_id": ada["id"]},
            )
        )
        check(metadata["metadata"]["camera"] == "Sample Camera X1", "real EXIF camera returned")
        check(metadata["asset"]["caption"] == "Keep this caption", "folder caption returned")
        people = structured(client.call("list_people", {"source_id": folder_source["id"]}))
        check(people["people"] == [], "empty folder People index is truthful")

        tool_error(client.call("set_favorite", {"source_id": folder_source["id"], "asset_id": ada["id"], "favorite": True}))
        tool_error(client.call("set_keywords", {"source_id": folder_source["id"], "asset_id": ada["id"], "keywords": ["tag"]}))
        tool_error(client.call("unlock_vault", {"source_id": vault_source["id"]}))
        check(client.elicitations == [], "disabled unlock does not request a password")
        tool_error(client.call("search_assets", {"source_id": vault_source["id"]}))
        tool_error(client.call("search_assets", {"source_id": folder_source["id"], "limit": 0}))
        tool_error(client.call("get_asset_metadata", {"source_id": folder_source["id"], "asset_id": "unknown"}))
        check(client.request("ping", {}) == {}, "MCP ping succeeds")
        client.close()


def run_mutations(binary: Path, home: Path, folder: Path, vault: Path) -> None:
    with Client(binary, home, [folder, vault], True) as client:
        client.initialize()
        sources = structured(client.call("list_sources", {}))
        check(sources["mutations_enabled"] is True, "mutation opt-in is visible")
        folder_source = source(sources, "folder")
        vault_source = source(sources, "vault")
        folder_items = structured(client.call("search_assets", {"source_id": folder_source["id"]}))
        ada = asset(folder_items, "ada.jpg")

        structured(client.call("set_favorite", {"source_id": folder_source["id"], "asset_id": ada["id"], "favorite": True}))
        favorites = structured(client.call("search_assets", {"source_id": folder_source["id"], "favorites_only": True}))
        check(favorites["total"] == 1, "folder favorite persists in search")
        structured(client.call("set_favorite", {"source_id": folder_source["id"], "asset_id": ada["id"], "favorite": False}))
        check(
            structured(client.call("search_assets", {"source_id": folder_source["id"], "favorites_only": True}))["total"]
            == 0,
            "folder unfavorite persists",
        )

        structured(client.call("set_keywords", {"source_id": folder_source["id"], "asset_id": ada["id"], "keywords": ["new", "tags"]}))
        metadata = structured(client.call("get_asset_metadata", {"source_id": folder_source["id"], "asset_id": ada["id"]}))
        check(metadata["asset"]["keywords"] == ["new", "tags"], "folder keywords updated")
        check(metadata["asset"]["caption"] == "Keep this caption", "keyword edit preserves caption")
        check(
            structured(client.call("search_assets", {"source_id": folder_source["id"], "query": "TAGS"}))["total"]
            == 1,
            "keyword search is case-insensitive",
        )
        tool_error(client.call("set_keywords", {"source_id": folder_source["id"], "asset_id": ada["id"], "keywords": ["assetvault:hidden"]}))

        client.password = "wrong"
        tool_error(client.call("unlock_vault", {"source_id": vault_source["id"]}))
        check(
            source(structured(client.call("list_sources", {})), "vault")["status"] == "locked",
            "wrong password leaves vault locked",
        )
        client.action = "cancel"
        tool_error(client.call("unlock_vault", {"source_id": vault_source["id"]}))
        check(len(client.elicitations) == 2, "wrong-password and cancel both use elicitation")
        client.action = "accept"
        client.password = "guide"
        unlocked = structured(client.call("unlock_vault", {"source_id": vault_source["id"]}))
        check(unlocked["status"] == "unlocked", "correct elicited password unlocks vault")
        check("guide" not in json.dumps(unlocked), "unlock result contains no password")

        vault_items = structured(client.call("search_assets", {"source_id": vault_source["id"]}))
        check(vault_items["total"] == 1, "hidden vault item is excluded")
        vault_ada = asset(vault_items, "ada.jpg")
        metadata = structured(client.call("get_asset_metadata", {"source_id": vault_source["id"], "asset_id": vault_ada["id"]}))
        check(metadata["metadata"]["camera"] == "Sample Camera X1", "decrypted vault EXIF returned")
        check(metadata["asset"]["caption"] == "Existing", "vault caption returned")
        people = structured(client.call("list_people", {"source_id": vault_source["id"]}))
        check(people["people"][0]["name"] == "Ada", "encrypted People index returned")
        check(people["people"][0]["face_count"] == 1, "hidden vault face is excluded")

        structured(client.call("set_favorite", {"source_id": vault_source["id"], "asset_id": vault_ada["id"], "favorite": True}))
        structured(client.call("set_keywords", {"source_id": vault_source["id"], "asset_id": vault_ada["id"], "keywords": ["vault", "tags"]}))
        metadata = structured(client.call("get_asset_metadata", {"source_id": vault_source["id"], "asset_id": vault_ada["id"]}))
        check(metadata["asset"]["favorite"] is True, "vault favorite updated")
        check(metadata["asset"]["keywords"] == ["tags", "vault"], "vault keywords updated in sorted order")
        check(metadata["asset"]["caption"] == "Existing", "vault keyword edit preserves caption")

        locked = structured(client.call("lock_vault", {"source_id": vault_source["id"]}))
        check(locked["status"] == "locked", "lock_vault clears session")
        tool_error(client.call("search_assets", {"source_id": vault_source["id"]}))
        structured(client.call("unlock_vault", {"source_id": vault_source["id"]}))
        metadata = structured(client.call("get_asset_metadata", {"source_id": vault_source["id"], "asset_id": vault_ada["id"]}))
        check(metadata["asset"]["favorite"] is True, "vault favorite survives lock and reopen")
        check(metadata["asset"]["keywords"] == ["tags", "vault"], "vault keywords survive lock and reopen")
        check(metadata["asset"]["caption"] == "Existing", "vault caption survives lock and reopen")
        structured(client.call("lock_vault", {"source_id": vault_source["id"]}))

        structured(client.call("set_keywords", {"source_id": folder_source["id"], "asset_id": ada["id"], "keywords": []}))
        metadata = structured(client.call("get_asset_metadata", {"source_id": folder_source["id"], "asset_id": ada["id"]}))
        check(metadata["asset"]["keywords"] == [], "keyword clearing works")
        check(metadata["asset"]["caption"] == "Keep this caption", "clearing keywords preserves caption")

        first = client.send_request("tools/call", {"name": "list_sources", "arguments": {}})
        second = client.send_request(
            "tools/call",
            {"name": "search_assets", "arguments": {"source_id": folder_source["id"], "limit": 1}},
        )
        first_result = client.wait_for(first)
        second_result = client.wait_for(second)
        check("sources" in structured(first_result), "concurrent list_sources completes")
        check(structured(second_result)["count"] == 1, "concurrent search completes")

        error = client.call("not_a_tool", {})
        check(error.get("isError") is True, "unknown tool returns a tool error")
        check(
            "Unknown tool" in error["content"][0]["text"],
            "unknown tool error is visible to the client",
        )
        client.close()


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", type=Path, default=ROOT / "target/debug/assetvault")
    parser.add_argument("--fixture", type=Path, default=ROOT / "tests/fixtures/mcp/demo.pvlib")
    parser.add_argument("--evidence", type=Path, default=Path("/tmp/assetvault-mcp-client-evidence.json"))
    parser.add_argument("--expect-version")
    args = parser.parse_args()
    global EXPECTED_VERSION
    EXPECTED_VERSION = args.expect_version
    binary = args.binary.resolve()
    fixture = args.fixture.resolve()
    check(binary.is_file(), f"binary exists: {binary}")
    check(fixture.is_file(), f"synthetic vault exists: {fixture}")
    fixture_hash = sha256(fixture)

    with tempfile.TemporaryDirectory(prefix="assetvault-mcp-client-") as temporary:
        work = Path(temporary)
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

        run_read_only(binary, home, folder, vault)
        run_mutations(binary, home, folder, vault)

    check(sha256(fixture) == fixture_hash, "checked-in vault fixture was not mutated")
    evidence = {
        "protocol": "2025-11-25",
        "expected_version": EXPECTED_VERSION,
        "client": "independent Python JSON-RPC (no rust-mcp-sdk)",
        "binary": str(binary),
        "binary_sha256": sha256(binary),
        "fixture_sha256": fixture_hash,
        "assertions": checks,
        "operations": operations,
    }
    args.evidence.write_text(json.dumps(evidence, indent=2) + "\n")
    print(f"PASS {checks} assertions; evidence: {args.evidence}", flush=True)


if __name__ == "__main__":
    main()
