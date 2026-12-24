---
name: Readur
description: Papers and photos on a calm table — neutral surfaces, black print for the main action, blue ink for links and selection, a red seal for what needs you.
colors:
  bg: "#F1F2F4"
  surface: "#FFFFFF"
  surface-2: "#FFFFFF"
  surface-sunken: "#E6E8EB"
  line: "#DCDFE3"
  line-strong: "#7B8089"
  fg: "#121316"
  fg-2: "#474B53"
  fg-meta: "#5C616A"
  primary: "#121316"
  primary-hover: "#33363D"
  primary-fg: "#FFFFFF"
  accent: "#1F43C6"
  accent-hover: "#17349C"
  accent-soft: "#E3E9FB"
  accent-fg: "#FFFFFF"
  new: "#1F43C6"
  new-fill: "#1F43C6"
  new-soft: "#E3E9FB"
  new-fg: "#FFFFFF"
  ok: "#1B6E45"
  ok-soft: "#DDF1E5"
  warn: "#8A4A00"
  warn-fill: "#D97A1A"
  warn-soft: "#FBECD7"
  danger: "#C4242F"
  danger-soft: "#FBE4E4"
  danger-fg: "#FFFFFF"
  seal: "#D22B36"
  kind-person: "#B0376F"
  kind-org: "#0B6E69"
  kind-doc: "#1F43C6"
  kind-photo: "#8F5300"
  kind-place: "#2C7236"
  kind-person-soft: "#F9E6EF"
  kind-org-soft: "#DDF0EE"
  kind-doc-soft: "#E3E9FB"
  kind-photo-soft: "#F8EBD6"
  kind-place-soft: "#E0F1E2"
  src-1: "#146C8A"
  src-2: "#9636BC"
  src-3: "#22732C"
  src-4: "#5A6B13"
  src-5: "#9A5111"
  src-6: "#BA2859"
  src-7: "#A83198"
  src-8: "#12766A"
  src-1-soft: "#DDF0F6"
  src-2-soft: "#F1E3F7"
  src-3-soft: "#E3F7E6"
  src-4-soft: "#F3F7E3"
  src-5-soft: "#F7ECE3"
  src-6-soft: "#F7E3EA"
  src-7-soft: "#F7E3F4"
  src-8-soft: "#DDF2EE"
  selection: "#CBD7FA"
  scrollbar: "#BEC2C9"
  accent-soft-hover: "#D3DDF8"
  dark-bg: "#141414"
  dark-surface: "#1F1F20"
  dark-surface-2: "#262628"
  dark-surface-sunken: "#0B0B0B"
  dark-line: "#323234"
  dark-line-strong: "#85888F"
  dark-fg: "#F4F4F5"
  dark-fg-2: "#C2C4C9"
  dark-fg-meta: "#9FA2A9"
  dark-primary: "#F4F4F5"
  dark-primary-hover: "#FFFFFF"
  dark-primary-fg: "#141414"
  dark-accent: "#9DB5FF"
  dark-accent-hover: "#BBCBFF"
  dark-accent-soft: "#28304A"
  dark-accent-fg: "#10183A"
  dark-new: "#9DB5FF"
  dark-new-fill: "#9DB5FF"
  dark-new-soft: "#28304A"
  dark-new-fg: "#10183A"
  dark-ok: "#7AD6A3"
  dark-ok-soft: "#17301F"
  dark-warn: "#F5B25C"
  dark-warn-fill: "#F5B25C"
  dark-warn-soft: "#3A2A12"
  dark-danger: "#FF8A84"
  dark-danger-soft: "#432021"
  dark-danger-fg: "#2A0A0A"
  dark-seal: "#E5484D"
  dark-kind-person: "#F08CB8"
  dark-kind-org: "#5CCFC6"
  dark-kind-doc: "#9DB5FF"
  dark-kind-photo: "#F0B45C"
  dark-kind-place: "#83CE8B"
  dark-kind-person-soft: "#40202F"
  dark-kind-org-soft: "#14332F"
  dark-kind-doc-soft: "#28304A"
  dark-kind-photo-soft: "#3A2A12"
  dark-kind-place-soft: "#1B361D"
  dark-src-1: "#7CC5DC"
  dark-src-2: "#C79ED7"
  dark-src-3: "#66C072"
  dark-src-4: "#9EB739"
  dark-src-5: "#DBA16E"
  dark-src-6: "#DC9AB0"
  dark-src-7: "#D59ACD"
  dark-src-8: "#6FCFBF"
  dark-src-1-soft: "#15313A"
  dark-src-2-soft: "#2D1736"
  dark-src-3-soft: "#17361B"
  dark-src-4-soft: "#2F3617"
  dark-src-5-soft: "#362517"
  dark-src-6-soft: "#361721"
  dark-src-7-soft: "#361731"
  dark-src-8-soft: "#163330"
  dark-selection: "#33426F"
  dark-scrollbar: "#46474B"
  dark-accent-soft-hover: "#33405F"
