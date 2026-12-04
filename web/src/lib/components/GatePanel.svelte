<script lang="ts">
	// Dynamic Discovery Gate: header-only scan, signed manifest, per-source approval (lazy connectors).
	import { onMount } from 'svelte';
	import { resolve } from '$app/paths';
	import { api, ApiError, type GateState } from '#lib/api.js';
	import { getSession } from '#lib/session.svelte.js';
	import { toasts } from '#lib/toast.svelte.js';
	import RouteBadge from './RouteBadge.svelte';
	import RustOnly from './RustOnly.svelte';

	let { catalogLink = true }: { catalogLink?: boolean } = $props();
	const session = getSession();
	let gate = $state<GateState | null | undefined>(undefined);
	let busy = $state(false);

	async function refresh() {
		try {
			gate = await api.gate();
		} catch (e) {
			gate = null;
			toasts.push(e instanceof ApiError ? e.message : 'Échec', 'error');
		}
	}
	onMount(() => {
		refresh();
	});

	async function scan() {
		busy = true;
		try {
			const r = await api.gateScan(session.role.id);
			toasts.push(`${r.manifest.sources.length} sources trouvées en ${r.manifest.seconds} s · ${r.jobs.length} tâche(s) Système 2`);
			await refresh();
		} catch (e) {
			toasts.push(e instanceof ApiError ? e.message : 'Échec', 'error');
		} finally {
			busy = false;
		}
	}

	async function toggle(id: string, approved: boolean) {
		try {
			const r = await api.gateApprove(id, approved, session.role.id);
			toasts.push(approved ? (r.connector_running ? 'Source approuvée, connecteur démarré' : 'Source approuvée (pas de connecteur pour ce type)') : 'Connecteur arrêté', 'ok');
			await refresh();
		} catch (e) {
			toasts.push(e instanceof ApiError ? e.message : 'Échec', 'error');
		}
	}
	const KIND: Record<string, string> = { tabular_fs: 'Fichier', log_tailer: 'Journal', sqlite_journal: 'SQLite', document: 'Document' };
</script>

{#if gate === null}
	<RustOnly what="Passerelle de découverte" />
{:else if gate}
	<section class="card pad gate">
		<div class="row">
			<div>
				<h2>Passerelle de découverte</h2>
				<p class="muted small">
					Lecture des en-têtes seulement (≤ 2 Ko). Rien n’est ingéré avant votre approbation, source par source.
					IA : Système 1 {gate.ai.system1.enabled ? 'actif' : 'désactivé (règles)'} · Système 2 {gate.ai.system2.enabled ? 'actif' : 'désactivé (règles)'}.
				</p>
			</div>
			<div class="acts">
				{#if catalogLink}<a class="btn ghost sm" href={resolve('/catalog')}>Catalogue →</a>{/if}
				<button class="btn primary" onclick={scan} disabled={busy || !gate.collection_enabled}>{busy ? 'Analyse…' : 'Analyser'}</button>
			</div>
		</div>
		{#if !gate.collection_enabled}<p class="warn">Collecte coupée par l’administrateur.</p>{/if}
		{#if gate.manifest}
			<p class="muted small mono">
				Manifeste {gate.manifest.manifest_id} · {gate.manifest.scanned} fichiers · signé {gate.manifest.signature.slice(0, 12)}…
			</p>
			<div class="ports">
				{#each gate.manifest.ports as p (p.host + p.port)}
					<span class={['port', p.open && 'open']}>{p.service} {p.host}:{p.port} {p.open ? 'ouvert' : 'fermé'}</span>
				{/each}
			</div>
			<div class="table-wrap">
				<table class="stack">
					<thead>
						<tr><th>Source</th><th>Type</th><th>Classe</th><th>Décision</th><th>Table</th><th>Enregistrements</th><th></th></tr>
					</thead>
					<tbody>
						{#each gate.manifest.sources as s (s.source_id)}
							{@const live = gate.live[s.source_id]}
							<tr>
								<td data-label="Source"><span class="label-text">{s.name}</span>{#if s.contains_pii}<span class="pii" title="Données personnelles restreintes détectées"> PII</span>{/if}</td>
								<td data-label="Type">{KIND[s.connector_kind] ?? s.connector_kind}</td>
								<td data-label="Classe" class="mono">{live?.source_class ?? s.source_class}</td>
								<td data-label="Décision"><RouteBadge route={live?.route ?? s.route} p={s.confidence} /> <span class="muted small">{live?.decided_by ?? s.decided_by}</span></td>
								<td data-label="Table" class="mono">{s.target_table || '—'}</td>
								<td data-label="Enregistrements" class="num">{live?.records ?? 0}{#if gate.running[s.source_id]} <span class="run" title="Connecteur en cours">●</span>{/if}</td>
									<td data-label="Action">
									{#if s.connector_kind === 'document'}
										<span class="muted small">OCR non disponible</span>
									{:else if (live?.source_class ?? s.source_class) === 'noise'}
										<span class="muted small">ignorée (hors périmètre)</span>
									{:else if live?.approved}
										<button class="btn sm" onclick={() => toggle(s.source_id, false)}>Arrêter</button>
									{:else}
										<button class="btn sm" onclick={() => toggle(s.source_id, true)}>Approuver</button>
									{/if}
								</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
		{:else}
			<p class="muted">Aucune analyse encore.</p>
		{/if}
	</section>
{/if}

<style>
	.gate {
		padding: 1.1rem 1.2rem;
	}
	.acts {
		display: flex;
		gap: 0.4rem;
		flex-wrap: wrap;
		justify-content: flex-end;
	}
	.row {
		flex-wrap: wrap;
		display: flex;
		justify-content: space-between;
		gap: 1rem;
		align-items: start;
	}
	h2 {
		margin: 0 0 0.2rem;
		font-size: 1.05rem;
	}
	.small {
		font-size: 0.85rem;
	}
	.warn {
		color: var(--amber);
	}
	.ports {
		display: flex;
		flex-wrap: wrap;
		gap: 0.4rem;
		margin: 0.5rem 0 0.8rem;
	}
	.port {
		font-size: 0.78rem;
		padding: 0.1rem 0.5rem;
		border: 1px dashed var(--border-strong);
		border-radius: 999px;
		color: var(--text-3);
	}
	.port.open {
		border-style: solid;
		color: var(--green);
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
		vertical-align: middle;
	}
	th {
		font-weight: 600;
		color: var(--text-2);
	}
	.pii {
		color: var(--red);
		font-size: 0.75rem;
		font-weight: 600;
	}
	.run {
		color: var(--green);
	}
</style>
