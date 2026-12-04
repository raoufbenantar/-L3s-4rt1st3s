<script lang="ts">
	// What this statement changes for the finance manager, in customers and dinars. Everything is a
	// proposal until the accountant validates it; the panel only reads the current run.
	import { resolve } from '$app/paths';
	import type { Ledger, LineView } from '#lib/api.js';
	import { moneyShort } from '#lib/format.js';

	let { lines, ledger }: { lines: LineView[]; ledger: Ledger | null } = $props();

	const pay = $derived(lines.filter((l) => l.band === 'confident' || l.band === 'review' || l.band === 'unmatched'));
	const paid = $derived(pay.filter((l) => l.customer_key && l.allocations.length > 0 && l.status !== 'rejected'));
	const payers = $derived(new Set(paid.map((l) => l.customer_key)).size);
	const holds = $derived(lines.filter((l) => l.band === 'event'));
	const partial = $derived(pay.filter((l) => l.flags.includes('partial')));
	const over = $derived(pay.filter((l) => l.flags.includes('overpayment')));
	const unknown = $derived(pay.filter((l) => !l.customer_key));
	const sum = (ls: LineView[]) => ls.reduce((s, l) => s + Math.abs(l.amount), 0);
</script>

<section class="card decision" id="decision" aria-labelledby="decision-title">
	<div class="top">
		<div>
			<p class="eyebrow-text">Pour le DAF</p>
			<h2 id="decision-title">Ce que ce relevé change, en clients et en dinars</h2>
		</div>
		<span class="pill">Propositions · à valider par le comptable</span>
	</div>
	<div class="grid">
		<a class="cell ok" href={resolve('/review') + '?tab=confident'}>
			<span class="k">Ont payé</span>
			<strong class="num">{payers} clients</strong>
			<span class="v num">{moneyShort(sum(paid))}</span>
			<span class="h">Une fois validés, {ledger?.totals.invoices_closed_if_all_approved ?? '…'} factures sortent de la liste des relances : on arrête de relancer des clients qui ont payé.</span>
		</a>
		<a class="cell hold" href={resolve('/review') + '?tab=events'}>
			<span class="k">À mettre en blocage crédit</span>
			<strong class="num">{holds.length} {holds.length > 1 ? 'clients' : 'client'}</strong>
			<span class="v num">{moneyShort(sum(holds))} de chèques rejetés</span>
			<span class="h">{holds.slice(0, 3).map((l) => l.customer_name ?? l.label).join(' · ') || 'Aucun chèque rejeté'} : factures rouvertes et blocage proposés.</span>
		</a>
		<a class="cell part" href={resolve('/review') + '?tab=todo'}>
			<span class="k">Paiements partiels</span>
			<strong class="num">{partial.length} lignes</strong>
			<span class="v num">{moneyShort(sum(partial))} reçus</span>
			<span class="h">Relancer le reste dû, pas la facture entière{over.length ? ` · ${over.length} trop-perçus à rembourser ou affecter` : ''}.</span>
		</a>
		<a class="cell ask" href={resolve('/review') + '?tab=todo'}>
			<span class="k">À clarifier avec le client</span>
			<strong class="num">{moneyShort(ledger?.totals.unapplied ?? null)}</strong>
			<span class="v num">{unknown.length} paiements sans client identifié</span>
			<span class="h">Avances, trop-perçus ou payeurs inconnus : à demander, pas à deviner.</span>
		</a>
	</div>
	<p class="foot muted">Le temps gagné se mesure chez le client pendant le pilote, au chronomètre du comptable ; nous ne l’annonçons pas à l’avance.</p>
</section>

<style>
	.decision {
		padding: 1.3rem 1.4rem;
		margin: 1rem 0;
		scroll-margin-top: 6rem;
	}
	.top {
		display: flex;
		justify-content: space-between;
		gap: 1rem;
		flex-wrap: wrap;
		align-items: start;
	}
	h2 {
		margin: 0.2rem 0 0.9rem;
		font-size: 1.25rem;
	}
	.pill {
		font-size: 0.8rem;
		padding: 0.25rem 0.7rem;
		border-radius: 999px;
		background: var(--surface-2);
		color: var(--text-2);
	}
	.grid {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(min(240px, 100%), 1fr));
		gap: 0.8rem;
	}
	.cell {
		display: flex;
		flex-direction: column;
		gap: 0.25rem;
		padding: 1rem;
		border-radius: var(--radius-sm);
		border: 1px solid var(--border);
		border-top: 4px solid var(--action);
		color: inherit;
		text-decoration: none;
		background: var(--surface);
		transition: transform var(--dur-fast) var(--ease-out), border-color var(--dur-fast) var(--ease-out);
	}
	.cell:hover {
		transform: translateY(-2px);
		border-color: var(--border-strong);
	}
	.cell.ok {
		border-top-color: var(--match-fill);
	}
	.cell.hold {
		border-top-color: var(--red);
	}
	.cell.ask {
		border-top-color: var(--text-3);
	}
	.k {
		font-size: 0.85rem;
		color: var(--text-3);
	}
	strong {
		font-family: var(--font-display);
		font-size: 1.6rem;
	}
	.v {
		font-weight: 600;
	}
	.h {
		font-size: 0.85rem;
		color: var(--text-2);
	}
	.foot {
		font-size: 0.82rem;
		margin: 0.8rem 0 0;
	}
</style>
