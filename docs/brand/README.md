# Brand (placeholder name: QuodPaper)

The name is not final (founder, 2026-12-13); it is shown from `product.toml` and changed with
`cargo xtask set-name "<Name>"`. Data never moves with it: folders, the key store and the window's
storage follow `storage` in `product.toml`.

Mark "C4 — golden-ratio notch": a ring with a notch and a dot. All SVGs are plain boolean paths (no
masks), so they render the same in browsers, Windows and `resvg`.

| File | Use |
|---|---|
| `quod-mark-c4-currentcolor.svg` | the mark in the UI, coloured by the theme |
| `quod-lockup-horizontal-{light,dark}.svg` | mark and word, for README and slides |
| `quod-app-icon-{light,dark}.svg` | the app icon (sources of `hosts/reader/src-tauri/icons/icon.ico`, light) |
| `quod-pdf-icon-light.svg` | PDF files opened with the app (source of `icons/pdf.ico`) |

Colour tokens:

| Use | Light | Dark | Sepia |
|---|---|---|---|
| Ring | `#141413` | `#F3F4F6` | `#231F1B` |
| Dot (master) | `#D13B24` | `#F05D46` | `#D13B24` |
| Reader (cobalt) | `#1D4ED8` | `#60A5FA` | `#1D4ED8` |
| Lab (teal) | `#0F766E` | `#2DD4BF` | `#0F766E` |
| CLI / MCP (amber) | `#B45309` | `#F59E0B` | `#B45309` |
| PDF label on the file icon | `#B82E1A` | `#D13B24` | `#B82E1A` |
