<script lang="ts">
	import { invalidate } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, ApiError } from '#lib/api.js';
	import GatePanel from '#lib/components/GatePanel.svelte';
	import RouteBadge from '#lib/components/RouteBadge.svelte';
	import RustOnly from '#lib/components/RustOnly.svelte';
	import { jobStream } from '#lib/jobs.svelte.js';
	import { getSession } from '#lib/session.svelte.js';
	import { toasts } from '#lib/toast.svelte.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	const session = getSession();

	$effect(() => jobStream.subscribe(() => invalidate('app:catalog')));

	async function remap(id: string, cls: string) {
		try {
			await api.remap(id, cls, session.role.id);
			toasts.push('Correspondance corrigée (décision administrateur)');
			await invalidate('app:catalog');
		} catch (e) {
			toasts.push(e instanceof ApiError ? e.message : 'Échec', 'error');
		}
	}
	const COUNT: Record<string, string> = {
		sources: 'Sources', approved: 'Approuvées', envelopes: 'Enregistrements en zone de transit', events: 'Événements de processus',
		crosswalk: 'Liens d’identité inter-sources', cached_schemas: 'Schémas classés (cache)'
	};
	const STATUS: Record<string, string> = { pending: 'En attente', running: 'En cours', validated: 'Validé', ready: 'Prêt', failed: 'Échec', needs_human: 'Revue humaine' };
</script>

<svelte:head><title>Catalogue · MatchPay</title></svelte:head>

<header class="head">
	<p class="eyebrow-text">Plateforme BI sémantique</p>
	<h1>Catalogue des sources et correspondances</h1>
	<p class="muted">Chaque source est classée une fois par schéma (jamais ligne par ligne), puis rangée dans sa table canonique (SCF, REA), avec sa traçabilité.</p>
	<a class="btn ghost sm" href={resolve('/audit')}>Données, contrôles et journal d’audit →</a>
</header>

<GatePanel catalogLink={false} />

{#if data.catalog === null}
	<RustOnly what="Catalogue" />
{:else if data.catalog}
	<section class="counts">
		{#each Object.entries(data.catalog.counts) as [k, v] (k)}
			<div class="card stat"><span class="num big">{v}</span><span class="muted small">{COUNT[k] ?? k}</span></div>
		{/each}
	</section>

	<section class="card pad">
		<h2>Correspondances</h2>
		{#if data.catalog.sources.length === 0}
			<p class="muted">Lancez une analyse ci-dessus.</p>
		{:else}
			<div class="table-wrap">
				<table class="stack">
					<thead><tr><th>Source</th><th>Classe</th><th>Confiance / route</th><th>Table canonique</th><th>Champs</th><th>Corriger</th></tr></thead>
					<tbody>
						{#each data.catalog.sources as s (s.source_id)}
							<tr>
								<td data-label="Source"><span class="label-text">{s.detail?.name ?? s.location}</span>{#if s.approved}<span class="ok small"> · approuvée</span>{/if}</td>
								<td data-label="Classe" class="mono">{s.source_class}</td>
								<td data-label="Confiance"><RouteBadge route={s.route} p={s.confidence} /> <span class="muted small">{s.decided_by}</span></td>
								<td data-label="Table" class="mono">{s.target_table || '—'}</td>
								<td data-label="Champs" class="small mono">{Object.entries(s.field_map ?? {}).map(([k, v]) => `${k}←${v}`).join(' · ') || '—'}</td>
								<td data-label="Corriger">
									<select aria-label="Classe" value={s.source_class} onchange={(e) => remap(s.source_id, e.currentTarget.value)}>
										<option value="noise">noise (ignorer)</option>
										{#each data.ontology?.concepts ?? [] as c (c.id)}<option value={c.id}>{c.id} → {c.canonical_table}</option>{/each}
									</select>
								</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
		{/if}
	</section>

	<section class="grid">
		<div class="card pad">
			<h2>Tâches Système 2 {#if jobStream.connected}<span class="live small">● en direct</span>{/if}</h2>
			{#if (data.jobs?.jobs ?? []).length === 0}
				<p class="muted">Aucune tâche.</p>
			{:else}
				<ul class="jobs">
					{#each data.jobs?.jobs ?? [] as j (j.job_id)}
						<li>
							<span class="mono small">{j.job_type}</span>
							<span class={['st', j.status]}>{STATUS[j.status] ?? j.status}</span>
							<span class="muted small">{j.decided_by || '…'}{j.error ? ` · ${j.error}` : ''}</span>
						</li>
					{/each}
				</ul>
			{/if}
		</div>
		<div class="card pad">
			<h2>Ontologie (SCF, Loi 07-11)</h2>
			<ul class="acc small">
				{#each data.ontology?.scf_accounts ?? [] as a (a.code)}
					<li><span class="mono">{a.code}</span> {a.label_fr} <span class="muted">→ {a.tables.join(', ')}</span></li>
				{/each}
			</ul>
		</div>
	</section>
{/if}

<style>
	.head {
		margin-bottom: 1.2rem;
	}
	h1 {
		margin: 0.2rem 0;
	}
	h2 {
		font-size: 1.05rem;
		margin: 0 0 0.6rem;
	}
	.pad {
		padding: 1.1rem 1.2rem;
		margin-top: 1rem;
	}
	.counts {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(150px, 1fr));
		gap: 0.7rem;
		margin-top: 1rem;
	}
	.stat {
		padding: 0.8rem 1rem;
		display: flex;
		flex-direction: column;
	}
	.big {
		font-size: 1.5rem;
		font-weight: 600;
	}
	.small {
		font-size: 0.83rem;
	}
	.ok,
	.live {
		color: var(--green);
	}
	.grid {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(min(320px, 100%), 1fr));
		gap: 1rem;
	}
	.table-wrap {
		overflow-x: auto;
	}
	table {
		width: 100%;
		border-collapse: collapse;
		font-size: 0.88rem;
	}
	th,
	td {
		text-align: left;
		padding: 0.45rem 0.5rem;
		border-bottom: 1px solid var(--border);
	}
	select {
		max-width: 14rem;
		padding: 0.25rem;
		border: 1px solid var(--border-strong);
		border-radius: var(--radius-sm);
		background: var(--surface);
	}
	.jobs,
	.acc {
		list-style: none;
		padding: 0;
		margin: 0;
		max-height: 320px;
		overflow: auto;
	}
	.jobs li,
	.acc li {
		padding: 0.3rem 0;
		border-bottom: 1px solid var(--border);
		display: flex;
		gap: 0.5rem;
		flex-wrap: wrap;
	}
	.st {
		font-size: 0.78rem;
		padding: 0 0.4rem;
		border-radius: 999px;
		background: var(--surface-2);
	}
	.st.ready,
	.st.validated {
		color: var(--green);
	}
	.st.failed {
		color: var(--red);
	}
	.st.needs_human {
		color: var(--amber);
	}
</style>
