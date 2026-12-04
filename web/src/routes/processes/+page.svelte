<script lang="ts">
	import { invalidate } from '$app/navigation';
	import { api, ApiError, type ReportItem } from '#lib/api.js';
	import RustOnly from '#lib/components/RustOnly.svelte';
	import { jobStream } from '#lib/jobs.svelte.js';
	import { getSession } from '#lib/session.svelte.js';
	import { toasts } from '#lib/toast.svelte.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	const session = getSession();
	let busy = $state(false);
	let host = $state('');

	$effect(() => jobStream.subscribe((e) => e.job_type === 'process_report' && invalidate('app:reports')));

	async function act(fn: () => Promise<unknown>, ok: string) {
		busy = true;
		try {
			await fn();
			toasts.push(ok);
			await invalidate('app:reports');
		} catch (e) {
			toasts.push(e instanceof ApiError ? e.message : 'Échec', 'error');
		} finally {
			busy = false;
		}
	}
	const mine = () => act(() => api.mine(session.role.id), 'Analyse lancée : les rapports arrivent au fil des tâches');
	const shadow = () => act(() => api.evaluateShadow(session.role.id), 'Comparaison en mode fantôme enregistrée');
	const activate = (r: ReportItem, action: 'shadow' | 'live' | 'pause' | 'reject' | 'accept') =>
		act(() => api.activate(r.report.report_id, action, session.role.id), 'Statut mis à jour');
	const consent = () => act(() => api.consent(host, true, 'poste consenti', session.role.id), `Consentement enregistré pour ${host}`);

	const STATUS: Record<string, string> = { proposed: 'Proposé', shadow: 'Mode fantôme', live: 'Actif', paused: 'En pause', rejected: 'Rejeté', accepted: 'File adoptée' };
	const FRICTION: Record<string, string> = {
		redundant_reentry: 'Ressaisie redondante', deterministic_sync: 'Synchronisation déterministe', manual_reconciliation: 'Rapprochement manuel',
		repetitive_approval_chain: 'Chaîne d’approbations', genuine_judgment: 'Jugement réel', normal: 'Normal'
	};
</script>

<svelte:head><title>Processus · MatchPay</title></svelte:head>

<header class="head">
	<p class="eyebrow-text">Agent de processus modulaires</p>
	<h1>Clics inutiles et ressaisies détectés</h1>
	<p class="muted">
		Les traces sont reconstruites depuis les journaux ERP, les fichiers partagés et la télémétrie consentie. Deux formats seulement :
		A (entièrement automatisable, validé par un essai à blanc) ou B (humain conservé, clics réduits de 70 à 90 %).
		Aucune automatisation silencieuse : mode fantôme de 14 jours, puis activation par un administrateur.
	</p>
	<div class="actions">
		<button class="btn primary" onclick={mine} disabled={busy || data.reports === null}>Analyser les processus</button>
		<button class="btn" onclick={shadow} disabled={busy || data.reports === null}>Comparer les pipelines en mode fantôme</button>
	</div>
</header>