typography:
  page-title:
    fontFamily: "Be Vietnam Pro, system-ui, sans-serif"
    fontSize: "clamp(29px, 2vw + 20px, 42px)"
    fontWeight: 300
    lineHeight: 1.15
    letterSpacing: "-0.02em"
  section:
    fontFamily: "Be Vietnam Pro, system-ui, sans-serif"
    fontSize: "16px"
    fontWeight: 600
    lineHeight: 1.3
  body:
    fontFamily: "Be Vietnam Pro, system-ui, sans-serif"
    fontSize: "14px"
    fontWeight: 400
    lineHeight: 1.5
  meta:
    fontFamily: "Be Vietnam Pro, system-ui, sans-serif"
    fontSize: "13px"
    fontWeight: 400
    lineHeight: 1.5
  figure:
    fontFamily: "Be Vietnam Pro, system-ui, sans-serif"
    fontSize: "14px"
    fontWeight: 400
    lineHeight: 1.5
    fontFeature: "'tnum' 1"
rounded:
  paper: "3px"
  sm: "8px"
  md: "10px"
  photo: "10px"
  lg: "18px"
  xl: "24px"
  pill: "999px"
spacing:
  s-1: "4px"
  s-2: "8px"
  s-3: "12px"
  s-4: "16px"
  s-5: "24px"
  s-6: "32px"
  s-7: "48px"
components:
  button-primary:
    backgroundColor: "{colors.primary}"
    textColor: "{colors.primary-fg}"
    rounded: "{rounded.pill}"
    height: "38px"
  button-secondary:
    backgroundColor: "{colors.surface}"
    borderColor: "{colors.line}"
    textColor: "{colors.fg}"
    rounded: "{rounded.pill}"
    height: "38px"
  button-danger:
    backgroundColor: "{colors.danger-soft}"
    textColor: "{colors.danger}"
    rounded: "{rounded.pill}"
  input:
    backgroundColor: "{colors.surface}"
    borderColor: "{colors.line-strong}"
    rounded: "{rounded.md}"
    height: "40px"
  card:
    backgroundColor: "{colors.surface}"
    rounded: "{rounded.lg}"
  paper:
    backgroundColor: "{colors.surface}"
    rounded: "{rounded.paper}"
  photo:
    rounded: "{rounded.photo}"
  dialog:
    backgroundColor: "{colors.surface-2}"
    rounded: "{rounded.xl}"
---
# Design System: Readur

Working rules for agents: `.claude/skills/readur-design-system/`. Every primitive in every state: `/dev/ui` (development builds).

## Overview

Readur keeps one person's papers and photos, and what they say about people and organisations. The design follows from that: a calm grey table, with the papers and photos lying on it at their real shape. They are the picture on every page. Everything around them is quiet: no frames around the documents, no coloured panels, no figures nobody asked for.

Three colours come from Vietnamese official papers: black print, blue pen ink and the red seal. Each has one job.

- **Black print** (`--primary`): the one thing to do on a page, and where you are in the bar.
- **Blue ink** (`--accent`, `--new`): what you can follow, what is selected, and what you have not opened yet.
- **The red seal** (`--danger`, `--seal`): what needs you or cannot be undone, and the brand mark.

Light and dark are designed as equals. Colour is never the only signal: a state is a dot or spinner and a word, a kind of thing has its own icon or shape (people are discs, organisations rounded squares), a label is a dot and its name.

## Colors

All colours live in `frontend/src/styles/tokens.css` and nowhere else. Primitives are checked by `src/ui/__tests__/tokens-only.test.ts`; both themes by `scripts/contrast-check.mjs` (4.5:1 for text, 3:1 for marks and control borders).

