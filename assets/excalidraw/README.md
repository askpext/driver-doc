# Offline editor assets

`editor.bundle` contains the production Excalidraw 0.18.1 editor, React, fonts, and attribution text. It is generated from the locked frontend in `web/excalidraw`, with each resource gzip-compressed and duplicate resources sharing storage. The Windows host decompresses each requested resource before handing it to WebView2. No CDN is required.

Rebuild with `npm ci --prefix web/excalidraw --ignore-scripts` followed by `npm run build --prefix web/excalidraw`. The build removes only its own intermediate `dist` directory after packing. The bundle is checked in so Rust-only builds need no Node installation.

The original font files are unchanged. `fonts/` contains font metadata and license notices; Excalidraw's own MIT text is in `EXCALIDRAW-LICENSE.txt`. `THIRD_PARTY_NOTICES.txt` is generated from the JavaScript modules actually present in the production bundle plus these font notices. It is also embedded for the canvas menu's About / licenses view and merged into the portable app's full notices.

Source references and limits: [Excalidraw integration](../../docs/excalidraw.md).
