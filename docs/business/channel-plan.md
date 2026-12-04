# M2 Channel and acquisition plan

Buyer: the finance manager (DAF) of an Algerian B2B wholesaler with 200–600 incoming bank lines a month. User: the accountant who does the matching.
Promise: « Chaque virement, son client. Chaque facture, son paiement. » Runs on their own machine, and a human validates every line.
Every target below is a **hypothesis** to measure. Nothing here has been achieved yet.

## Positioning in one line per audience

| Audience | What they care about | Line we lead with | Proof we show |
|---|---|---|---|
| DAF / owner | Cash collected, customers wrongly blocked, month-end delay | « Savoir avant midi qui a payé quoi. » | Film 60 s; carousel slide 4 (measured against simple rules, synthetic) |
| Accountant | Hours spent searching in Excel, misspelled labels, Arabic names | « Le même client, trois écritures. On les rapproche pour vous. » | Live demo on their own statement; J / K / A / R review queue |
| IT / ERP reseller | Data leaving the company, integration effort | « Sur site. Export Odoo. Aucune donnée ne quitte l’entreprise. » | Architecture slide; `make demo` in 3 minutes; Odoo import file |

## Channels, actions and assets

| # | Channel | Specific actions | Asset used | Cadence |
|---|---|---|---|---|
| 1 | **LinkedIn** (DAF, comptables, contrôleurs de gestion in Algiers, Oran, Sétif, Blida) | Founder profile banner updated; carousel « Où est passé ce virement ? »; one post a week alternating proof / story / trust; personal invitations (20 a week) with a 2-line note, no pitch in the invite | `docs/brand/social/out/matchpay-linkedin-banner.png`, `…carousel-*.png` / `.pdf`, `…post-trust.png`, film 60 s | Weeks 1–8, 1 post + 20 invites a week |
| 2 | **WhatsApp** (direct to accountants met through the network, accounting groups where posting is allowed) | Darija/FR hook post + 30-second video; offer one-pager as an image; every reply gets a free test on their own statement | `…post-hook.png`, `…story.png`, `offer-one-pager.md`, teaser 15 s | Week 1 and each time a new proof is ready |
| 3 | **ERP resellers and Odoo / Sage integrators** (already sell to our buyer, can invoice while we are not registered) | 5 integrators contacted; a 20-minute demo with the Odoo import file; a joint pilot proposal (they install, we support) | Film 60 s, app walkthrough, architecture slide, `backend/README.md` | Weeks 2–4 |
| 4 | **Accounting firms** (only those not billing bookkeeping by the hour) | One webinar « Rapprochement bancaire : fini les recherches dans Excel » hosted with one firm; replay sent to attendees | Film 60 s, carousel as slides, live demo | Month 2 |
| 5 | **Direct field visits** (wholesalers' finance offices) | Free test on a shared, anonymized statement, ending with the file imported into their ERP; this is the conversion moment | App on a laptop, printed one-pager, `data/` demo for privacy | Continuous, after any channel reply |

## Messages by channel (ready to post)

**LinkedIn post (proof)**
> Un virement « VERSEMENT MANSNURI MATERIAUX ». Pas de numéro de facture. Un nom mal écrit.
> Notre outil propose SARL MANSOURI MATERIAUX et les deux factures qui font exactement le montant. Votre comptable valide d’une touche.
> Mesuré contre des règles simples sur des données synthétiques, et on montre aussi où les règles gagnent.
> Test gratuit sur votre propre relevé, sur votre machine. Message privé.

**LinkedIn post (trust)**
> Ce que notre outil ne fait jamais : écrire dans votre ERP sans validation, envoyer vos relevés dans le cloud, payer une facture deux fois. Chaque ligne reste une proposition jusqu’à ce qu’un humain la valide.

**WhatsApp (Darija + FR)**
> ما تبقاش تحوّس على شكون خلّص. Envoyez-nous un relevé anonymisé : on vous rend la liste « qui a payé quelle facture » et le fichier d’import Odoo. Gratuit, et rien ne sort de votre ordinateur.

**Integrator email (subject)**
> « Un module de rapprochement bancaire pour vos clients Odoo / Sage, installé sur site »

## Funnel and targets (hypotheses, measured weekly)

| Stage | Week 4 target | Month 3 target | Metric source |
|---|---|---|---|
| Conversations | 15 | 40 | `conversation-log.md` |
| Samples shared (anonymized, with consent) | 5 | 12 | consent record |
| Test result delivered, file imported in their ERP | 3 | 8 | test report |
| Pilots signed (shadow mode) | 1 | 3 | signed pilot sheet |
| Paid (via reseller invoice) | 0 | 1 | invoice |

We stop or change a channel when it brings no sample shared after 3 weeks.

## Budget

| Item | Cost |
|---|---|
| Content (film, carousel, posts, banner, walkthrough) | 0 DA: made in-house with the brand system in `docs/brand/` |
| LinkedIn paid boost of the carousel (test) | ≤ 10 000 DA, only if organic reach of the first 3 posts is under 500 views (hypothesis) |
| Webinar | 0 DA (partner firm's room or a video call) |
| Field visits | transport only |

## Asset index

| Asset | File |
|---|---|
| Film « les opérations en 60 secondes » | `docs/brand/promo/matchpay-operations-60s.mp4` |
| Teaser 15 s | `docs/brand/promo/matchpay-teaser-15s.mp4` |
| App walkthrough (real app, screen recording) | `docs/brand/promo/matchpay-app-walkthrough.mp4` |
| Concept video: connection to a company machine (real simulation) | `docs/brand/promo/matchpay-vm-connection-simulation.mp4` |
| Promo 45 s (team) | `docs/brand/promo/matchpay-promo.mp4` |
| LinkedIn carousel (5 slides, PNG + PDF) | `docs/brand/social/out/matchpay-carousel-*.png`, `…carousel-ou-est-passe-ce-virement.pdf` |
| Square posts | `…post-hook.png`, `…post-trust.png` |
| Story | `…story.png` |
| LinkedIn banner | `…linkedin-banner.png` |
| Brand sheet v2 | `…brand-sheet-v2.png` |
| Offer one-pager | `docs/business/offer-one-pager.md` |
