<script lang="ts">
	import { BAND_LABEL, STATUS_LABEL, METHOD_LABEL, date, money, moneyShort, pct, time } from '#lib/format.js';
	import type { AuditRow, BiTables, EngineLogs } from '#lib/api.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	const ACTION: Record<string, string> = {
		import: 'Import',
		run_match: 'Rapprochement',
		'decision:approve': 'Validation',
		'decision:reject': 'Écarté',
		'decision:change': 'Correction',
		'decision:reopen': 'Réouverture',
		'decision:bulk_approve': 'Validation groupée',
		export: 'Export'
	};
	const CHECK: Record<string, string> = {
		rows_parsed: 'Lignes lues',
		date_from: 'Du',
		date_to: 'Au',
		credits: 'Crédits (DA)',
		debits: 'Débits (DA)',
		identical_line_warnings: 'Lignes identiques signalées',
		customers: 'Clients',
		open_invoices: 'Factures ouvertes',
		orphan_invoices: 'Factures sans client'
	};
	const summarize = (d: Record<string, unknown>) =>
		Object.entries(d)
			.filter(([k]) => k !== 'before' && k !== 'after')
			.map(([k, v]) => `${k}: ${typeof v === 'object' ? JSON.stringify(v) : v}`)
			.join(' · ');

	// ---- Star-schema explorer ----
	const TABS = [
		'fact_payment_match',
		'fact_invoice',
		'dim_customer',
		'fact_bank_line',
		'meta_lineage'
	] as const;
	type Tab = (typeof TABS)[number];
	const TAB_LABEL: Record<Tab, string> = {
		fact_payment_match: 'Paiements rapprochés',
		fact_invoice: 'Grand livre factures',
		dim_customer: 'Clients',
		fact_bank_line: 'Lignes de relevé',
		meta_lineage: 'Traçabilité'
	};
	const TAB_NOTE: Record<Tab, string> = {
		fact_payment_match: 'Une ligne par paiement de client : affectations, bande de confiance, méthode et version de configuration.',
		fact_invoice: 'Mouvements MPA-1 par facture : engagements, réserves et restes à recevoir avant / après.',
		dim_customer: 'Clients et alias arabe / latin, référence catalogue et nombre de factures ouvertes.',
		fact_bank_line: 'Relevé brut nettoyé : type de ligne, libellé d’origine et libellé nettoyé, n° de chèque.',
		meta_lineage: 'Lots importés : source, empreinte SHA-256, profil de lecture et contrôles.'
	};

	let tab: Tab = $state('fact_payment_match');
	let showRawConsole = $state(false);

	const bi = $derived<BiTables | null>(data.biTables?.loaded ? data.biTables : null);
	const rows = $derived<BiTables['tables'][keyof BiTables['tables']]>(bi ? bi.tables[tab] : []);

	// ---- Engine & audit log console (#logs) ----
	const FILTERS = [
		{ id: 'all', label: 'Tous' },
		{ id: 'collect', label: 'Collecte', test: (a: string) => a.startsWith('sources:') },
		{ id: 'import', label: 'Import', test: (a: string) => a === 'import' },
		{ id: 'engine', label: 'Moteur', test: (a: string) => a === 'run_match' },
		{ id: 'decision', label: 'Décisions', test: (a: string) => a.startsWith('decision:') },
		{ id: 'export', label: 'Exports', test: (a: string) => a === 'export' }
	] as const;
	let logFilter = $state<(typeof FILTERS)[number]['id']>('all');

	const engineLogs = $derived<EngineLogs | null>(data.engineLogs);
	const logRows = $derived<AuditRow[]>(engineLogs?.audit?.length ? engineLogs.audit : data.audit);
	const filteredLogs = $derived(
		logFilter === 'all' ? logRows : logRows.filter((r) => logKind(r.action) === logFilter)
	);
	const trace = $derived(engineLogs?.trace ?? []);

	const hashOf = (d: Record<string, unknown>): string | null => {
		const v = d['file_hash'] ?? d['sha256'];
		return typeof v === 'string' && v ? v.slice(0, 12) : null;
	};
	const logKind = (action: string): string => {
		for (const f of FILTERS) if (f.id !== 'all' && f.test(action)) return f.id;
		return 'export';
	};
	const countOf = (f: (typeof FILTERS)[number]) =>
		f.id === 'all' ? logRows.length : logRows.filter((r) => f.test(r.action)).length;
