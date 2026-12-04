<script lang="ts">
	import { api, ApiError, type LineDetail, type LineView } from '#lib/api.js';
	import { money, date, pct, flagLabel } from '#lib/format.js';
	import { getSession } from '#lib/session.svelte.js';
	import { toasts } from '#lib/toast.svelte.js';
	import BandBadge from '#lib/components/BandBadge.svelte';
	import LinePanel from '#lib/components/LinePanel.svelte';
	import { page } from '$app/state';
	import { untrack } from 'svelte';
	import { goto, invalidate } from '$app/navigation';
	import { resolve } from '$app/paths';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	const session = getSession();

	// Writable derived: reset from the server on reload, patched locally after each decision.
	let lines = $derived(data.lines);
	let q = $state('');
	let detail = $state<LineDetail | null>(null);
	let loadingId = $state<string | null>(null);
	let bulkBusy = $state(false);

	const TABS = [
		{ id: 'todo', label: 'À vérifier', test: (l: LineView) => l.status === 'proposed' && (l.band === 'review' || l.band === 'unmatched') },
		{ id: 'events', label: 'Chèques rejetés', test: (l: LineView) => l.band === 'event' },
		{ id: 'confident', label: 'Confiants', test: (l: LineView) => l.status === 'proposed' && l.band === 'confident' },
		{ id: 'done', label: 'Traités', test: (l: LineView) => !!l.status && l.status !== 'proposed' && l.band !== 'not_customer' },
		{ id: 'other', label: 'Hors clients', test: (l: LineView) => l.band === 'not_customer' },
		{ id: 'all', label: 'Tout', test: (_l: LineView) => true }
	] as const;

	const tab = $derived(TABS.find((t) => t.id === page.url.searchParams.get('tab')) ?? TABS[0]);
	const counts = $derived(Object.fromEntries(TABS.map((t) => [t.id, lines.filter(t.test).length])));
	const shown = $derived.by(() => {
		const needle = q.trim().toLowerCase();
		return lines.filter((l) => tab.test(l) && (!needle || `${l.label} ${l.customer_name ?? ''} ${l.allocations.map((a) => a.invoice_no).join(' ')}`.toLowerCase().includes(needle)));
	});
	const confidentPending = $derived(counts.confident ?? 0);
	const selectedIndex = $derived(detail ? shown.findIndex((l) => l.line_id === detail!.line_id) : -1);

	// Deep link (?line=ID), used by the guided demo: open that line once per link. A navigation to a
	// tab without a line closes any open detail, so the guide never shows a stale line.
	let deepLinked = '';
	$effect(() => {
		const id = page.url.searchParams.get('line');
		const tabId = tab.id;
		if (id && id !== deepLinked) {
			deepLinked = id;
			open(id);
		} else if (!id && tabId) {
			deepLinked = '';
			untrack(() => (detail = null));
		}
	});

	function setTab(id: string) {
		const url = new URL(page.url.href);
		url.searchParams.set('tab', id);
		detail = null;
		goto(url, { replace: true, reset: false });
	}

	async function open(id: string) {
		loadingId = id;
		try {
			detail = await api.line(id);
		} catch (e) {
			toasts.push(e instanceof ApiError ? e.message : 'Impossible d’ouvrir la ligne', 'error');
		} finally {
			loadingId = null;
		}
	}

	function onchange(v: LineView, advance: boolean) {
		const i = lines.findIndex((l) => l.line_id === v.line_id);
		const before = shown.findIndex((l) => l.line_id === v.line_id);
		if (i >= 0) lines[i] = v;
		invalidate('app:status');
		if (advance) {
			const next = shown[before] && shown[before].line_id !== v.line_id ? shown[before] : shown[before + 1];
			if (next) open(next.line_id);
			else detail = null;
		} else {
			open(v.line_id);
		}
	}

	async function bulk() {
		if (!confirm(`Valider les ${confidentPending} propositions confiantes ? Chaque validation est journalisée à votre nom.`)) return;
		bulkBusy = true;
		try {
			const r = await api.approveBulk(session.role.id);
			lines = await api.lines();
			invalidate('app:status');
			toasts.push(`${r.approved} lignes validées`);
		} catch (e) {
			toasts.push(e instanceof ApiError ? e.message : 'Échec', 'error');
		} finally {
			bulkBusy = false;
		}
	}

	function move(step: number) {
		if (!shown.length) return;
		const i = selectedIndex < 0 ? (step > 0 ? 0 : shown.length - 1) : Math.min(shown.length - 1, Math.max(0, selectedIndex + step));
		open(shown[i].line_id);
		document.getElementById(`row-${shown[i].line_id}`)?.scrollIntoView({ block: 'nearest' });
	}

	async function quick(action: 'approve' | 'reject') {
		if (!detail || detail.status !== 'proposed') return;
		if (action === 'approve' && !detail.customer_key) return;
		try {
			const v = await api.decide(detail.line_id, { action, user: session.role.id });
			toasts.push(action === 'approve' ? 'Validé' : 'Écarté');
			onchange(v, true);
		} catch (e) {
			toasts.push(e instanceof ApiError ? e.message : 'Échec', 'error');
		}
	}

	function onkeydown(e: KeyboardEvent) {
		const t = e.target as HTMLElement;
		if (t.closest('input, textarea, select') || e.metaKey || e.ctrlKey || e.altKey) return;
		if (e.key === 'j' || e.key === 'ArrowDown') (e.preventDefault(), move(1));
		else if (e.key === 'k' || e.key === 'ArrowUp') (e.preventDefault(), move(-1));
		else if (e.key === 'a') quick('approve');
		else if (e.key === 'r') quick('reject');
		else if (e.key === 'c' && detail) document.querySelector<HTMLButtonElement>('.panel .actions .btn:nth-child(2)')?.click();
		else if (e.key === 'Escape') detail = null;
		else if (e.key === '/') (e.preventDefault(), document.getElementById('q')?.focus());
	}
