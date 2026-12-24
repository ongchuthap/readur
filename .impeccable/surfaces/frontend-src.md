---
version: 3
slug: "frontend-src"
primary_target: "frontend/src"
related_targets: []
---

## Scope

The whole Readur web app, every surface. Visitor mode: **Operate**, except the document reading view, which is **Read**.

- **Audience:** one person (or a small office) who keeps every paper and photo in one place, on their own server. Vietnamese first, four more languages.
- **Jobs:**
  1. See what came in, and settle what needs a decision.
  2. Find a paper, a photo, a person or an organisation, and what connects them.
  3. Read a document and its text comfortably.
- **Constraints:** no runtime CDN, WCAG 2.2 AA, light and dark, 5 languages, no source file of 1000 lines or more.
- **History:** v1 (monochrome "departure board"), v2 (steel blue and coral lanes) and the indigo "Studio" look were replaced one after the other at the user's request. The slideout, the drawer in the URL and the "not opened yet" store stay.

## Direction contract

**THESIS:** the papers and photos are the picture. They lie on a calm grey table at their real shape, and everything around them is quiet.

**OWN-WORLD:** `DESIGN.md` is the binding description.
- **Colour** comes from Vietnamese official papers: black print for the main action, blue pen ink for links, selection and "not opened yet", the red seal for what needs you.
- **Shape** says what a thing is: a paper is nearly square and casts a shadow, a photo has soft corners, a person is a disc, an organisation a rounded square.
- **Type** is Be Vietnam Pro alone, drawn for stacked accents; order comes from size and weight, never capitals.

**FIRST VIEWPORT (Home):** today's date as the title; the newest papers and photos in one row at one height; under them what waits for a decision, the dates coming up and who turns up often.

**It refuses:** stat tiles, framed cards around documents, labels in capitals, zeros, and explanations of how something was computed.

**FINISH:** unreviewed and undocumented is unfinished. A change to the look updates `DESIGN.md` and the skill in the same commit.
