"""Executable-level smoke test, launched by the opt-in Rust fixture test.

Uses a temporary profile supplied by that test, never the user's live Nook.
No Python dependency is needed by Nook itself.
"""
import json
import subprocess
import sys
import time

exe, phase = sys.argv[1:]


def cli(*args, ok=True):
    result = subprocess.run([exe, *args], capture_output=True, text=True,
                            encoding="utf-8", timeout=12, check=False)
    value = json.loads(result.stdout)
    assert value["ok"] == ok, value
    assert result.returncode == (0 if ok else 1), result
    return value.get("result", value)


def inspect(section):
    deadline = time.monotonic() + 3
    while time.monotonic() < deadline:
        value = cli("ui", "inspect")
        if value["ready"] and value["section"] == section:
            return value
        time.sleep(.05)
    raise AssertionError(value)


if phase == "basic":
    assert cli("status")["enabled"]
    cli("navigate", "drivers")
    tree = inspect("drivers")
    assert any(row["id"] == "nav-files" and row["agent_activatable"]
               for row in tree["elements"])
    cli("ui", "activate", "category-Graphics")
    assert any(row["id"] == "category-sheet" for row in inspect("drivers")["elements"])
    cli("ui", "activate", "nav-files")
    inspect("files")
    cli("ui", "activate", "files-delete-confirm", ok=False)
    assert cli("status")["section"] == "files"
    cli("navigate", "processes")
    inspect("processes")
    rows = cli("processes", "list", "--sort", "memory", "--limit", "2")
    assert rows["total"] == 400 and len(rows["processes"]) == 2
    assert rows["processes"][0]["pid"] == 1000
    cli("notes", "search", "orchard", ok=False)
    cli("navigate", "clipboard")
    assert inspect("clipboard")["private_content_redacted"]
    cli("navigate", "workspaces")
    assert inspect("workspaces")["private_content_redacted"]
    cli("ui", "activate", "workspace-run", ok=False)
    messages = [
        {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "protocolVersion": "2025-11-25", "capabilities": {},
            "clientInfo": {"name": "nook-smoke", "version": "1"}}},
        {"jsonrpc": "2.0", "method": "notifications/initialized"},
        {"jsonrpc": "2.0", "id": 2, "method": "tools/list"},
        {"jsonrpc": "2.0", "id": 3, "method": "tools/call",
         "params": {"name": "nook_status", "arguments": {}}},
        {"jsonrpc": "2.0", "id": 4, "method": "tools/call",
         "params": {"name": "nook_navigate", "arguments": {"section": "files"}}},
        {"jsonrpc": "2.0", "id": 5, "method": "tools/call",
         "params": {"name": "nook_ui_inspect", "arguments": {}}},
        {"jsonrpc": "2.0", "id": 6, "method": "tools/call",
         "params": {"name": "nook_notes_search", "arguments": {"query": "orchard"}}},
    ]
    result = subprocess.run([exe, "mcp"], input="".join(json.dumps(m) + "\n" for m in messages),
                            capture_output=True, encoding="utf-8", timeout=20, check=True)
    replies = [json.loads(line) for line in result.stdout.splitlines()]
    assert [r["id"] for r in replies] == [1, 2, 3, 4, 5, 6], replies
    assert replies[0]["result"]["protocolVersion"] == "2025-11-25"
    assert len(replies[1]["result"]["tools"]) == 6
    assert replies[2]["result"]["structuredContent"]["enabled"]
    assert replies[3]["result"]["structuredContent"]["section"] == "files"
    assert replies[4]["result"]["structuredContent"]["section"] == "files"
    assert replies[5]["result"]["isError"]
elif phase == "notes":
    value = cli("notes", "search", "orchard")
    assert value["total"] == 1 and value["notes"][0]["title"] == "Project orchard", value
elif phase == "revoked":
    cli("notes", "search", "orchard", ok=False)
elif phase == "off":
    cli("status", ok=False)
else:
    raise AssertionError(phase)
print("Passed executable automation phase:", phase)