{#if data.reports === null}
	<RustOnly what="Agent de processus" />
{:else if data.reports}
	<p class="muted small">{data.reports.events} événements de processus enregistrés.</p>
	{#if data.reports.reports.length === 0}
		<div class="card pad"><p class="muted">Aucun rapport. Approuvez des journaux ERP dans le catalogue ou recueillez de la télémétrie consentie, puis lancez l’analyse.</p></div>
	{/if}
	<div class="reports">
		{#each data.reports.reports as r (r.report.report_id)}
			{@const rep = r.report.payload.report}
			{@const c = r.report.payload.cluster}
			<article class={['card pad', rep.format]}>
				<div class="top">
					<span class="fmt">{rep.format === 'fully_automatable' ? 'Format A · automatisable' : 'Format B · humain + file'}</span>
					<span class="status">{STATUS[r.report.status] ?? r.report.status}</span>
				</div>
				<h2 class="label-text">{c?.name ?? rep.process_name}</h2>
				<p class="muted small">
					{c?.runs_per_month ?? '?'} exécutions/mois · {Math.round(c?.median_duration_s ?? 0)} s médiane · {c?.apps?.join(', ')} ·
					{FRICTION[r.report.payload.friction?.friction_class] ?? r.report.payload.friction?.friction_class} · risque {r.report.payload.friction?.consequence_risk}
				</p>
				<p class="gain"><span class="num">{rep.estimated_hours_saved_per_month}</span> h/mois économisées</p>
				{#if rep.format === 'fully_automatable'}
					<p class="small">
						−{rep.detected_clicks_eliminated_per_run} clics par exécution · tables {rep.bi_tables_touched.join(', ')} ·
						<span class={rep.dry_run_passed ? 'ok' : 'bad'}>essai à blanc {rep.dry_run_passed ? 'réussi' : 'échoué'}</span>
					</p>
					<details><summary>Pipeline YAML généré</summary><pre class="mono">{rep.generated_yaml_pipeline}</pre></details>
					<p class="muted small">Retour arrière : {rep.rollback_strategy}</p>
					{#if r.report.status === 'shadow' || r.report.status === 'live'}
						<p class="small">Mode fantôme jusqu’au {r.report.shadow_until.slice(0, 10)} · {r.shadow.runs} comparaisons · {r.shadow.compared} lignes · {r.shadow.divergences} divergences · {r.shadow.invariant_violations} violations</p>
					{/if}
					<div class="actions">
						{#if r.report.status === 'proposed' || r.report.status === 'paused'}
							<button class="btn sm primary" disabled={busy || !rep.dry_run_passed} onclick={() => activate(r, 'shadow')}>Lancer en mode fantôme</button>
						{/if}
						{#if r.report.status === 'shadow'}
							<button class="btn sm primary" disabled={busy || r.verdict !== 'eligible_for_live'} onclick={() => activate(r, 'live')} title="Après 14 jours sans divergence">Activer</button>
						{/if}
						{#if r.report.status === 'shadow' || r.report.status === 'live'}
							<button class="btn sm" disabled={busy} onclick={() => activate(r, 'pause')}>Pause</button>
						{/if}
						<button class="btn sm ghost" disabled={busy} onclick={() => activate(r, 'reject')}>Rejeter</button>
					</div>
				{:else}
					<p class="small"><span class="num">{rep.current_clicks_per_run}</span> → <span class="num">{rep.optimized_clicks_per_run}</span> clics par exécution · seuil {rep.recommended_confidence_theta}</p>
					<p class="small">Pourquoi un humain : {rep.why_human_required}</p>
					<p class="muted small">File « {rep.proposed_review_queue.queue_name} » : {rep.proposed_review_queue.columns.join(', ')} · touches {rep.proposed_review_queue.triage_keys.join(' ')}</p>
					<div class="actions">
						{#if r.report.status === 'proposed'}<button class="btn sm primary" disabled={busy} onclick={() => activate(r, 'accept')}>Adopter la file</button>{/if}
						<button class="btn sm ghost" disabled={busy} onclick={() => activate(r, 'reject')}>Rejeter</button>
					</div>
				{/if}
				{#if r.report.payload.validation?.length}<p class="bad small">{r.report.payload.validation.join(' · ')}</p>{/if}
				<p class="muted tiny">Produit par : {r.report.payload.decided_by}</p>
			</article>
		{/each}
	</div>

	<section class="card pad consent">
		<h2>Télémétrie de poste (optionnelle)</h2>
		<p class="muted small">Uniquement sur un poste visible et consenti, pour les applications métier autorisées. Jamais de frappes clavier.</p>
		<form onsubmit={(e) => { e.preventDefault(); if (host) consent(); }}>
			<input bind:value={host} placeholder="Identifiant du poste (ex. pc-compta-01)" aria-label="Poste" />
			<button class="btn sm" disabled={busy || !host}>Enregistrer le consentement</button>
		</form>
	</section>
{/if}

<style>
	.head {
		margin-bottom: 1rem;
	}
	h1 {
		margin: 0.2rem 0;
	}
	h2 {
		font-size: 1.05rem;
		margin: 0.4rem 0;
	}
	.pad {
		padding: 1.1rem 1.2rem;
	}
	.actions {
		display: flex;
		gap: 0.5rem;
		flex-wrap: wrap;
		margin-top: 0.7rem;
	}
	.reports {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(min(360px, 100%), 1fr));
		gap: 1rem;
	}
	.fully_automatable {
		border-top: 3px solid var(--green);
	}
	.hitl_optimizable {
		border-top: 3px solid var(--blue);
	}
	.top {
		display: flex;
		justify-content: space-between;
		font-size: 0.8rem;
	}
	.fmt {
		font-weight: 600;
	}
	.status {
		color: var(--text-2);
	}
	.gain {
		font-size: 1.2rem;
		margin: 0.4rem 0;
	}
	.small {
		font-size: 0.85rem;
	}
	.tiny {
		font-size: 0.75rem;
	}
	.ok {
		color: var(--green);
	}
	.bad {
		color: var(--red);
	}
	pre {
		white-space: pre-wrap;
		background: var(--surface-2);
		padding: 0.6rem;
		border-radius: var(--radius-sm);
	}
	.consent {
		margin-top: 1rem;
	}
	form {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem;
	}
	form .btn {
		flex: 1 1 auto;
	}
	input {
		flex: 1 1 14rem;
		min-width: 0;
		padding: 0.35rem 0.5rem;
		border: 1px solid var(--border-strong);
		border-radius: var(--radius-sm);
		background: var(--surface);
	}
</style>
