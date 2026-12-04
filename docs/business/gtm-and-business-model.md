# B4 Go-to-market · B5 Business model and growth

## Channels (fit the buyer)

1. **Direct**: phone / WhatsApp / LinkedIn to finance managers and accountants of wholesalers (script: `outreach-kit.md`).
2. **ERP resellers and Odoo/Sage integrators in Algiers**: they already sell to our buyer, they can invoice while we are not registered (decision F3), and they handle first-line support.
3. **Accounting firms**: only where bookkeeping is not billed by the hour (otherwise we cut their revenue).

## First 10 customers

5 conversations → 3 free tests on their own statement, **ending with the file imported into their ERP** (F4) → 2 pilots (shadow mode, a human approves every line) → 1 written case study → referrals through the reseller.

**Conversion metric:** conversation → sample shared → test result delivered → pilot signed → paid.

## Rollout calendar

| When | What |
|---|---|
| Week 1 | Outreach, free tests on shared samples, collect ERP import templates and bank export formats |
| Weeks 2–4 | Two pilots; measure % of lines and % of DA correctly proposed, hours saved (their stopwatch, not ours) |
| Month 2 | First paid customer (via reseller invoice), reseller agreement |
| Month 3 | Bounced Cheque Guard productised; Short-Pay Resolver for pilot customers |

## One real action shown (artifact — TO COLLECT)

Screenshot of a message actually sent tonight + the reply, anonymised with consent: `evidence/outreach-1.png` (not in the repo until consent is given). What, to whom (role), what came back.

## Business model

| Item | Choice |
|---|---|
| Revenue | Subscription per company: platform (clean data layer) + 1 extension; each extra extension is an add-on |
| Tiers | Starter ~10,000 DA/month · Business ~15,000 DA/month, billed quarterly or yearly (HYPOTHESIS) |
| Setup | Paid only after a successful pilot |
| Cost to serve | On-site Docker install, remote setup checklist, **no per-customer AI cost** (local model), support through the reseller |
| Retention | Used daily; history, corrections and aliases build up in the customer's own data layer |
| Honest concession | Bootstrapped services → SaaS path, not a venture-scale claim |

## Expansion path (sequenced, each step gated by customer pull)

- **Product:** Bank Match → Bounced Cheque Guard (in the prototype) → Short-Pay Resolver → Supplier Statement Match → 3-Way Match. Each is a new chain of the same modules over the same tables, so adding a product is cheap.
- **Segment:** wholesalers → distributors → manufacturers.
- **Geography:** Algeria → Tunisia / Morocco (French/Arabic labels).

Pitch framing (plan §0ter): lead with one decision (Bank Match). The data platform appears only as "why the next extensions are cheap". Never show it as a dashboard product.