</script>

<svelte:head><title>Données · MatchPay</title></svelte:head>

<header class="head">
	<p class="eyebrow-text">Plateforme BI</p>
	<h1>Données organisées, qualité et journal</h1>
	<p class="muted">Chaque import, rapprochement, décision et export est enregistré (append-only). Les tables sont lisibles par Power BI, Metabase ou Excel.</p>
</header>

{#if bi && bi.ran}
	<section class="kpis" aria-label="Indicateurs clés">
		<div class="kpi">
			<span class="k num">{pct(bi.kpis.confident_rate)}</span>
			<span class="kl">Couverture confiante</span>
		</div>
		<div class="kpi">
			<span class="k num">{moneyShort(bi.kpis.unapplied_da)}</span>
			<span class="kl">Cash non affecté ({pct(bi.kpis.unapplied_ratio)})</span>
		</div>
		<div class="kpi">
			<span class="k num">{moneyShort(bi.kpis.matched_da)}</span>
			<span class="kl">Rapproché sur {moneyShort(bi.kpis.total_credits_da)}</span>
		</div>
		<div class="kpi">
			<span class="k num">{bi.kpis.invoices_closed_if_all_approved}</span>
			<span class="kl">Factures soldées si validation</span>
		</div>
		<div class="kpi">
			<span class="k num" class:ok={bi.kpis.ledger_ok} class:ko={!bi.kpis.ledger_ok}>{bi.kpis.ledger_ok ? '✓ I1–I6' : '✗ anomalie'}</span>
			<span class="kl">Invariants MPA-1 · {bi.kpis.violations_count} anomal{bi.kpis.violations_count === 1 ? 'ie' : 'ies'}</span>
		</div>
		<div class="kpi">
			<span class="k num">{bi.kpis.lineage_batches}</span>
			<span class="kl">Lots tracés</span>
		</div>
		<div class="kpi">
			<span class="k num">{bi.kpis.customers_count}</span>
			<span class="kl">Clients</span>
		</div>
		<div class="kpi">
			<span class="k num">{bi.kpis.lines_count}</span>
			<span class="kl">Lignes de relevé</span>
		</div>
	</section>
{:else}
	<section class="card pad empty-kpis">
		<p class="muted small">Chargez un relevé et lancez le rapprochement pour voir les indicateurs BI (couverture confiante, cash non affecté, invariants MPA-1).</p>
	</section>
{/if}

<section class="grid">
	<div class="card pad">
		<h2>Contrôles du dernier import</h2>
		{#if data.quality.reimport}<p class="warn">Ce fichier avait déjà été importé : vérifiez les doublons avant d’exporter.</p>{/if}
		{#if Object.keys(data.quality.checks).length}
			<dl>
				{#each Object.entries(data.quality.checks) as [k, v] (k)}
					<dt>{CHECK[k] ?? k}</dt>
					<dd class="num">{typeof v === 'string' && /^\d{4}-\d{2}-\d{2}/.test(v) ? date(v) : v}</dd>
				{/each}
			</dl>
		{:else}
			<p class="muted">Aucun import.</p>
		{/if}
		{#each data.quality.warnings as w, i (i)}<p class="warn small">{w}</p>{/each}
	</div>
	<div class="card pad">
		<h2>Tables du modèle de données</h2>
		<ul class="tables">
			{#each data.quality.tables as t (t)}<li class="mono">{t}</li>{/each}
		</ul>
		<p class="muted small">Schéma en étoile identique pour chaque client, quel que soit l’ERP ou la banque. Montants en centimes entiers.</p>
	</div>
</section>

<h2 class="sub" id="bi">Schéma en étoile formaté</h2>
<section class="card pad explorer" aria-label="Explorateur du schéma en étoile">
	<div class="tabrow" role="tablist" aria-label="Tables du schéma en étoile">
		{#each TABS as t (t)}
			<button
				class="tab"
				class:on={tab === t}
				role="tab"
				aria-selected={tab === t}
				onclick={() => (tab = t)}
			>
				<span class="mono">{t}</span>
				{#if bi}<span class="cnt num">{bi.tables[t].length}</span>{/if}
			</button>
		{/each}
	</div>
	<p class="muted small note">{TAB_NOTE[tab]}</p>
	{#if !bi}
		<p class="muted">Aucun jeu chargé : importez un relevé depuis <a href="/import">Sources</a> pour remplir les tables.</p>
	{:else if !rows.length}
		<p class="muted">Table vide pour ce jeu.</p>
	{:else}
		<div class="wrap">
			<table>
				<thead>
					{#if tab === 'fact_payment_match'}
						<tr><th>Ligne</th><th>Date</th><th class="r">Montant</th><th>Client</th><th>Factures</th><th>Bande</th><th>Méthode</th><th class="r">Confiance</th><th>Statut</th><th>Config</th></tr>
					{:else if tab === 'fact_invoice'}
						<tr><th>Facture</th><th>Client</th><th class="r">Reste avant</th><th class="r">Engagé</th><th class="r">Réservé</th><th class="r">Reversé</th><th class="r">Reste après</th><th>Statut</th></tr>
					{:else if tab === 'dim_customer'}
						<tr><th>Clé</th><th>Nom</th><th>Alias</th><th>Réf.</th><th class="r">Factures ouvertes</th></tr>
					{:else if tab === 'fact_bank_line'}
						<tr><th>Ligne</th><th>Date</th><th class="r">Montant</th><th>Type</th><th>Libellé brut</th><th>Libellé nettoyé</th><th>Chèque</th></tr>
					{:else}
						<tr><th>Lot</th><th>Type</th><th>Source</th><th>SHA-256</th><th>Profil</th><th class="r">Lignes</th><th>Importé</th></tr>
					{/if}
				</thead>
				<tbody>
					{#each rows.slice(0, 50) as r, i (i)}
						{#if tab === 'fact_payment_match'}
							{@const p = r as BiTables['tables']['fact_payment_match'][number]}
							<tr>
								<td class="mono nowrap">#{p.row}</td>
								<td class="num nowrap">{date(p.date)}</td>
								<td class="num r">{money(p.amount)}</td>
								<td>{p.customer_name ?? '—'}{#if p.customer_key}<span class="mono muted small"> {p.customer_key}</span>{/if}</td>
								<td class="mono">{p.invoices.length ? p.invoices.join(', ') : '—'}</td>
								<td><span class="chip band-{p.band}">{BAND_LABEL[p.band] ?? p.band}</span></td>
								<td>{p.method ? (METHOD_LABEL[p.method] ?? p.method) : '—'}</td>
								<td class="num r">{p.confidence == null ? '—' : pct(p.confidence)}</td>
								<td><span class="chip st">{STATUS_LABEL[p.status] ?? p.status}</span></td>
								<td class="mono small muted">{p.config_version}</td>
							</tr>
						{:else if tab === 'fact_invoice'}
							{@const inv = r as BiTables['tables']['fact_invoice'][number]}
							<tr>
								<td class="mono">{inv.invoice_no}</td>
								<td>{inv.customer_name ?? inv.customer_key}</td>
								<td class="num r">{money(inv.residual_before)}</td>
								<td class="num r">{money(inv.committed)}</td>
								<td class="num r">{money(inv.reserved)}</td>
								<td class="num r">{money(inv.reversed)}</td>
								<td class="num r strong">{money(inv.residual_after)}</td>
								<td>{inv.status}</td>
							</tr>
						{:else if tab === 'dim_customer'}
							{@const c = r as BiTables['tables']['dim_customer'][number]}
							<tr>
								<td class="mono">{c.customer_key}</td>
								<td>{c.name}</td>
								<td class="aliases">{c.aliases.length ? c.aliases.join(' · ') : '—'}</td>
								<td class="mono">{c.ref || '—'}</td>
								<td class="num r">{c.open_invoices}</td>
							</tr>
						{:else if tab === 'fact_bank_line'}
							{@const l = r as BiTables['tables']['fact_bank_line'][number]}
							<tr>
								<td class="mono nowrap">#{l.row}</td>
								<td class="num nowrap">{date(l.date)}</td>
								<td class="num r">{money(l.amount)}</td>
								<td>{l.line_type}</td>
								<td class="det">{l.label}</td>
								<td class="det">{l.label_clean}</td>
								<td class="mono">{l.cheque_no || '—'}</td>
							</tr>
						{:else}
							{@const m = r as BiTables['tables']['meta_lineage'][number]}
							<tr>
								<td class="mono">{m.batch}</td>
								<td>{m.kind}</td>
								<td class="det">{m.source}</td>
								<td><span class="mono chip sha" title={m.file_hash}>{m.file_hash.slice(0, 12)}…</span></td>
								<td class="mono">{m.profile}</td>
								<td class="num r">{m.records}</td>
								<td class="num nowrap">{date(m.imported_at)} {time(m.imported_at)}</td>
							</tr>
						{/if}
					{/each}
				</tbody>
			</table>
		</div>
		{#if rows.length > 50}<p class="muted small">50 premières lignes sur {rows.length}.</p>{/if}
	{/if}
</section>

<h2 class="sub" id="logs">Journal d’audit &amp; exécution moteur</h2>
{#if engineLogs?.summary}
	<section class="card pad metarow" aria-label="Résumé de la dernière exécution">
		<dl class="meta">
			<dt>Dernière exécution</dt>
			<dd class="num">{engineLogs.summary.ran_at ? `${date(engineLogs.summary.ran_at)} ${time(engineLogs.summary.ran_at)}` : '—'}{#if engineLogs.summary.run_seconds != null} · {engineLogs.summary.run_seconds} s{/if}</dd>
			<dt>Configuration</dt>
			<dd class="mono">{engineLogs.summary.config_version}</dd>
			<dt>Source</dt>
			<dd class="det">{engineLogs.summary.source ?? '—'}</dd>
			<dt>Profil</dt>
			<dd class="mono">{engineLogs.summary.profile ?? '—'}</dd>
			<dt>Invariants</dt>
			<dd class={engineLogs.summary.ledger_ok === false ? 'ko' : 'ok'}>{engineLogs.summary.ledger_ok == null ? '—' : engineLogs.summary.ledger_ok ? '✓ OK' : `✗ ${engineLogs.summary.violations.join(' · ')}`}</dd>
		</dl>
		<div class="acts">
			<button class="btn sm" onclick={() => (showRawConsole = !showRawConsole)}>{showRawConsole ? 'Masquer la trace brute' : 'Trace brute'}</button>
			<a class="btn sm ghost" href="/">Vue d’ensemble →</a>
		</div>
	</section>
	{#if showRawConsole}
		<div class="console" role="region" aria-label="Trace brute du moteur">
			<div class="cbar"><span class="mono">matchpay-engine · trace d’exécution</span><span class="mono muted-c">{trace.length} modules</span></div>
			<div class="clines mono">
				{#each trace as t, i (i)}
					<div class="cline">
						<span class="cidx num">[{String(i + 1).padStart(2, '0')}]</span>
						<span class="cproc">{t.process}</span>
						<span class="cmod">{t.module}</span>
						<span class="cout">{JSON.stringify(t.out)}</span>
						<span class="cms num">{t.ms}ms</span>
					</div>
				{:else}
					<div class="cline"><span class="cout">Aucun module exécuté.</span></div>
				{/each}
			</div>
		</div>
	{/if}
{/if}

<div class="card wrap journal" aria-label="Journal d’audit">
	<div class="chips" role="group" aria-label="Filtre par type d’action">
		{#each FILTERS as f (f.id)}
			<button class="chipbtn" class:on={logFilter === f.id} onclick={() => (logFilter = f.id)}>
				{f.label} <span class="num">{countOf(f)}</span>
			</button>
		{/each}
	</div>
	<table>
		<thead>
			<tr><th scope="col">Quand</th><th scope="col">Qui</th><th scope="col">Action</th><th scope="col">Objet</th><th scope="col">Détail</th></tr>
		</thead>
		<tbody>
			{#each filteredLogs as a, i (i)}
				<tr>
					<td class="num nowrap">{date(a.at)} {time(a.at)}</td>
					<td>{a.actor}</td>
					<td><span class="chip act-{logKind(a.action)}">{ACTION[a.action] ?? a.action}</span></td>
					<td class="mono">{a.object}</td>
					<td class="det">
						{#if a.detail.before}
							{@const b = a.detail.before as { customer_key: string | null; status: string }}
							{@const af = a.detail.after as { customer_key: string | null; status: string }}
							<span class="pill">
								<span>{b.customer_key ?? '—'} ({b.status})</span>
								<strong>→ {af.customer_key ?? '—'} ({af.status})</strong>
							</span>
						{/if}
						{#if hashOf(a.detail)}<span class="mono chip sha" title={String(a.detail.file_hash ?? a.detail.sha256)}>{hashOf(a.detail)}…</span>{/if}
						<span class="muted">{summarize(a.detail)}</span>
					</td>
				</tr>
			{:else}
				<tr><td colspan="5" class="muted">Journal vide.</td></tr>
			{/each}
		</tbody>
	</table>
</div>

{#snippet before()}​{/snippet}

<style>
	.head {
		display: grid;
		gap: 0.3rem;
		margin-bottom: 1rem;
	}
	.kpis {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(140px, 1fr));
		gap: 0.5rem;
		margin-bottom: 0.75rem;
	}
	.kpi {
		background: var(--surface);
		border: 1px solid var(--border);
		border-radius: var(--radius-sm);
		padding: 0.65rem 0.8rem;
		display: grid;
		gap: 0.15rem;
	}
	.kpi .k {
		font-size: 1.15rem;
		font-weight: 600;
	}
	.kpi .kl {
		font-size: 0.74rem;
		color: var(--text-3);
	}
	.empty-kpis {
		margin-bottom: 0.75rem;
	}
	.ok {
		color: var(--match);
	}
	.ko {
		color: var(--red);
	}
	.grid {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: 0.75rem;
	}
	.pad {
		padding: 1.1rem 1.25rem;
		display: grid;
		gap: 0.6rem;
		align-content: start;
	}
	dl {
		display: grid;
		grid-template-columns: auto 1fr;
		gap: 0.3rem 1rem;
		margin: 0;
		font-size: 0.9rem;
	}
	dt {
		color: var(--text-2);
	}
	dd {
		margin: 0;
		text-align: right;
	}
	.warn {
		background: var(--amber-soft);
		border-radius: var(--radius-sm);
		padding: 0.4rem 0.7rem;
	}
	.small {
		font-size: 0.82rem;
	}
	.tables {
		margin: 0;
		padding-left: 1.1rem;
		display: grid;
		gap: 0.2rem;
	}
	.sub {
		margin: 1.25rem 0 0.6rem;
	}
	.explorer {
		gap: 0.5rem;
	}
	.tabrow {
		display: flex;
		flex-wrap: wrap;
		gap: 0.4rem;
	}
	.tab {
		display: inline-flex;
		align-items: center;
		gap: 0.4rem;
		border: 1px solid var(--border);
		background: var(--surface-2);
		color: var(--text-2);
		border-radius: var(--radius-sm);
		padding: 0.35rem 0.7rem;
		font-size: 0.78rem;
		cursor: pointer;
	}
	.tab.on {
		background: var(--action);
		border-color: var(--action);
		color: #fff;
	}
	.tab .cnt {
		font-size: 0.7rem;
		opacity: 0.8;
	}
	.note {
		margin: 0;
	}
	.wrap {
		overflow-x: auto;
	}
	table {
		width: 100%;
		border-collapse: collapse;
		font-size: 0.86rem;
	}
	th,
	td {
		padding: 0.5rem 0.75rem;
		border-bottom: 1px solid var(--border);
		text-align: left;
		vertical-align: top;
	}
	thead th {
		font-size: 0.75rem;
		color: var(--text-3);
		font-weight: 500;
	}
	.r {
		text-align: right;
	}
	.nowrap {
		white-space: nowrap;
	}
	.det {
		overflow-wrap: anywhere;
	}
	.aliases {
		font-size: 0.8rem;
	}
	.strong {
		font-weight: 600;
	}
	.chip {
		display: inline-block;
		font-size: 0.72rem;
		padding: 0.12rem 0.5rem;
		border-radius: 999px;
		white-space: nowrap;
	}
	.chip.band-confident {
		background: var(--match-soft);
		color: var(--match);
	}
	.chip.band-review,
	.chip.band-unmatched {
		background: var(--surface-2);
		border: 1px solid var(--border);
	}
	.chip.band-not_customer,
	.chip.band-event {
		background: var(--red-soft, #fee2e2);
		color: var(--red);
	}
	.chip.st {
		background: var(--surface-2);
		border: 1px solid var(--border);
	}
	.chip.sha {
		background: var(--surface-2);
		border: 1px solid var(--border);
	}
	.metarow {
		grid-template-columns: 1fr auto;
		align-items: center;
	}
	.meta {
		font-size: 0.84rem;
	}
	.acts {
		display: flex;
		gap: 0.45rem;
	}
	.console {
		background: var(--console-bg);
		color: var(--console-text);
		border: 1px solid var(--console-border);
		border-radius: var(--radius-sm);
		overflow: hidden;
		margin-bottom: 0.75rem;
	}
	.cbar {
		display: flex;
		justify-content: space-between;
		gap: 1rem;
		flex-wrap: wrap;
		padding: 0.45rem 0.75rem;
		background: var(--console-surface);
		border-bottom: 1px solid var(--console-border);
		font-size: 0.75rem;
	}
	.muted-c {
		color: var(--console-muted);
	}
	.clines {
		padding: 0.55rem 0.75rem;
		display: grid;
		gap: 0.25rem;
		max-height: 240px;
		overflow: auto;
		font-size: 0.76rem;
		line-height: 1.4;
	}
	.cline {
		display: flex;
		flex-wrap: wrap;
		gap: 0.45rem;
		align-items: baseline;
	}
	.cidx {
		color: var(--console-muted);
		flex: none;
	}
	.cproc {
		color: var(--console-violet);
		flex: none;
	}
	.cmod {
		color: var(--console-amber);
		font-weight: 500;
		flex: none;
	}
	.cout {
		color: var(--console-text);
		overflow-wrap: anywhere;
		flex: 1 1 14rem;
	}
	.cms {
		color: var(--console-muted);
		margin-left: auto;
	}
	.journal {
		display: grid;
		gap: 0.6rem;
		padding: 1rem 1.25rem;
	}
	.chips {
		display: flex;
		flex-wrap: wrap;
		gap: 0.4rem;
	}
	.chipbtn {
		border: 1px solid var(--border);
		background: var(--surface-2);
		color: var(--text-2);
		border-radius: 999px;
		padding: 0.28rem 0.75rem;
		font-size: 0.78rem;
		cursor: pointer;
	}
	.chipbtn.on {
		background: var(--action);
		border-color: var(--action);
		color: #fff;
	}
	.chip.act-collect {
		background: var(--console-surface);
		color: var(--action);
	}
	.chip.act-import {
		background: var(--match-soft);
		color: var(--match);
	}
	.chip.act-engine {
		background: var(--amber-soft);
		color: var(--match);
	}
	.chip.act-decision {
		background: var(--surface-2);
		border: 1px solid var(--border);
	}
	.chip.act-export {
		background: var(--surface-2);
		border: 1px solid var(--border);
	}
	.pill {
		display: inline-flex;
		gap: 0.35rem;
		align-items: baseline;
		background: var(--surface-2);
		border-radius: var(--radius-sm);
		padding: 0.15rem 0.5rem;
		font-size: 0.78rem;
	}
	@media (max-width: 900px) {
		.grid {
			grid-template-columns: 1fr;
		}
		.metarow {
			grid-template-columns: 1fr;
		}
	}
</style>
