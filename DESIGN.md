# DESIGN.md — LinkFixer

## 1. Aesthetic Point of View
- **Reference World**: Android LinkFixer 2.1 — dark utility panel, cyan X mark, Discord-ready links
- **Surface Polarity**: Architectural Dark
- **Density**: Compact utility window

## 2. Color Tokens (90% Neutral / 10% Accent)
- `--bg-canvas`: `#0A0D12` — Primary window background
- `--bg-surface`: `#11151C` — Cards
- `--bg-subtle`: `#161C25` — Hover / secondary fill
- `--fg-primary`: `#EAF0F5` — Primary ink (16.94:1 on canvas)
- `--fg-secondary`: `#8B98AA` — Supporting copy (6.64:1 on canvas)
- `--fg-muted`: `#8B98AA` — Captions
- `--border-hairline`: `#1E2530` — Card stroke
- `--border-divider`: `#1A212B` — Inner rules and stat tracks
- `--accent`: `#20E5DD` — Single signal hue (12.34:1 on canvas)
- `--accent-pressed`: `#1BBEB8`
- `--accent-fg`: `#05201E` — Text on accent (10.81:1)
- `--accent-soft`: `#10241E` — Platform chip
- `--danger`: `#FF7A7A` — Conversion error only
- `--warning`: `#F2C14E` — Paused watcher only

## 3. Typography & Optical Rules
- **Display Font**: Segoe UI, 700, tight tracking on the wordmark
- **Body / UI Font**: Segoe UI, 400/600
- **Monospace Font**: Consolas for URLs and counts
- **Rendered sizes**: 10 / 12 / 14 / 16 / 21 / 38
- **Weights**: 400, 600, 700

## 4. Spatial Grid & Geometry
- **Max Container**: 400×468 fixed window, 16px gutter, no scroll
- **Primary Layout Motif**: custom titlebar, one result well, compact counts
- **Corner Radius Scale**: 8px controls, 8px wells
- **Blur Budget**: none
- **Icons**: Lucide stroke set, 16px, one weight, `currentColor` via text role. Used on window controls and labeled actions only.

## 5. Motion & Affordances
- **Curve & Timing**: solid hover fill, no looping animation
- **Interactive States**: accent press on primary, surface2 hover on secondary/ghost
- **Controls**: icon + label buttons; pause, resume and quit are ghost buttons with a 32px hit row

## 6. Anti-Patterns Specific to This Brand
- Do not keep the old green VK tile; the mark is the cyan X
- Do not store converted links, only per-network counts
- Do not drop YouTube on Windows just because Android omitted it
- Do not put an icon on every network count or section label