</script>

<svelte:window {onkeydown} />
<svelte:head><title>Vérifier · MatchPay</title></svelte:head>

{#if !data.ran}
	<section class="card empty">
		<h1>Rien à vérifier pour l’instant</h1>
		<p class="muted">Importez un relevé puis lancez le rapprochement.</p>
		<a class="btn primary" href={resolve('/import')}>Importer</a>
	</section>
{:else}
	<header class="head">
		<div>
			<p class="eyebrow-text">Automatisations · Bank Match</p>
			<h1>File de vérification</h1>
			<p class="muted">Triée par montant en jeu × incertitude. <kbd>J</kbd>/<kbd>K</kbd> naviguer · <kbd>A</kbd> valider · <kbd>R</kbd> écarter · <kbd>/</kbd> chercher</p>
		</div>
		{#if tab.id === 'confident' && confidentPending > 0}
			<button class="btn primary" onclick={bulk} disabled={bulkBusy}>Valider les {confidentPending} confiants</button>
		{/if}
	</header>

	<div class="toolbar">
		<div class="tabs" role="tablist" aria-label="Filtres">
			{#each TABS as t (t.id)}
				<button role="tab" aria-selected={tab.id === t.id} class={{ on: tab.id === t.id }} onclick={() => setTab(t.id)}>
					{t.label} <span class="num c">{counts[t.id]}</span>
				</button>
			{/each}
		</div>
		<label class="qwrap"><span class="qlabel">Rechercher</span><input id="q" type="search" bind:value={q} placeholder="Libellé, client, n° de facture" dir="auto" /></label>
	</div>

	<div class={['layout', { split: !!detail }]}>
		<div class="list card">
			{#if shown.length === 0}
				<p class="none muted">{tab.id === 'todo' ? 'Tout est traité dans cet onglet. 👍' : 'Aucune ligne.'}</p>
			{:else}
				<table>
					<thead>
						<tr>
							<th scope="col">Date</th>
							<th scope="col">Libellé bancaire</th>
							<th scope="col" class="r">Montant</th>
							<th scope="col">Client proposé</th>
							<th scope="col">Factures</th>
							<th scope="col" class="r">Conf.</th>
							<th scope="col">Statut</th>
						</tr>
					</thead>
					<tbody>
						{#each shown as l (l.line_id)}
							<tr
								id="row-{l.line_id}"
								class={{ sel: detail?.line_id === l.line_id, busy: loadingId === l.line_id }}
								onclick={() => open(l.line_id)}
								onkeydown={(e) => e.key === 'Enter' && open(l.line_id)}
								tabindex="0"
								aria-selected={detail?.line_id === l.line_id}
							>
								<td class="num nowrap">{date(l.date)}</td>
								<td class="lbl"><span class="label-text" dir="auto">{l.label}</span>
									{#if l.flags.length}<span class="fl">{l.flags.map(flagLabel).join(' · ')}</span>{/if}</td>
								<td class={['r', 'num', 'nowrap', { neg: l.amount < 0 }]}>{money(l.amount)}</td>
								<td class="cust">{l.customer_name ?? '—'}</td>
								<td class="mono inv">{l.allocations.map((a) => a.invoice_no).join(', ') || '—'}</td>
								<td class="r num">{l.band === 'not_customer' || l.band === 'event' ? '' : pct(l.confidence)}</td>
								<td><BandBadge band={l.band} status={l.status} /></td>
							</tr>
						{/each}
					</tbody>
				</table>
				<!-- mobile cards -->
				<ul class="cards">
					{#each shown as l (l.line_id)}
						<li>
							<button class={{ sel: detail?.line_id === l.line_id }} onclick={() => open(l.line_id)}>
								<span class="c1"><span class="label-text" dir="auto">{l.label}</span><span class={['num', { neg: l.amount < 0 }]}>{money(l.amount)}</span></span>
								<span class="c2"><span>{l.customer_name ?? 'Aucun client'}</span><BandBadge band={l.band} status={l.status} /></span>
							</button>
						</li>
					{/each}
				</ul>
			{/if}
		</div>

		{#if detail}
			<aside class="side card">
				{#key detail.line_id}
					<LinePanel {detail} {onchange} onclose={() => (detail = null)} />
				{/key}
			</aside>
		{/if}
	</div>
{/if}

<style>
	.empty {
		padding: 2rem;
		display: grid;
		gap: 0.75rem;
		justify-items: start;
	}
	.head {
		display: flex;
		justify-content: space-between;
		align-items: end;
		gap: 1rem;
		flex-wrap: wrap;
		margin-bottom: 1rem;
	}
	.head p {
		margin-top: 0.3rem;
		font-size: 0.85rem;
	}
	.toolbar {
		display: flex;
		gap: 0.75rem;
		align-items: center;
		justify-content: space-between;
		flex-wrap: wrap;
		margin-bottom: 0.75rem;
	}
	.tabs {
		display: flex;
		gap: 0.25rem;
		overflow-x: auto;
		max-width: 100%;
		scrollbar-width: none;
	}
	.tabs button {
		border: 1px solid transparent;
		background: none;
		padding: 0.4rem 0.7rem;
		border-radius: 8px;
		cursor: pointer;
		color: var(--text-2);
		font-weight: 500;
		font-size: 0.88rem;
		white-space: nowrap;
	}
	.tabs button:hover {
		background: var(--surface-2);
	}
	.tabs button.on {
		background: var(--text);
		color: var(--bg);
	}
	.c {
		opacity: 0.7;
		margin-left: 0.15rem;
	}
	.qwrap {
		display: grid;
		gap: 0.2rem;
	}
	.qlabel {
		font-size: 0.75rem;
		font-weight: 500;
		color: var(--text-2);
	}
	#q {
		min-width: 260px;
		padding: 0.45rem 0.7rem;
		border-radius: var(--radius-sm);
		border: 1px solid var(--border-strong);
		background: var(--surface);
	}
	.layout {
		display: grid;
		grid-template-columns: 1fr;
		gap: 0.75rem;
		align-items: start;
	}
	.layout.split {
		grid-template-columns: minmax(0, 1fr) 420px;
	}
	.list {
		overflow: auto;
		max-height: calc(100vh - 230px);
	}
	.none {
		padding: 2rem;
		text-align: center;
	}
	table {
		width: 100%;
		border-collapse: collapse;
		font-size: 0.88rem;
	}
	thead th {
		position: sticky;
		top: 0;
		background: var(--surface);
		text-align: left;
		font-weight: 500;
		color: var(--text-3);
		font-size: 0.76rem;
		padding: 0.6rem 0.7rem;
		border-bottom: 1px solid var(--border);
		z-index: 1;
	}
	tbody tr {
		cursor: pointer;
		border-bottom: 1px solid var(--border);
	}
	tbody tr:hover {
		background: var(--surface-2);
	}
	tbody tr.sel {
		background: var(--surface-2);
		box-shadow: inset 3px 0 0 var(--ink);
	}
	tbody tr.busy {
		opacity: 0.6;
	}
	td {
		padding: 0.55rem 0.7rem;
		vertical-align: top;
	}
	.r {
		text-align: right;
	}
	.nowrap {
		white-space: nowrap;
	}
	.neg {
		color: var(--red);
	}
	.lbl {
		max-width: 340px;
	}
	.lbl .label-text {
		display: block;
		overflow-wrap: break-word;
		min-width: 9rem;
	}
	.fl {
		display: block;
		font-size: 0.75rem;
		color: var(--amber);
	}
	.cust {
		max-width: 220px;
	}
	.inv {
		max-width: 160px;
		overflow-wrap: anywhere;
		color: var(--text-2);
	}
	.side {
		position: sticky;
		top: 90px;
		padding: 1.1rem 1.2rem;
		max-height: calc(100vh - 110px);
		overflow: auto;
	}
	.cards {
		display: none;
	}
	/* With the detail panel open, keep the table readable: drop secondary columns first. */
	@media (max-width: 1600px) {
		.split .inv,
		.split thead th:nth-child(5) {
			display: none;
		}
	}
	@media (max-width: 1180px) {
		.layout.split {
			grid-template-columns: minmax(0, 1fr) 380px;
		}
		.split td:nth-child(1),
		.split thead th:nth-child(1),
		.split td:nth-child(6),
		.split thead th:nth-child(6) {
			display: none;
		}
	}
	@media (max-width: 900px) {
		.head p {
			display: none;
		}
		.qwrap {
			width: 100%;
		}
		#q {
			min-width: 0;
			width: 100%;
		}
		.layout.split {
			grid-template-columns: 1fr;
		}
		table {
			display: none;
		}
		.list {
			max-height: none;
		}
		.cards {
			display: block;
			list-style: none;
			margin: 0;
			padding: 0;
		}
		.cards li + li {
			border-top: 1px solid var(--border);
		}
		.cards button {
			width: 100%;
			text-align: left;
			background: none;
			border: 0;
			padding: 0.75rem 0.9rem;
			display: grid;
			gap: 0.35rem;
			cursor: pointer;
		}
		.cards button.sel {
			background: var(--surface-2);
		}
		.c1,
		.c2 {
			display: flex;
			justify-content: space-between;
			gap: 0.75rem;
			align-items: center;
		}
		.c1 .label-text {
			font-weight: 500;
			overflow-wrap: anywhere;
		}
		.c1 .num {
			white-space: nowrap;
			font-weight: 600;
		}
		.c2 {
			font-size: 0.85rem;
			color: var(--text-2);
		}
		/* Mobile approval screen: the detail becomes a full-height sheet */
		.side {
			position: fixed;
			inset: auto 0 0 0;
			top: 56px;
			z-index: 40;
			max-height: none;
			border-radius: 14px 14px 0 0;
			padding-bottom: calc(1.2rem + env(safe-area-inset-bottom));
		}
	}
</style>
