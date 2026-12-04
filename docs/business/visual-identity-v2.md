# MatchPay visual identity v2 (built on the team kit v1)

Source: `matchpay-visual-identity-v1.zip` (Midnight · Violet · Amber · Mist, chamfered strokes, converging arrows into a checked ring). **v2 keeps the kit's mark, colours and type** and fixes the gaps found in the review (`docs/report.md` §8). An earlier internal "« = »" draft is retired.

## 1. What v2 changes, and why

| # | v1 issue | v2 rule |
|---|---|---|
| 1 | Violet app icon: top arrow `#7C3AED` on a `#7C3AED` tile disappears; light-violet arrows faint | On the violet tile the arrows are **Mist** `#F4F4F6`; ring amber, check white. Midnight icon unchanged (favicon) |
| 2 | Amber as text on light backgrounds = 1.96:1 (Mist) / 2.15:1 (white) | Amber is a **fill** (ring, check badges, "matched" icon). "Matched" **text** on light uses Amber-ink `#92400E` on Amber-wash `#FEF3C7` (6.4:1). On Midnight, amber text is fine (8.7:1) |
| 3 | Light violet text on Mist 3.85:1 | Light violet only in the wordmark ("Pay") and display sizes; links and body accents use Violet `#7C3AED` (5.2:1); on Midnight use `#A78BFA` (6.9:1) |
| 4 | Space Grotesk / Inter have no Arabic | Stacks: headings `Space Grotesk, Readex Pro`; text `Inter, IBM Plex Sans Arabic`. All bundled, no font CDN |
| 5 | Only one semantic colour ("matched") | Full status set below: colour + icon + word, never colour alone |
| 6 | English tagline on the cover | French first: « Chaque virement, son client. » · EN second: "Every transfer, its customer." |

## 2. Palette (kit colours + functional additions)

| Token | Hex | Use |
|---|---|---|
| Midnight | `#0F1026` | Header bar, dark slides, headings on light |
| Violet | `#7C3AED` | Primary action (buttons), links, "needs your action" |
| Light violet | `#8B5CF6` | "Pay" in the wordmark, arrows of the mark, display accents |
| Amber | `#F59E0B` | The matched moment: ring, check, confident status icon |
| Mist | `#F4F4F6` | Page background |
| Surface | `#FFFFFF` | Cards, tables (hairline `#E4E4EC`) |
| Text 2 / Text 3 | `#3F3F55` / `#5B5B70` | Secondary text on Mist (9.3:1 / 6.0:1) |
| Amber-ink / Amber-wash | `#92400E` / `#FEF3C7` | "Confiant" status text and chip |
| Violet-ink / Violet-wash | `#6D28D9` / `#EDE9FE` | "À vérifier" (your action) |
| Bounce red / wash | `#B91C1C` / `#FEE2E2` | Rejected cheque, errors (functional addition) |
| Done / wash | `#0F1026` / `#E5E4EC` | Approved / corrected by a person |
| None / wash | `#55556A` / `#ECECF1` | Unmatched, not a customer |

Dark mode: background `#0F1026`, surface `#16173A`, borders `#2A2B55`, text `#F4F4F6`, secondary `#B4B4C8`, violet `#A78BFA`, amber `#FBBF24`.

## 3. Type

| Role | Face |
|---|---|
| Wordmark, headings, big numbers | **Space Grotesk** Bold/SemiBold (kit) → Arabic falls back to **Readex Pro** |
| Text, UI | **Inter** (kit) → Arabic falls back to **IBM Plex Sans Arabic** |
| Invoice and cheque numbers | IBM Plex Mono |

## 4. Status system (app and deck)

| State | Chip | Icon |
|---|---|---|
| Confiant (matched) | Amber-ink on Amber-wash | ✓ in an amber ring (echoes the mark) |
| À vérifier | Violet-ink on Violet-wash | ? |
| Non rapproché | None | ∅ |
| Chèque rejeté | Red on red-wash | ↺ |
| Validé / Corrigé | Midnight on Done-wash | ✓ in a filled circle |
| Écarté | None, struck through | × |

## 5. Logo use in the product

- **App header (Midnight bar):** lockup on dark (white "Match", light-violet "Pay"). Mark at 28 px high.
- **Favicon / app icon:** the Midnight icon.
- **Slides:** cover on Midnight with the violet glow (kit cover); content slides on Mist with the lockup bottom-left (kit content template).
- Kit rules kept: clear space = ring height; minimum mark 16 px; no stretching, recolouring or shadows; amber only for the matched moment.

## 6. The three pillars (how the identity carries the product story)

| Pillar | Colour cue | Icon |
|---|---|---|
| 1 · Collecter (collect) | Light violet | Converging arrows (left half of the mark) |
| 2 · Organiser (organize) | Violet | Ring (centre of the mark) |
| 3 · Servir (serve) | Amber | Check (the matched moment) |

The mark reads left to right as the product: **data comes in (arrows) → is organised (ring) → becomes a decision (check)**.
