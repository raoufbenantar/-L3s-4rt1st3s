# M1 Brand sheet · M2 Messaging and channels

## Brand sheet → **v2, built on the team kit**

The identity is the team kit (`matchpay-visual-identity-v1.zip`: Midnight · Violet · Amber · Mist, converging arrows into a checked ring, Space Grotesk + Inter), upgraded to **v2** in [`visual-identity-v2.md`](visual-identity-v2.md): fixed violet app icon, amber kept for the matched moment with readable amber-ink text, Arabic font fallbacks, a full status set, French-first tagline, and the three-pillar reading of the mark (arrows = collect, ring = organize, check = serve).

Applied in the app (`web/src/app.css`, `BandBadge.svelte`, header lockup, favicon) and in the deck. Kit logos used by the app: `web/src/lib/assets/brand/`. Fixed icon: `docs/brand/v2/matchpay-icon-violet-v2.svg`.

Figma (P3/P4): https://www.figma.com/design/rPIqCMfAOmWpMr4Eln8R6H. It holds two user flows (accountant, admin), 9 desktop and 6 mobile screens captured from the running app, two linked prototype flows, and the « Identité v2 » page (variables, text styles, logo components, status component set, social assets). Map: [`docs/ux/README.md`](../ux/README.md).

## Positioning

"A matcher built for Algerian bank labels — French spellings, Arabic names, cheques, grouped payments — that runs on your own machine and never books anything without your accountant."

## Hooks (test them in calls; log which one made them lean in)

| Language | Hook |
|---|---|
| FR | « Chaque virement, son client. Chaque facture, son paiement. » |
| Darija | « ما تبقاش تحوّس على شكون خلّص » |
| EN | "Every transfer finds its invoice." |

## Story (30 seconds)

Month-end night: 400 statement lines, 60 with no reference, and a loyal customer blocked by mistake because his transfer read "VIR ETS BENALI MED". With MatchPay: the queue shows the 100 lines that need a human, each with its evidence; the rest is approved in one pass after a glance; the import file is ready before lunch.

## Proof of trust

A human approves every line · data stays on site · the results are shown against simple rules, including where the rules win · every decision is traceable to its source row.

## Channels and acquisition

LinkedIn (finance managers) · WhatsApp groups of accountants · ERP resellers / integrators · one webinar with an accounting firm.

## Audience-test note (artifact — TO COLLECT)

| Conversation # | Role | Hook shown | Reaction (their words) | Kept / dropped |
|---|---|---|---|---|
| | | | | |

## Promotional assets (produced)

All are made from the same tokens as the app (`web/src/app.css`). Sources are re-renderable from code in `docs/brand/`.

| Asset | File |
|---|---|
| Brand sheet v2 | `docs/brand/social/out/matchpay-brand-sheet-v2.png` |
| LinkedIn carousel « Où est passé ce virement ? » (5 slides, PNG + PDF), built on a real demo proposal | `docs/brand/social/out/matchpay-carousel-*.png`, `…carousel-ou-est-passe-ce-virement.pdf` |
| Square posts (hook FR + Darija; "what MatchPay never does") | `…post-hook.png`, `…post-trust.png` |
| Story 1080×1920 and LinkedIn banner | `…story.png`, `…linkedin-banner.png` |
| Operations film 60 s and teaser 15 s | `docs/brand/promo/matchpay-operations-60s.mp4`, `…teaser-15s.mp4` |
| Real-app walkthrough (desktop + phone) | `docs/brand/promo/matchpay-app-walkthrough.mp4` |
| Concept video: connection to a company machine (real simulation) | `docs/brand/promo/matchpay-vm-connection-simulation.mp4` |
| One-page offer for WhatsApp | `offer-one-pager.md` |

Channel plan with platforms, rollout actions, ready-to-post messages and funnel targets: [`channel-plan.md`](channel-plan.md).
