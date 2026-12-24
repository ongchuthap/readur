# Tokens

Source of truth: `frontend/src/styles/tokens.css`. This table is generated from it — if they disagree, the CSS wins.

## Colour

| Token | Light | Dark | Use |
|---|---|---|---|
| `--bg` | `#F1F2F4` | `#141414` | the page |
| `--surface` | `#FFFFFF` | `#1F1F20` | cards, tables, the current tab or row |
| `--surface-2` | `#FFFFFF` | `#262628` | raised: popovers, dialogs, toasts, menus |
| `--surface-sunken` | `#E6E8EB` | `#0B0B0B` | search fields, tracks, wells |
| `--line` | `#DCDFE3` | `#323234` | hairlines |
| `--line-strong` | `#7B8089` | `#85888F` | control borders (3:1) |
| `--fg` | `#121316` | `#F4F4F5` | text |
| `--fg-2` | `#474B53` | `#C2C4C9` | secondary text |
| `--fg-meta` | `#5C616A` | `#9FA2A9` | quiet text: counts, dates, places |
| `--primary` | `#121316` | `#F4F4F5` | black print: the main button, the current place in the bar |
| `--primary-hover` | `#33363D` | `#FFFFFF` | its hover |
| `--primary-fg` | `#FFFFFF` | `#141414` | text on it |
| `--accent` | `#1F43C6` | `#9DB5FF` | blue ink: links, focus, selection |
| `--accent-hover` | `#17349C` | `#BBCBFF` | link hover |
| `--accent-soft` | `#E3E9FB` | `#28304A` | selected rows, tints |
| `--accent-fg` | `#FFFFFF` | `#10183A` | text on ink |
| `--new` | `#1F43C6` | `#9DB5FF` | not opened yet (the same ink) |
| `--new-fill` | `#1F43C6` | `#9DB5FF` | the dot |
| `--new-soft` | `#E3E9FB` | `#28304A` | tint |
| `--new-fg` | `#FFFFFF` | `#10183A` | text on it |
| `--ok` | `#1B6E45` | `#7AD6A3` | success |
| `--ok-soft` | `#DDF1E5` | `#17301F` | tint |
| `--warn` | `#8A4A00` | `#F5B25C` | warning |
| `--warn-fill` | `#D97A1A` | `#F5B25C` | decorative warning |
| `--warn-soft` | `#FBECD7` | `#3A2A12` | tint |
| `--danger` | `#C4242F` | `#FF8A84` | needs you, or cannot be undone |
| `--danger-soft` | `#FBE4E4` | `#432021` | tint |
| `--danger-fg` | `#FFFFFF` | `#2A0A0A` | text on it |
| `--seal` | `#D22B36` | `#E5484D` | the red of the brand mark only |
| `--selection` | `#CBD7FA` | `#33426F` | text selection |
| `--scrollbar` | `#BEC2C9` | `#46474B` | scrollbar thumb |
| `--shadow-1` | `0 1px 2px rgba(18, 19, 22, 0.05)` | `0 1px 2px rgba(0, 0, 0, 0.3)` | resting cards (barely there) |
| `--shadow-paper` | `0 1px 2px rgba(18, 19, 22, 0.10), 0 10px 24px -8px rgba(18, 19, 22, 0.22)` | `0 1px 2px rgba(0, 0, 0, 0.5), 0 14px 30px -8px rgba(0, 0, 0, 0.7)` | a paper lying on the page |
| `--shadow-overlay` | `0 1px 2px rgba(18, 19, 22, 0.08), 0 16px 40px -10px rgba(18, 19, 22, 0.28)` | `0 1px 2px rgba(0, 0, 0, 0.4), 0 18px 48px -8px rgba(0, 0, 0, 0.75)` | anything floating |
| `--glass` | `rgba(255, 255, 255, 0.86)` | `rgba(38, 38, 40, 0.86)` | the navigation bar |
| `--scrim` | `rgba(18, 19, 22, 0.36)` | `rgba(0, 0, 0, 0.6)` | behind a dialog |
| `--accent-soft-hover` | `#D3DDF8` | `#33405F` | their hover |
| `--focus-halo` | `rgba(31, 67, 198, 0.24)` | `rgba(157, 181, 255, 0.32)` | 3px halo of a focused field |
| `--hover` | `rgba(18, 19, 22, 0.05)` | `rgba(244, 244, 245, 0.07)` | neutral hover |
| `--press` | `rgba(18, 19, 22, 0.09)` | `rgba(244, 244, 245, 0.12)` | neutral press |
| `--kind-person` (+ `-soft`) | `#B0376F` | `#F08CB8` | through `KindMark`, `Avatar`, `MapPin`: always with the icon or shape |
| `--kind-org` (+ `-soft`) | `#0B6E69` | `#5CCFC6` | through `KindMark`, `Avatar`, `MapPin`: always with the icon or shape |
| `--kind-doc` (+ `-soft`) | `#1F43C6` | `#9DB5FF` | through `KindMark`, `Avatar`, `MapPin`: always with the icon or shape |
| `--kind-photo` (+ `-soft`) | `#8F5300` | `#F0B45C` | through `KindMark`, `Avatar`, `MapPin`: always with the icon or shape |
| `--kind-place` (+ `-soft`) | `#2C7236` | `#83CE8B` | through `KindMark`, `Avatar`, `MapPin`: always with the icon or shape |
| `--src-1` … `--src-8` (+ `-soft`) | | | source hues; pick through `sourceHue()` / `SourceBadge`, never by number |

## Shape, type, space, layers, motion

| Group | Tokens |
|---|---|
| Radius | `--radius-paper` 3px (a paper), `--radius-photo` 10px (a photo), `--radius-sm` 8px (menu rows), `--radius` 10px (fields), `--radius-lg` 18px (cards, tables, notices), `--radius-xl` 24px (dialogs, drawer, palette), `--radius-pill` (buttons, chips, tabs) |
| Font | `--font-ui` (Be Vietnam Pro), `--font-data` (the same with tabular numbers: sizes, counts, dates), `--font-code` (only keys, commands, addresses, raw text) |
| Size | `--fs-xs` 12, `--fs-sm` 13, `--fs-md` 14, `--fs-lg` 16, `--fs-xl` 19, `--fs-title` 24, `--fs-2xl` 30, `--fs-display` 29 to 42 (the page title, weight 300) |
| Space | `--s-1` 4, `--s-2` 8, `--s-3` 12, `--s-4` 16, `--s-5` 24, `--s-6` 32, `--s-7` 48 |
| Shell | `--topbar-height`, `--rail-width` (the list beside Documents), `--page-gutter` |
| Layers | `--z-local` (inside one component) < `--z-shell` < `--z-dock` < `--z-overlay` < `--z-toast` < `--z-palette` |
| Motion | `--dur-1` 120ms, `--dur-2` 200ms, `--dur-3` 480ms, `--ease` (all 0ms under reduced motion; gate keyframes yourself) |

## Changing the accent

1. Edit `--accent`, `--accent-hover`, `--accent-soft`, `--accent-soft-hover`, `--accent-fg`, `--focus-halo`, `--selection` and the `--new` group (the same ink) in **three** blocks of `tokens.css`: light, dark, and the `@media (prefers-color-scheme: dark)` pre-theme block (it must equal dark).
2. Run `node scripts/contrast-check.mjs`. Text pairs need 4.5:1, marks 3:1.
3. If a `--src-n` now sits within 25° of the new accent hue, move that slot's hue (light, dark and media blocks) and re-run.
4. Update `DESIGN.md` frontmatter colours.
