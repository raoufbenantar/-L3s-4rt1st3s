<script lang="ts">
	import { api, ApiError, type CustomerView, type LineDetail, type LineView, type OpenInvoice } from '#lib/api.js';
	import { money, date, pct, METHOD_LABEL, flagLabel } from '#lib/format.js';
	import { getSession } from '#lib/session.svelte.js';
	import { toasts } from '#lib/toast.svelte.js';
	import BandBadge from './BandBadge.svelte';

	let {
		detail,
		onchange,
		onclose
	}: { detail: LineDetail; onchange: (v: LineView, advance: boolean) => void; onclose: () => void } = $props();

	const session = getSession();
	let busy = $state(false);
	let editing = $state(false);
	let query = $state('');
	let results = $state<CustomerView[]>([]);
	let chosen = $state<{ key: string; name: string; invoices: OpenInvoice[] } | null>(null);
	let picks = $state<Record<string, { on: boolean; amount: number }>>({});
	let note = $state('');

	const decided = $derived(detail.status !== 'proposed');
	const isEvent = $derived(detail.band === 'event');
	const total = $derived(Object.values(picks).reduce((a, p) => a + (p.on ? Number(p.amount) || 0 : 0), 0));
	const diff = $derived(Math.round((detail.amount - total) * 100) / 100);

	async function act(action: 'approve' | 'reject' | 'reopen') {
		busy = true;
		try {
			const v = await api.decide(detail.line_id, { action, user: session.role.id });
			toasts.push(action === 'approve' ? 'Validé' : action === 'reject' ? 'Écarté (reste non affecté)' : 'Rouvert');
			onchange(v, action !== 'reopen');
		} catch (e) {
			toasts.push(e instanceof ApiError ? e.message : 'Échec', 'error');
		} finally {
			busy = false;
		}
	}

	function startEdit() {
		editing = true;
		const first = detail.candidates[0];
		if (first) choose(first.customer_key, first.name, detail.open_invoices[first.customer_key] ?? []);
	}

	function choose(key: string, name: string, all: OpenInvoice[]) {
		const current = new Map(detail.customer_key === key ? detail.allocations.map((a) => [a.invoice_no, a.amount]) : []);
		// Hide invoices already fully used by other lines, unless this line currently pays them.
		const invoices = all.filter((i) => i.available > 0 || current.has(i.invoice_no)).sort((a, b) => a.date.localeCompare(b.date));
		chosen = { key, name, invoices };
		const next: Record<string, { on: boolean; amount: number }> = {};
		for (const inv of invoices) {
			next[inv.invoice_no] = { on: current.has(inv.invoice_no), amount: current.get(inv.invoice_no) ?? inv.available };
		}
		picks = next;
	}

	async function search(e: SubmitEvent) {
		e.preventDefault();
		try {
			results = await api.customers(query);
		} catch (err) {
			toasts.push(err instanceof ApiError ? err.message : 'Recherche impossible', 'error');
		}
	}

	async function save() {
		if (!chosen) return;
		busy = true;
		try {
			const allocations = Object.entries(picks)
				.filter(([, p]) => p.on && Number(p.amount) > 0)
				.map(([invoice_no, p]) => ({ invoice_no, amount: Number(p.amount) }));
			const v = await api.decide(detail.line_id, { action: 'change', user: session.role.id, customer_key: chosen.key, allocations, note });
			toasts.push('Correction enregistrée et journalisée');
			editing = false;
			onchange(v, true);
		} catch (e) {
			toasts.push(e instanceof ApiError ? e.message : 'Échec', 'error');
		} finally {
			busy = false;
		}
	}
</script>

