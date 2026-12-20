---
version: 1
slug: "src-web-pages"
primary_target: "src/web/pages"
related_targets: ["static/app.css","static/app.js"]
---

# Surface: the dashboard and its companions (internet speed, connections, renewals, plan form)

Mode: Operate. Audience: the owner, mid-work, for a few seconds at a time. Job: pick which AI to use now, see what renews next, connect an AI without leaving the page.
Constraints: Bangla interface; dark only; often a narrow window beside an editor; the old jamdani look is an anti-reference.
Build path: code-led. Critique reference: `.impeccable/mocks/decision/usual.png`, the sample the owner chose.

## Direction contract

- **THESIS:** One card answers "which AI now" at full size and everything else stays small around it. Refuses the row of equal tiles.
- **OWN-WORLD:** Night blue throughout (#0c1326 ground, #131c36 panels, #1b2646 controls). Colour belongs to the services: each brings its logo and a pair of ring colours (Claude orange, OpenAI green, Gemini blue, DeepSeek indigo). Amber means low, rose means empty, and both are also written in words. One family, Anek Bangla. 16px panels with a hairline, no shadows, one near-white button.
- **STORY:** The owner reads one sentence naming the AI to use, sees its rings, notices anything blocked and until when, then leaves. A service that is not connected offers its own login in the same place.
- **FIRST VIEWPORT:** Sidebar with four pages. Sentence, last update, refresh and "add AI" in one line. Below it the main card (7 of 12) with two nested rings, 5 hours outside and week inside, the tighter number in the middle, limits and resets beside it; next to it the internet card with two half-circle dials. Then the other services, then the renewals strip.
- **FORM:** The category's familiar dashboard, offered as the canon beside two grounded forms (a mobile data-pack card and a rice jar) and picked by the owner on the decision page. SEED REFERENCE seed:3f099e256509e75e. Signature: nested rings of what is left, the main card taking a little of its service's colour; during a speed test the dials move live.
- **FINISH:** "unreviewed and undocumented is unfinished; this build ends with the finish review, the verdict, DESIGN.md, and every shipping raster carrying its provenance"

Finish review (done inline by the builder, 2026-12-18, against `.impeccable/mocks/decision/usual.png`): arrangement, palette, type and density match the sample; the last-update time moved from the sidebar's foot to beside the refresh button so it survives the narrow layout. Fixed on the way: cramped cards at 1000 and 1920px, numbers wider than their ring, a login offer shown for a mere network failure, pages that stopped loading after seven visits (each old page kept its live connection). Detector: no findings on five pages at 1440 and 390px. Disposition: ship.
