<script lang="ts">
	import { date, time } from '#lib/format.js';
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
</script>

<svelte:head><title>Données · MatchPay</title></svelte:head>

<header class="head">
	<p class="eyebrow-text">Plateforme BI</p>
	<h1>Données organisées, qualité et journal</h1>
	<p class="muted">Chaque import, rapprochement, décision et export est enregistré (append-only). Les tables sont lisibles par Power BI, Metabase ou Excel.</p>
</header>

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

<h2 class="sub">Journal d’audit</h2>
<div class="card wrap">
	<table>
		<thead>
			<tr><th scope="col">Quand</th><th scope="col">Qui</th><th scope="col">Action</th><th scope="col">Objet</th><th scope="col">Détail</th></tr>
		</thead>
		<tbody>
			{#each data.audit as a, i (i)}
				<tr>
					<td class="num nowrap">{date(a.at)} {time(a.at)}</td>
					<td>{a.actor}</td>
					<td>{ACTION[a.action] ?? a.action}</td>
					<td class="mono">{a.object}</td>
					<td class="det">
						{#if a.detail.before}
							{@const b = a.detail.before as { customer_key: string | null; status: string }}
							{@const af = a.detail.after as { customer_key: string | null; status: string }}
							<span>{b.customer_key ?? '—'} ({b.status}) → <strong>{af.customer_key ?? '—'} ({af.status})</strong></span>
						{/if}
						<span class="muted">{summarize(a.detail)}</span>
					</td>
				</tr>
			{:else}
				<tr><td colspan="5" class="muted">Journal vide.</td></tr>
			{/each}
		</tbody>
	</table>
</div>

<style>
	.head {
		display: grid;
		gap: 0.3rem;
		margin-bottom: 1rem;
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
		font-size: 0.74rem;
		text-transform: uppercase;
		letter-spacing: 0.04em;
		color: var(--text-3);
		font-weight: 500;
	}
	.nowrap {
		white-space: nowrap;
	}
	.det {
		display: grid;
		gap: 0.15rem;
		overflow-wrap: anywhere;
	}
	@media (max-width: 900px) {
		.grid {
			grid-template-columns: 1fr;
		}
	}
</style>
