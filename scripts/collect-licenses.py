"""Collect notices for the pinned Windows dependency graph into the portable app."""
import hashlib
import json
from pathlib import Path
import re
import subprocess

ROOT = Path(__file__).resolve().parent.parent
metadata = json.loads(subprocess.check_output(
    ["cargo", "metadata", "--locked", "--filter-platform", "x86_64-pc-windows-msvc", "--format-version", "1"],
    cwd=ROOT, text=True, encoding="utf-8",
))
nodes = {node["id"]: node for node in metadata["resolve"]["nodes"]}
reachable = set()
pending = [metadata["resolve"]["root"]]
while pending:
    package_id = pending.pop()
    if package_id in reachable:
        continue
    reachable.add(package_id)
    pending.extend(dep["pkg"] for dep in nodes[package_id]["deps"])

sections = [
    "NOOK — THIRD-PARTY NOTICES\n\n"
    "Notices for the pinned Windows dependency graph, bundled fonts, and icons.\n"
    "Build-time dependencies may also be listed. This document does not license Driver Doc's original application code.\n"
]
materials = {}
def add_material(title, path):
    content = path.read_text(encoding="utf-8", errors="replace").strip()
    if not content:
        return
    digest = hashlib.sha256(content.encode()).hexdigest()
    item = materials.setdefault(digest, {"titles": [], "content": content})
    if title not in item["titles"]:
        item["titles"].append(title)

for package in sorted(metadata["packages"], key=lambda p: (p["name"], p["version"])):
    if package["id"] not in reachable or package["name"] in {"driver-doc", "nook-canvas"}:
        continue
    directory = Path(package["manifest_path"]).parent
    heading = f"{package['name']} {package['version']}"
    sections.append(f"{heading}\nLicense: {package.get('license') or 'See notice text'}\n"
                    f"Repository: {package.get('repository') or 'See package registry'}\n")
    candidates = [p for p in directory.iterdir() if p.is_file() and re.match(r"^(licen[sc]e|copying|copyright|notice)(?:$|[._-])", p.name, re.I)]
    if package.get("license_file"):
        candidate = directory / package["license_file"]
        if candidate.is_file() and candidate not in candidates:
            candidates.append(candidate)
    if not candidates and directory.is_relative_to(ROOT / ".deps" / "rune") and "vendor" not in directory.relative_to(ROOT / ".deps" / "rune").parts:
        ancestor = directory
        while ancestor != ROOT / ".deps":
            candidate = ancestor / "LICENSE"
            if candidate.is_file():
                candidates.append(candidate)
                break
            ancestor = ancestor.parent
    for path in sorted(candidates):
        add_material(f"{heading} — {path.name}", path)
    if not candidates:
        sections.append("Package declares the SPDX license above; shared license material follows.\n"
                        + "Authors: " + ", ".join(package.get("authors", [])) + "\n")

for label, relative in [
    ("Rune", ".deps/rune/LICENSE"),
    ("Rune bundled components", ".deps/rune/THIRD_PARTY_NOTICES.md"),
    ("Inter font", ".deps/rune/crates/rune/assets/Inter-LICENSE.txt"),
    ("IBM Plex Mono font", ".deps/rune/crates/rune/assets/IBMPlexMono-LICENSE.txt"),
    ("Lucide icons / Feather-derived icons", "assets/icons/LICENSE"),
]:
    add_material(label, ROOT / relative)

rustc = Path(subprocess.check_output(["rustup", "which", "rustc"], cwd=ROOT, text=True).strip())
rust_docs = rustc.parent.parent / "share" / "doc" / "rust"
for name in ["LICENSE-MIT", "LICENSE-APACHE", "COPYRIGHT", "COPYRIGHT-library.html"]:
    path = rust_docs / name
    if path.is_file():
        add_material(f"Rust standard library / toolchain — {name}", path)
for path in sorted((rust_docs / "licenses").glob("*")):
    if path.is_file():
        add_material(f"Rust standard library / toolchain — {path.name}", path)

sections.append("\nFULL LICENSE AND NOTICE TEXTS\n")
canvas_notices = ROOT / "assets" / "excalidraw" / "THIRD_PARTY_NOTICES.txt"
if canvas_notices.is_file():
    add_material("Offline Excalidraw editor, JavaScript dependencies, and fonts", canvas_notices)
for item in materials.values():
    sections.append("\n" + "=" * 72 + "\n" + "\n".join(item["titles"]) + "\n\n" + item["content"] + "\n")
output = ROOT / "THIRD_PARTY_NOTICES.txt"
output.write_text("\n".join(line.rstrip() for line in "\n".join(sections).splitlines()) + "\n", encoding="utf-8")
print(f"Collected {len(reachable) - 1} dependency entries and {len(materials)} notice texts ({output.stat().st_size:,} bytes).")