<article class="panel" aria-label="Détail de la ligne">
	<header>
		<div class="top">
			<BandBadge band={detail.band} status={detail.status} />
			<button class="btn ghost sm" onclick={onclose} aria-label="Fermer le détail">Fermer <kbd class="desk-only">Esc</kbd></button>
		</div>
		<p class="label label-text" dir="auto">{detail.label}</p>
		<div class="facts">
			<span class={['amt', 'num', { neg: detail.amount < 0 }]}>{money(detail.amount)}</span>
			<span class="muted">{date(detail.date)}</span>
			{#if detail.cheque_no}<span class="muted">Chèque <span class="mono">{detail.cheque_no}</span></span>{/if}
		</div>
	</header>

	<section>
		<h3>Proposition</h3>
		{#if detail.customer_name}
			<div class="proposal">
				<div>
					<strong>{detail.customer_name}</strong>
					<span class="muted mono">{detail.customer_key}</span>
				</div>
				{#if detail.method}<span class="method">{detail.band === 'event' ? 'Règle (rejet de chèque)' : detail.band === 'not_customer' ? 'Règle (type de ligne)' : (METHOD_LABEL[detail.method] ?? detail.method)}</span>{/if}
			</div>
			{#if detail.allocations.length}
				<table class="alloc">
					<tbody>
						{#each detail.allocations as a (a.invoice_no)}
							<tr><td class="mono">{a.invoice_no}</td><td class="num r">{money(a.amount)}</td></tr>
						{/each}
					</tbody>
				</table>
			{/if}
		{:else}
			<p class="muted">Aucun client proposé.</p>
		{/if}
		{#if detail.flags.length}
			<div class="flags">{#each detail.flags as f (f)}<span class="flag">{flagLabel(f)}</span>{/each}</div>
		{/if}
		<ul class="reasons">
			{#each detail.reasons as r, i (i)}<li>{r}</li>{/each}
		</ul>
	</section>

	{#if detail.candidates.length && !isEvent}
		<section>
			<h3>Candidats et preuves <span class="legend">▲ pour ce client · ▼ contre</span></h3>
			<ol class="cands">
				{#each detail.candidates as c (c.customer_key)}
					<li>
						<div class="crow">
							<span class="cname">{c.name}</span>
							<span class="num p">{pct(c.probability)}</span>
						</div>
						<span class="meter" aria-hidden="true"><span style:--w="{c.probability * 100}%"></span></span>
						{#if c.evidence.matched_form}<p class="muted small">Forme reconnue : <span dir="auto">{c.evidence.matched_form}</span></p>{/if}
						{#if c.evidence.top_features?.length}
							<ul class="feats">
								{#each c.evidence.top_features as f (f.feature)}
									<li class={f.effect >= 0 ? 'up' : 'down'}>
										<span aria-hidden="true">{f.effect >= 0 ? '▲' : '▼'}</span>{f.label}
									</li>
								{/each}
							</ul>
						{/if}
					</li>
				{/each}
			</ol>
		</section>
	{/if}

	{#if editing}
		<section class="edit">
			<h3>Corriger</h3>
			<div class="choices">
				{#each detail.candidates as c (c.customer_key)}
					<button
						class={['btn', 'sm', { primary: chosen?.key === c.customer_key }]}
						onclick={() => choose(c.customer_key, c.name, detail.open_invoices[c.customer_key] ?? [])}>{c.name}</button
					>
				{/each}
			</div>
			<form class="search" onsubmit={search}>
				<input bind:value={query} placeholder="Chercher un autre client (latin ou arabe)" aria-label="Chercher un client" dir="auto" />
				<button class="btn sm">Chercher</button>
			</form>
			{#if results.length}
				<ul class="results">
					{#each results.slice(0, 6) as r (r.customer_key)}
						<li><button class="link" onclick={() => { choose(r.customer_key, r.name, r.open_invoices); results = []; }}>{r.name} <span class="muted mono">{r.customer_key}</span></button></li>
					{/each}
				</ul>
			{/if}
			{#if chosen}
				<p><strong>{chosen.name}</strong> — factures ouvertes</p>
				{#if chosen.invoices.length === 0}<p class="muted">Aucune facture ouverte pour ce client.</p>{/if}
				<ul class="invs">
					{#each chosen.invoices as inv (inv.invoice_no)}
						{@const p = picks[inv.invoice_no]}
						{#if p}
							<li>
								<label><input type="checkbox" bind:checked={p.on} /> <span class="mono">{inv.invoice_no}</span> <span class="muted">{date(inv.date)}</span></label>
								<span class="muted num small">reste {money(inv.available)}</span>
								<input class="num" type="number" step="0.01" min="0" max={inv.available} bind:value={p.amount} disabled={!p.on} aria-label="Montant affecté à {inv.invoice_no}" />
							</li>
						{/if}
					{/each}
				</ul>
				<p class={['sum', 'num', { ok: diff === 0, warn: diff !== 0 }]}>
					Affecté {money(total)} · {diff === 0 ? 'égal au paiement' : diff > 0 ? `reste ${money(diff)} non affecté` : `dépasse de ${money(-diff)}`}
				</p>
				<label class="nlabel"><span>Note (facultatif)</span><input bind:value={note} placeholder="ex. remise accordée" /></label>
				<div class="actions">
					<button class="btn primary" onclick={save} disabled={busy || diff < 0}>Enregistrer la correction</button>
					<button class="btn" onclick={() => (editing = false)}>Annuler</button>
				</div>
			{/if}
		</section>
	{:else}
		<footer class="actions">
			{#if !decided}
				<button class="btn primary" onclick={() => act('approve')} disabled={busy || !detail.customer_key}>
					{isEvent ? 'Valider l’annulation' : 'Valider'} <kbd>A</kbd>
				</button>
				{#if !isEvent}<button class="btn" onclick={startEdit} disabled={busy}>Corriger <kbd>C</kbd></button>{/if}
				<button class="btn danger" onclick={() => act('reject')} disabled={busy}>Écarter <kbd>R</kbd></button>
			{:else}
				<p class="muted">
					{detail.status === 'rejected' ? 'Écarté' : 'Validé'} par <strong>{detail.approved_by}</strong>
				</p>
				<button class="btn sm" onclick={() => act('reopen')} disabled={busy}>Rouvrir</button>
			{/if}
		</footer>
	{/if}

	<p class="trace muted">
		Source : <span class="mono">{detail.source.file}</span> ligne {detail.source.row} · config <span class="mono">{detail.config_version}</span>
	</p>
</article>

<style>
	.panel {
		display: grid;
		gap: 1rem;
		align-content: start;
	}
	header {
		display: grid;
		gap: 0.45rem;
	}
	.top {
		display: flex;
		justify-content: space-between;
		align-items: center;
	}
	.label {
		font-size: 1.05rem;
		font-weight: 500;
		overflow-wrap: anywhere;
	}
	.facts {
		display: flex;
		gap: 0.9rem;
		align-items: baseline;
		flex-wrap: wrap;
	}
	.amt {
		font-size: 1.4rem;
		font-weight: 600;
		color: var(--green);
	}
	.amt.neg {
		color: var(--red);
	}
	section {
		display: grid;
		gap: 0.5rem;
		padding-top: 0.9rem;
		border-top: 1px solid var(--border);
	}
	h3 {
		font-size: 0.78rem;
		color: var(--text-3);
	}
	.legend {
		text-transform: none;
		letter-spacing: 0;
		font-weight: 400;
		margin-left: 0.4rem;
	}
	.proposal {
		display: flex;
		justify-content: space-between;
		gap: 0.75rem;
		align-items: start;
	}
	.proposal div {
		display: grid;
	}
	.method {
		font-size: 0.75rem;
		background: var(--surface-2);
		border-radius: 8px;
		padding: 0.1rem 0.55rem;
		white-space: nowrap;
	}
	.alloc {
		width: 100%;
		border-collapse: collapse;
		font-size: 0.9rem;
	}
	.alloc td {
		padding: 0.3rem 0;
		border-bottom: 1px dashed var(--border);
	}
	.r {
		text-align: right;
	}
	.flags {
		display: flex;
		gap: 0.35rem;
		flex-wrap: wrap;
	}
	.flag {
		font-size: 0.75rem;
		background: var(--amber-soft);
		color: var(--amber);
		border-radius: 4px;
		padding: 0.05rem 0.45rem;
	}
	.reasons {
		margin: 0;
		padding-left: 1.1rem;
		font-size: 0.88rem;
		color: var(--text-2);
		display: grid;
		gap: 0.2rem;
	}
	.cands {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.75rem;
	}
	.crow {
		display: flex;
		justify-content: space-between;
		gap: 0.5rem;
	}
	.cname {
		font-weight: 500;
	}
	.p {
		font-weight: 600;
	}
	.meter {
		display: block;
		height: 6px;
		border-radius: 99px;
		background: var(--surface-2);
		overflow: hidden;
		margin: 0.25rem 0;
	}
	.meter span {
		display: block;
		height: 100%;
		width: var(--w);
		background: var(--green);
	}
	.feats {
		list-style: none;
		margin: 0.25rem 0 0;
		padding: 0;
		display: flex;
		flex-wrap: wrap;
		gap: 0.3rem;
	}
	.feats li {
		font-size: 0.75rem;
		border-radius: 4px;
		padding: 0.05rem 0.4rem;
		display: inline-flex;
		gap: 0.25rem;
	}
	.feats .up {
		background: var(--green-soft);
		color: var(--green);
	}
	.feats .down {
		background: var(--red-soft);
		color: var(--red);
	}
	.small {
		font-size: 0.8rem;
	}
	.actions {
		display: flex;
		gap: 0.5rem;
		flex-wrap: wrap;
		align-items: center;
		padding-top: 0.9rem;
		border-top: 1px solid var(--border);
	}
	.actions kbd {
		margin-left: 0.2rem;
	}
	.btn.primary kbd {
		background: transparent;
		color: inherit;
		border-color: currentColor;
		opacity: 0.7;
	}
	.choices {
		display: flex;
		gap: 0.4rem;
		flex-wrap: wrap;
	}
	.search {
		display: flex;
		gap: 0.4rem;
	}
	.nlabel {
		display: grid;
		gap: 0.25rem;
		font-size: 0.8rem;
		font-weight: 500;
		color: var(--text-2);
	}
	.search input,
	.nlabel input {
		flex: 1;
		padding: 0.4rem 0.6rem;
		border-radius: var(--radius-sm);
		border: 1px solid var(--border-strong);
		background: var(--surface);
	}
	.results {
		list-style: none;
		margin: 0;
		padding: 0;
		border: 1px solid var(--border);
		border-radius: var(--radius-sm);
	}
	.results li + li {
		border-top: 1px solid var(--border);
	}
	.link {
		width: 100%;
		text-align: left;
		background: none;
		border: 0;
		padding: 0.45rem 0.6rem;
		cursor: pointer;
	}
	.link:hover {
		background: var(--surface-2);
	}
	.invs {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.35rem;
	}
	.invs li {
		display: grid;
		grid-template-columns: 1fr auto 8.5rem;
		gap: 0.5rem;
		align-items: center;
		font-size: 0.88rem;
	}
	.invs label {
		white-space: nowrap;
	}
	.invs input[type='number'] {
		width: 100%;
		padding: 0.3rem 0.4rem;
		border-radius: var(--radius-sm);
		border: 1px solid var(--border-strong);
		background: var(--surface);
		text-align: right;
	}
	.sum {
		font-size: 0.88rem;
		font-weight: 500;
	}
	.sum.ok {
		color: var(--green);
	}
	.sum.warn {
		color: var(--amber);
	}
	.trace {
		font-size: 0.75rem;
	}
	@media (max-width: 900px) {
		/* Mobile approval sheet: decisions always within thumb reach */
		footer.actions {
			position: sticky;
			bottom: calc(-1.2rem - env(safe-area-inset-bottom));
			background: var(--surface);
			padding-bottom: 1rem;
			z-index: 2;
		}
		footer.actions .btn {
			flex: 1;
		}
		.actions kbd,
		.desk-only {
			display: none;
		}
	}
	@media (max-width: 600px) {
		.invs li {
			grid-template-columns: 1fr 7rem;
		}
		.invs li .small {
			display: none;
		}
	}
</style>
