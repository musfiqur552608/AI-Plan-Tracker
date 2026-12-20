---
name: আমার AI প্ল্যান
description: What is left of every AI plan, as nested rings on night blue.
colors:
  bg: "#0c1326"
  panel: "#131c36"
  raised: "#1b2646"
  hover: "#26335c"
  line: "#222e51"
  field: "#6474a6"
  ink: "#eef2ff"
  soft: "#a9b5d6"
  link: "#bccbff"
  track: "#26325a"
  gone: "#51293a"
  good: "#5fdcb0"
  warn: "#ffc861"
  bad: "#ff95a2"
  down: "#4fc3f7"
  up: "#b6e35a"
  button: "#f4f6ff"
  on-button: "#0c1326"
  claude-outer: "#f0794a"
  claude-inner: "#ffc29c"
  openai-outer: "#2fc795"
  openai-inner: "#97ead0"
  gemini-outer: "#5b93ff"
  gemini-inner: "#b8d1ff"
  deepseek-outer: "#7c8cff"
  deepseek-inner: "#c6cdff"
  chart-claude: "#e8703f"
  chart-openai: "#27b886"
  chart-gemini: "#5b93ff"
  chart-down: "#3aa6dc"
  chart-up: "#80ad2a"
typography:
  display:
    fontFamily: "Anek Bangla, Nirmala UI, sans-serif"
    fontSize: "2.875rem"
    fontWeight: 700
    lineHeight: 1
    fontFeature: "tnum"
  headline:
    fontFamily: "Anek Bangla, Nirmala UI, sans-serif"
    fontSize: "1.6875rem"
    fontWeight: 600
    lineHeight: 1.3
  title:
    fontFamily: "Anek Bangla, Nirmala UI, sans-serif"
    fontSize: "1.25rem"
    fontWeight: 600
    lineHeight: 1.25
  body:
    fontFamily: "Anek Bangla, Nirmala UI, sans-serif"
    fontSize: "1.0625rem"
    fontWeight: 400
    lineHeight: 1.5
  label:
    fontFamily: "Anek Bangla, Nirmala UI, sans-serif"
    fontSize: "0.9375rem"
    fontWeight: 400
    lineHeight: 1.5
rounded:
  control: "8px"
  inset: "12px"
  card: "16px"
spacing:
  step: "4px"
  gap: "16px"
components:
  button-primary:
    backgroundColor: "{colors.button}"
    textColor: "{colors.on-button}"
    rounded: "{rounded.control}"
    padding: "8px 18px"
    height: "44px"
  button-quiet:
    backgroundColor: "{colors.raised}"
    textColor: "{colors.ink}"
    rounded: "{rounded.control}"
    padding: "8px 18px"
    height: "44px"
  button-danger:
    backgroundColor: "{colors.gone}"
    textColor: "#ffd3d9"
    rounded: "{rounded.control}"
    padding: "8px 18px"
    height: "44px"
  input:
    backgroundColor: "{colors.bg}"
    textColor: "{colors.ink}"
    rounded: "{rounded.control}"
    padding: "0 12px"
    height: "44px"
  card:
    backgroundColor: "{colors.panel}"
    textColor: "{colors.ink}"
    rounded: "{rounded.card}"
    padding: "20px 24px"
---

# Design System: আমার AI প্ল্যান

## Overview

**Creative North Star: "The night cockpit"**

One look at the main card tells you which AI to use now. It is the only large thing on the page; the other services, the internet speed and the renewals stay small around it. The ground is night blue and quiet, so the colour on screen belongs to the services themselves: each brings its own logo and its own pair of ring colours.

The owner chose this look from three samples on 18 December 2026, after rejecting a pale list of woven strips.

**Key Characteristics:**

- One main card, then everything else
- Nested rings that show what is left, with the tighter limit's number in the middle
- Colour identifies a service; amber and rose are kept for trouble
- One typeface, Anek Bangla, for Bangla and English together
- Dark only

## Colors

Three steps of night blue for depth, near-white for text and the one main button, and the services' own colours for data.

### Primary

- **Moonlight** (`button`, `on-button`): the one main action of a section.
- **Pale link** (`link`): links, the text cursor, focus rings.

### Secondary

- **Service pairs** (in `src/brand.rs`): outer ring and inner ring. Claude orange and peach, OpenAI green and mint, Gemini blue and ice, DeepSeek indigo and lilac. A third ring repeats the first colour at 55%.
- **Download** and **Upload** (`down`, `up`): the two dials, and the download bar.

### Tertiary

- **Amber** (`warn`): a limit at 25% or less, a renewal within three days, a service that needs attention.
- **Rose** (`bad`), with **Spent track** (`gone`): an empty limit, a blocked service, errors.
- **Mint** (`good`): a connection that works.

### Neutral