- **Surfaces**: `--bg` is the table. `--surface` holds rows, forms and facts, and marks the current tab. `--surface-2` is for what floats. `--surface-sunken` is for search fields and tracks.
- **Kinds**: `--kind-person`, `--kind-org`, `--kind-doc`, `--kind-photo`, `--kind-place`, only through `KindMark`, `Avatar` and `MapPin`.
- **Sources**: `--src-1` … `--src-8` give each source a stable hue at least 25° from the ink, so a source never reads as something to press.

## Typography

Be Vietnam Pro for everything, because it was drawn for Vietnamese: every stacked accent has its room. It is self-hosted; nothing loads from a CDN. Figures use the same family with tabular numbers (`--font-data`). `--font-code` is only for text a machine reads: keys, commands, addresses, raw text.

A page has one large light title (`--fs-display`, weight 300, −0.03em); headings are 16/600, text 14, quiet lines 13. Weight and size make the order, never capitals: no label is set in capitals, in any language.

## Layout

4px spacing (`--s-1` … `--s-7`). Over every page floats one bar: the mark, the five places (Home, Documents, Photos, Contacts, Map), finding, adding, alerts and the account, whose menu holds the machinery (Intake, Sources, Settings). On a phone the five places move to a bar at the bottom and the rest to a drawer.

A page is a title with at most one figure beside it, then its parts (`SectionNav` or pill tabs), then filters, then content. A count of zero is not shown, an empty table is not drawn, and options appear with the thing they apply to.

## Elevation

`--shadow-paper` under a paper lying on the page, `--shadow-overlay` under what floats, and a barely visible `--shadow-1` under cards. Photos have none. Layers: `--z-local` (inside a component) < `--z-shell` < `--z-dock` < `--z-overlay` < `--z-toast` < `--z-palette`.

## Shapes

The corner says what a thing is: a paper is nearly square (`--radius-paper` 3px), a photo soft (`--radius-photo` 10px), cards and tables round (`--radius-lg` 18px), dialogs and the drawer rounder (`--radius-xl` 24px). Buttons, chips and tabs are pills. Fields and menu rows use `--radius` and `--radius-sm`.

## Components

All in `frontend/src/ui`, exported from `frontend/src/ui/index.ts`.

- **DocumentCard**: a paper or photo without a frame, then its name without the file ending, then one quiet line: who sent it and when, or when and where it was taken. A status shows only while something is unfinished; labels are dots; a blue dot means not opened yet. On a shelf each keeps its own shape at one height.
- **Buttons**: pills. One black `primary` per page or dialog, white `secondary`, `ghost` without chrome, `danger` tinted; `danger-solid` only confirms inside a dialog. `IconButton` is a bare icon that fills on hover.
- **Fields**: white, 40px, ink border and a 3px halo on focus. The search field is sunken and has no border.
- **Tabs, SectionNav, Segmented**: white pills for the parts of a page; an underline inside a panel; a track with a raised thumb for two to five views of one thing.
- **Card, BoardTable, Facts**: white sheets for rows, forms and facts. A table has 54px rows, a quiet header without a fill, and no zebra.
- **Avatar, KindMark, DayMark, BrandMark**: a face, logo or initials; the kind of a thing; a day the way a wall calendar shows it; the printed page with its seal.
- **StatusMark, ChangeTag, LabelChip, FilterChip, SourceBadge**: a mark and a word.
- **Notice, Toast, EmptyState, Skeleton, Pagination, Progress**: say what happened, or what to do next.
- **Overlays**: dialogs, a drawer beside the page, menus, the command palette with a preview, and a bar for several selected things.

### Motion

Short and only in answer to a person: `--dur-1` for hovers, `--dur-2` for panels. Every keyframe animation (spinners, shimmer, toast timer) stops under `prefers-reduced-motion`.

## Do's and Don'ts

### Do
- Build from `src/ui` primitives and tokens; extend a primitive with a variant when nothing fits.
- Let the documents be the picture; keep what surrounds them quiet.
- Check light and dark, desktop and phone widths, and the keyboard path.
- Put new copy through i18n in en, de, es, fr and vi, in sentence case.

### Don't
- Write hex colours, px radii, literal shadows or z-index numbers in feature CSS.
- Recreate a badge, chip, card or spinner locally.
- Use colour as the only way to tell things apart.
- Set labels in capitals, join facts with middle dots, or add arrows to links.
- Show a zero, an empty table, a second button for the same thing, or how something was computed.
