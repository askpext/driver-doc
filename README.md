<div align="center">
  <img src="assets/brand/nook-icon.png" width="88" alt="Nook app icon" />
  <h1>Nook</h1>
  <p><strong>One quiet place for your PC.</strong></p>
  <p>The Windows essentials, brought together.<br />Native Rust. Subtle glass. A little ASCII soul.</p>
  <p><a href="#take-a-look">Explore the app</a> · <a href="#run-nook">Run Nook</a> · <a href="docs/behavior.md">How it works</a></p>
</div>

![Nook — device dashboard with custom ASCII icons and a charcoal city background](docs/screenshots/drivers.jpg)

**Your devices, without the digging.** Six focused categories, searchable driver details, and snapshots to see what changed. The place Nook started; now one part of a much bigger app.

> **Nook v0.2.0** brings the full workspace to Windows 11 x64. [Download the installer](https://github.com/askpext/nook/releases/download/v0.2.0/Nook-windows-x64.msi) or [run the portable EXE](https://github.com/askpext/nook/releases/download/v0.2.0/Nook-windows-x64.exe). No Rust or developer setup required.

## Take a look

Thirteen sections. One slim sidebar. Click any screenshot for a closer look.

<table>
<tr>
<td width="50%" valign="top">
<h3>Processes</h3>
<p>Live CPU and memory, ASCII history charts, and the apps using the most. End eligible tasks with confirmation.</p>
<a href="docs/screenshots/processes.jpg"><img src="docs/screenshots/processes.jpg" alt="Nook Processes: CPU and memory charts with open app cards" /></a>
</td>
<td width="50%" valign="top">
<h3>Storage</h3>
<p>See drive capacity, then scan a folder on demand. Explore the block map, file types, and largest files.</p>
<a href="docs/screenshots/storage.jpg"><img src="docs/screenshots/storage.jpg" alt="Nook Storage: drive overview and folder analysis controls" /></a>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<h3>Files</h3>
<p>Your folders, within reach. Browse, rename, cut, copy, paste, and recycle. Press Space for image, PDF, and text previews.</p>
<a href="docs/screenshots/files.jpg"><img src="docs/screenshots/files.jpg" alt="Nook Files: quick-access folders and local drives" /></a>
</td>
<td width="50%" valign="top">
<h3>Downloads</h3>
<p>A home for direct file links. Queue, pause, and resume, with progress, speed, and time remaining.</p>
<a href="docs/screenshots/downloads.jpg"><img src="docs/screenshots/downloads.jpg" alt="Nook Downloads: direct-link download manager" /></a>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<h3>Apps</h3>
<p>Installed software in a searchable card library. Inspect versions and publishers, then launch the registered uninstaller.</p>
<a href="docs/screenshots/apps.jpg"><img src="docs/screenshots/apps.jpg" alt="Nook Apps: installed desktop and Windows applications" /></a>
</td>
<td width="50%" valign="top">
<h3>Control Center</h3>
<p>Volume, per-app audio, output devices, brightness, playback, Wi-Fi, Bluetooth, and battery. Hardware support varies.</p>
<a href="docs/screenshots/control.jpg"><img src="docs/screenshots/control.jpg" alt="Nook Control Center: sound, display, connectivity, and power" /></a>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<h3>Clipboard</h3>
<p>Opt-in history for text, links, and images. Search recent items, copy plain text, and keep encrypted pins.</p>
<a href="docs/screenshots/clipboard.jpg"><img src="docs/screenshots/clipboard.jpg" alt="Nook Clipboard: local history with capture paused" /></a>
</td>
<td width="50%" valign="top">
<h3>Discover</h3>
<p>Find your next useful tool. GitHub Trending, ranked ASCII cards, language labels, stars, and project links.</p>
<a href="docs/screenshots/discover.jpg"><img src="docs/screenshots/discover.jpg" alt="Nook Discover: GitHub Trending in ASCII project cards" /></a>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<h3>Notes</h3>
<p>Local Markdown with tags, checklists, wiki links, backlinks, focus mode, and revision recovery. Ideas that connect.</p>
<a href="docs/screenshots/notes.jpg"><img src="docs/screenshots/notes.jpg" alt="Nook Notes: demo Markdown notes and a connected writing workspace" /></a>
</td>
<td width="50%" valign="top">
<h3>Pocket</h3>
<p>A phone companion on your Wi-Fi. Pair by QR code, share files and notes, send text, and turn a photo into a PDF.</p>
<a href="docs/screenshots/pocket.jpg"><img src="docs/screenshots/pocket.jpg" alt="Nook Pocket: opt-in phone companion and connection options" /></a>
</td>
</tr>
</table>

Files also includes a **Transfers** view: native copy/move queues, conflict choices, byte progress, speed history, and retryable receipts. It appears in the sidebar when there is work to review.

**Workspaces** brings your setup together: save apps, files, web links, a project folder, and a focus note behind an ASCII card. Open it to launch the external items and prepare Files / Notes inside Nook. Setup editing stays out of the main grid; everything is saved locally, with no background watcher.

Screenshots are captured from the Windows development app; Notes uses demo content. They show real UI, not mockups.

**Excalidraw** adds an offline drawing canvas inside Nook, with local board/library saves and scene/image exports. It loads on demand in Windows WebView2 and releases its controller after saving when you leave. This section uses more memory than the native pages while open. See [canvas behavior and build checks](docs/excalidraw.md).

## Small by design

- Built with **Rust + [Rune](https://github.com/anomalyco/rune)** and native Windows APIs.
- One static ASCII background and **39 custom icons**, compiled into about **60 KB** of tintable SVG masks.
- Workers start when needed; monitoring pauses where supported when you leave its section. No animated wallpaper.
- No account, analytics, or cloud backend. Discover fetches GitHub; Downloads fetches links you add; Pocket is an optional local service.

Resource use depends on the section and workload; there is no single RAM or CPU figure that represents every session.

**Your data stays deliberate.** Clipboard capture and Pocket are off until enabled. Notes are local Markdown. Pocket currently uses **unencrypted local HTTP** and is intended for trusted Wi-Fi; only explicitly shared content is exposed. See [behavior, limits, and local data](docs/behavior.md) for the details.

## Run Nook

Download **[Nook v0.2.0](https://github.com/askpext/nook/releases/tag/v0.2.0)** for **Windows 11 x64**:

| Download | Use it for |
| --- | --- |
| [MSI installer](https://github.com/askpext/nook/releases/download/v0.2.0/Nook-windows-x64.msi) | Install for your Windows account and add a Start-menu shortcut |
| [Portable EXE](https://github.com/askpext/nook/releases/download/v0.2.0/Nook-windows-x64.exe) | Download and run directly |
| [Portable ZIP](https://github.com/askpext/nook/releases/download/v0.2.0/Nook-windows-x64.zip) | EXE, quick-start guide, and third-party notices together |
| [SHA-256 checksums](https://github.com/askpext/nook/releases/download/v0.2.0/SHA256SUMS.txt) | Verify the downloads |

No Rust, Node, or developer tools are required to run Nook. Excalidraw uses Microsoft Edge WebView2 Runtime, normally included with Windows 11. These builds are unsigned, so Windows may show an unknown-publisher or reputation prompt. Existing local data remains in `%LOCALAPPDATA%\DriverDoc`.

### Build from source

Install Git, rustup, Visual Studio C++ Build Tools, and the Windows SDK, then:

```powershell
git clone https://github.com/askpext/nook.git
cd nook
.\scripts\setup.ps1
cargo run --locked
```

Rust and Rune are pinned. Python and an image-generation service are **not** needed to build or run the app.

### Automatic Windows builds

Pushes to `main`, pull requests, and manual runs execute the [Windows build workflow](https://github.com/askpext/nook/actions/workflows/windows.yml). After the tests, it builds an optimized x64 portable EXE, a ZIP, and a **per-user MSI installer**, then checks installation and uninstall on the GitHub runner. Download the `nook-windows-x64-<run>` bundle from a successful run's **Artifacts** section (GitHub sign-in may be required).

The MSI installs to `%LOCALAPPDATA%\Nook`, adds a Start-menu shortcut, and preserves the existing `%LOCALAPPDATA%\DriverDoc` data when uninstalled. It adds no startup task or service. Each workflow run advances the MSI build version so newer builds can replace older ones.

For a public release, bump the Cargo version and its lockfile entry, then push a matching `vMAJOR.MINOR.PATCH` tag. After the build and installer checks pass, the workflow publishes EXE / ZIP / MSI / SHA-256 files to **GitHub Releases**. Ordinary pushes only upload build artifacts. The files remain unsigned; a GitHub build does not provide a Windows publisher certificate.

See [Windows packaging](installer/README.md) for versioning, local packaging, and installer details.

<details>
<summary><strong>Earlier portable release: Driver Doc v0.1.0</strong></summary>

The earlier **Drivers-only** release runs without Rust or installation: [Windows x64 executable](https://github.com/askpext/nook/releases/download/v0.1.0/DriverDoc-windows-x64.exe) · [ZIP](https://github.com/askpext/nook/releases/download/v0.1.0/DriverDoc-windows-x64.zip) · [Checksums](https://github.com/askpext/nook/releases/download/v0.1.0/SHA256SUMS.txt).

It does not contain the expanded Nook interface shown above. This unsigned build may trigger Windows publisher/reputation prompts.

</details>

## Under the hood

### For assistants and scripts

Enable **Agent access** in Nook to inspect the real UI, navigate sections, read process summaries, and optionally search Notes through JSON CLI commands or a local **stdio MCP server**. Access starts off; Notes needs a separate permission. This first version exposes selected navigation actions, with destructive operations unavailable to agents.

Run `Nook.exe mcp` from a compatible MCP client, or `Nook.exe ui inspect --json` from a script. See [setup, permissions, commands, and automated QA](docs/automation.md).

```powershell
cargo test --locked
```

[Behavior and resource design](docs/behavior.md) · [Brand artwork and prompts](assets/brand/README.md) · [ASCII icon sources](assets/ascii/README.md) · [Third-party notices](THIRD_PARTY_NOTICES.txt)

Nook was previously named Driver Doc. The repository, Cargo target, and `%LOCALAPPDATA%\DriverDoc` data location retain the original name for compatibility. Artwork was made with the image model; the interface is rendered natively by Rune.
