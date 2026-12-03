# Local agent access

Nook has an opt-in command interface for scripted checks and compatible MCP clients. CLI and MCP use the same command router as Nook's navigation; UI inspection reads Rune's actual rendered element metadata.

This is a first automation surface. It exposes inspection and a small set of navigation actions. It does **not** make every button executable by an assistant.

## Enable it

1. Open the current Nook source build.
2. Click **Agent access** in the top bar, then **Enable access**.
3. Optionally allow **Notes access** for note search and visible note text.

Access is off by default and resets when Nook exits. Closing the panel with **Done** keeps access enabled; the top bar shows **Agent access · On**. **Disable access** disconnects the bridge and revokes Notes permission. The panel's buttons cannot be activated through the command interface.

The GUI must remain running. Start CLI/MCP processes as the same Windows account and with the same `LOCALAPPDATA` as the GUI. Only one enabled Nook window per profile is supported.

## CLI

Use the executable from your current build or installation. PowerShell examples assume it is named `Nook.exe` in the working directory. Piping output makes PowerShell wait for the Windows GUI executable.

```powershell
.\Nook.exe status --json | ConvertFrom-Json
.\Nook.exe ui inspect --json | ConvertFrom-Json
.\Nook.exe ui activate nav-files | ConvertFrom-Json
.\Nook.exe navigate processes | ConvertFrom-Json
.\Nook.exe processes list --sort memory --limit 10 | ConvertFrom-Json
.\Nook.exe notes search "project" --limit 10 | ConvertFrom-Json
```

CLI output is one JSON object: `{ "ok": true, "result": ... }` or `{ "ok": false, "error": "..." }`. Exit status is 0 for success and 1 for a command error. Run `Nook.exe help` for usage. The optional trailing `--json` is accepted for consistency; these commands always return JSON.

| Command | Behavior |
| --- | --- |
| `status` | Enabled scopes, current section, and Notes permission |
| `ui inspect` | Keyed controls, stable IDs, text/labels, geometry, focus, visibility, and motion |
| `navigate SECTION` | Normal sidebar navigation and section loading |
| `ui activate ID` | Allowlisted sidebar navigation and Drivers category/back/change views |
| `processes list` | Cached process names, identity, CPU percentage, memory bytes, and protection status |
| `notes search QUERY` | Non-trashed note titles, short snippets, IDs, and revisions; separate permission required |

Sections: `drivers`, `processes`, `storage`, `files`, `downloads`, `apps`, `control`, `clipboard`, `discover`, `notes`, `workspaces`, `excalidraw`, `pocket`. `transfers` is available only when the app has transfers to review. Process sorting accepts `memory`, `cpu`, or `name`, with 1–100 results. Notes accepts up to 256 UTF-8 bytes of query text and 1–20 results. Excalidraw contents are redacted; its embedded browser controls are not part of the initial action allowlist.

Navigation uses Nook's existing lifecycle: sections load normally, monitoring starts/stops normally, and leaving Notes flushes pending edits as it does through the sidebar. Discover may fetch GitHub. Navigation does not enable Clipboard capture or start the Pocket server.

Process reads do not create a second monitor. Navigate to Processes for fresh samples; `ready: false` means no sample exists yet. A cached sample may be stale while that section is hidden. Notes can similarly report `ready: false` while loading.

## MCP

The same executable provides a **stdio MCP server**, negotiating protocol **2025-11-25**. It does not open another GUI in `mcp` mode. There is no Rust, Python, Node, API key, or cloud service required at runtime.

In a client that supports local stdio MCP servers, add an entry like this to that client's MCP configuration:

```json
{
  "mcpServers": {
    "nook": {
      "command": "C:\\Users\\YOUR_NAME\\AppData\\Local\\Nook\\Nook.exe",
      "args": ["mcp"]
    }
  }
}
```

Replace the example with the **absolute path** to your current Nook executable. Portable builds work too. Configuration locations and local MCP support depend on the assistant/client; this does not automatically add tools to every ChatGPT or Claude app. Keep the GUI open with Agent access enabled.

Tools: `nook_status`, `nook_ui_inspect`, `nook_navigate`, `nook_ui_activate`, `nook_processes_list`, `nook_notes_search`. Each has a bounded input schema. Successful calls include both text JSON and `structuredContent`; permission/availability failures return `isError: true`. The server advertises tools even while GUI access is off, so clients can connect and receive a useful enable-access error.

## Inspection and QA

After navigation, inspect again. `ready` means the current page root exists in the last presented frame; individual controls can still be `moving`. Check `visible_rect`, `inert`, `text_cut`, and `agent_activatable`. Only controls marked activatable are candidates for the supported action allowlist. Inspection can be truncated; it is not an exhaustive dump of offscreen/virtualized content.

Inspection exposes keyed controls, not every decorative text node. It helps test routes, labels, placement, clipping, and state. Pixel-level appearance, graphics rendering, real device behavior, and unsupported actions still need the appropriate UI/native tests.

Run the regular suite:

```powershell
cargo test --locked
```

To test the executable's real stdout/stdin, authentication, navigation, rendered control tree, process reads, Notes permission/revocation, and disabled access against an isolated Rune fixture:

```powershell
# First build a local development executable; this is not a release build.
cargo rustc --locked --bin driver-doc -- -o artifacts/nook-agent.exe
$env:NOOK_AUTOMATION_EXE = (Resolve-Path artifacts/nook-agent.exe).Path
cargo test --locked automation::tests::executable_cli_and_mcp_roundtrip -- --ignored --exact --nocapture
```

That optional test uses Python's standard library and a temporary profile containing synthetic data. It does not enable access in your running Nook or operate on your files. The Windows workflow runs it against the packaged executable before producing installers.

## Permissions and resource use

- The authenticated bridge binds only to an ephemeral `127.0.0.1` port. It is local IPC, not an HTTP or LAN MCP endpoint.
- Discovery credentials are random, rotated on enable, and stored encrypted with Windows DPAPI at `%LOCALAPPDATA%\DriverDoc\agent-endpoint.dpapi`. They are never passed on the command line. A crashed window may leave stale metadata; re-enable access to replace it.
- Permission applies to software running as your Windows account, **not** to an individual assistant. An MCP client's own tool approval settings still apply.
- Clipboard and Pocket UI content is redacted. Notes and Workspaces UI text is redacted until Notes permission is allowed, because a workspace can contain note titles. Other visible UI metadata, such as filenames, is in scope when access is enabled. Agents can navigate to Workspaces but cannot create, edit, remove, or launch a setup.
- No file mutation, uninstall, End Task, clipboard-content, or system-setting tools are exposed. Unsupported control IDs are rejected. Existing GUI confirmation flows remain in place.
- Input and bridge responses are bounded to 64 KiB, with bounded results and request deadlines. MCP output includes both text and structured JSON, so its response can be larger. Timed-out queued commands are discarded before execution.
- With access off, no automation listener or worker runs. With access on, one worker blocks waiting for requests and wakes Rune when work arrives. The MCP client process is additional while connected; this feature has not been assigned a measured RAM/CPU claim.

Protocol references: [MCP lifecycle](https://modelcontextprotocol.io/specification/2025-11-25/basic/lifecycle) and [MCP tools](https://modelcontextprotocol.io/specification/2025-11-25/server/tools).