- **Night** (`bg`): the page and the inside of every field.
- **Panel** (`panel`): cards.
- **Raised** (`raised`), **Hover** (`hover`): quiet buttons, the current page in the sidebar, the login box.
- **Track** (`track`): the part of a ring or dial that is used up.
- **Hairline** (`line`), **Field edge** (`field`): card borders and row separators, control borders.
- **Ink**, **Soft ink** (`ink`, `soft`): text, and secondary text.

### Named Rules

**The Borrowed Colour Rule.** A service's colour appears on its rings, its swatches and its logo. Only the main card also takes a little of it into its panel.

**The Said Aloud Rule.** A coloured state always has its word beside it: "কম", "শেষ", "পর্যন্ত বন্ধ".

## Typography

**Every role:** Anek Bangla, self-hosted in a Bengali and a Latin file, falling back to Nirmala UI. One family keeps mixed Bangla and English lines even.

### Hierarchy

- **Display** (700, 2.875rem, tabular): the number inside the main ring. 2.25rem in a dial, 1.5rem in a small ring.
- **Headline** (600, 1.6875rem): page titles, the sentence that names the AI to use, the main card's name.
- **Title** (600, 1.25rem): card names.
- **Body** (400, 1.0625rem).
- **Label** (400, 0.9375rem): reset times, notes, table heads.

### Named Rules

**The Two Digits Rule.** Measured values (percent, clock, Mbps) use Latin digits, as the AI apps show them. Dates and durations use Bangla digits.

## Layout

A 15rem sidebar and one fluid column; the whole page stops growing at 136rem and sits centred. The first row splits 7 to 5 between the main card and the internet card; the other cards fill rows of at least 22.5rem each. Cards sit 16px apart and their padding is 20px by 24px. Spacing follows a 4px step.

Cards answer to the width of the column, not the window: below 62rem the first row stacks, below 24rem a card puts its ring above its numbers. At a 68rem window the sidebar becomes a bar on top.

## Elevation & Depth

No shadows. Depth is three steps of the same blue, each card closed by a hairline.

## Shapes

Cards have 16px corners, the login box 12px, controls 8px. Rings and dials have round ends, and the line is shortened by that much so the share stays true.

## Components

### Rings (signature)

One ring per limit, the shortest limit outside, three at most. The coloured part is what is left and starts at twelve o'clock. The middle names the limit that runs out first. An empty limit turns its whole track rose. Screen readers skip the drawing because the list beside it says the same.

### Dials

Half circles whose scale grows in fixed steps (50, 100, 200, 500, 1000, 2500 Mbps). They move while a test is running. A dial with no result shows a dash, never zero.

### Cards

Logo, name and plan on one line with a pencil on the right, then the ring and its list. A service that is not connected keeps its place and offers its own login. The owner sets the order ("কার্ড সাজাও"): while arranging, each card gets আগে and পরে buttons along its foot and can be dragged onto another card to take its place; the card under the pointer gets a link-blue edge. The first card is the big one, whatever the headline recommends.

### Forecast line

Under a card's list: a trend icon and amber text when a limit runs out before its reset at this rate, a check and soft text when it lasts. The soonest one to run out speaks.

### Charts

Lines 2px in the service's chart colour, dots ringed in the panel blue, a dashed line for "at this rate", a dashed "এখন" rule. Grid and axis in the hairline and soft text. Two drawings, wide and narrow, chosen by the card's width. The legend names each line with its latest value; one line needs no legend. Pointer or arrow keys show a readout box with the moment and each value. Chart colours were checked for colour-blind separation on the panel blue.

### Calendar and totals

Totals are big numbers with a soft label above and a soft line below, no icons. The calendar is five weeks from this Sunday; today has a link-blue edge, past empty days fade, a renew day carries a small chip with the logo and the price (rose when past). In a narrow card the chips keep only the logo.

### Switches

Settings are rows on the raised blue: a checkbox or radio, a label, and a soft line saying what it costs or does. Removal-like actions (stopping the site) sit apart below a hairline in dark rose.

### Buttons

Near-white for the one main action, raised blue for the rest, dark rose for removal. All are 44px high. While busy, the button says what is happening.

### Inputs

Full width, 44px high, night-blue inside with a visible edge. Errors are listed above the form and link to their fields.

### Navigation

Icon and word in the sidebar; the current page sits on the raised blue. In a narrow window the words stay and the icons go.

## Do's and Don'ts

### Do:

- **Do** show what is left, never what was used.
- **Do** keep the last known number with its age when an update fails.
- **Do** write the number beside every ring.

### Don't:

- **Don't** give a second card the size of the first one.
- **Don't** move a card the owner placed.
- **Don't** use amber or rose for anything that is fine.
- **Don't** put a service's colour on buttons, text or navigation.
