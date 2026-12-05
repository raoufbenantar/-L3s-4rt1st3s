<script lang="ts">
	import GatePanel from '#lib/components/GatePanel.svelte';
	import VpsOperationPanel from '#lib/components/VpsOperationPanel.svelte';
	import { api, ApiError, type Scan, type ScanCandidate } from '#lib/api.js';
	import { getSession } from '#lib/session.svelte.js';
	import { toasts } from '#lib/toast.svelte.js';
	import { resolve } from '$app/paths';
	import { goto, refreshAll } from '$app/navigation';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	const session = getSession();

	let busy = $state<string | null>(null);
	let problems = $state<string[]>([]);
	let error = $state('');
	let files = $state<{ statement: File | null; invoices: File | null; customers: File | null }>({
		statement: null,
		invoices: null,
		customers: null
	});
	let profile = $state('');
	const ready = $derived(!!(files.statement && files.invoices && files.customers));

	async function finish(runAfter: boolean) {
		if (runAfter) await api.run(session.role.id);
		await refreshAll();
		toasts.push(runAfter ? 'Import et rapprochement terminés' : 'Import terminé');
		goto(resolve(runAfter ? '/review' : '/'));
	}

	async function demo(id: string) {
		busy = id;
		error = '';
		problems = [];
		try {
			await api.importDemo(id);
			await finish(true);
		} catch (e) {
			error = e instanceof ApiError ? e.message : 'Import impossible';
			problems = e instanceof ApiError ? e.problems : [];
		} finally {
			busy = null;
		}
	}

	async function upload(event: SubmitEvent) {
		event.preventDefault();
		if (!ready) return;
		busy = 'upload';
		error = '';
		problems = [];
		const form = new FormData();
		form.append('statement', files.statement!);
		form.append('invoices', files.invoices!);
		form.append('customers', files.customers!);
		form.append('profile', profile);
		try {
			await api.importFiles(form);
			await finish(true);
		} catch (e) {
			error = e instanceof ApiError ? e.message : 'Import impossible';
			problems = e instanceof ApiError ? e.problems : [];
		} finally {
			busy = null;
		}
	}

	// Collection engine: scan the allowlisted folders, classify from headers, admin approves.
	let scan = $state<Scan | null>(null);
	let pick = $state<{ bank_statement: string; invoices: string; customers: string }>({ bank_statement: '', invoices: '', customers: '' });
	const KIND: Record<string, string> = {
		bank_statement: 'Relevé bancaire',
		invoices: 'Factures',
		customers: 'Clients',
		document_pdf: 'Document PDF',
		image: 'Image',
		unknown: 'Non reconnu'
	};
	const canApprove = $derived(!!(pick.bank_statement && pick.invoices && pick.customers));
	let collectOn = $derived(data.collect.enabled);

	async function toggleCollect() {
		busy = 'switch';
		try {
			const st = await api.switchSources(!collectOn, session.role.id);
			collectOn = st.enabled;
			if (!st.enabled) scan = null;
			toasts.push(st.enabled ? 'Collecte réactivée' : 'Collecte coupée : aucun dossier ne sera lu', st.enabled ? 'ok' : 'info');
		} catch (e) {
			toasts.push(e instanceof ApiError ? e.message : 'Échec', 'error');
		} finally {
			busy = null;
		}
	}

	async function runScan() {
		busy = 'scan';
		error = '';
		try {
			scan = await api.scan(session.role.id);
			pick = {
				bank_statement: scan.proposal.bank_statement ?? '',
				invoices: scan.proposal.invoices ?? '',
				customers: scan.proposal.customers ?? ''
			};
		} catch (e) {
			error = e instanceof ApiError ? e.message : 'Analyse impossible';
		} finally {
			busy = null;
		}
	}

	async function approve() {
		busy = 'approve';
		error = '';
		problems = [];
		try {
			await api.approveSources({ statement: pick.bank_statement, invoices: pick.invoices, customers: pick.customers, user: session.role.id });
			await finish(true);
		} catch (e) {
			error = e instanceof ApiError ? e.message : 'Import impossible';
			problems = e instanceof ApiError ? e.problems : [];
		} finally {
			busy = null;
		}
	}

	function choose(c: ScanCandidate) {
		if (!c.ingestible) return;
		if (c.kind === 'bank_statement' || c.kind === 'invoices' || c.kind === 'customers') pick[c.kind] = c.id;
	}

	const slots = [
		{ key: 'statement', title: 'Relevé bancaire', hint: 'CSV exporté de la banque. Le profil est détecté depuis l’en-tête.' },
		{ key: 'invoices', title: 'Factures ouvertes', hint: 'invoice_no, customer_key, date, due_date, amount, residual' },
		{ key: 'customers', title: 'Clients', hint: 'customer_key, name, aliases (séparés par |), ref' }
	] as const;
</script>

<svelte:head><title>Sources · MatchPay</title></svelte:head>

<header class="head">
	<p class="eyebrow-text">Moteur de collecte</p>
	<h1>Sources de données</h1>
	<p class="muted">Les fichiers sont lus sur cette machine, en lecture seule. Rien n’est envoyé à l’extérieur.</p>
</header>

<section class="card pad engine">
	<div class="ehead">
		<div>
			<h2>Trouver les données sur cette machine</h2>
			<p class="muted">
				Le moteur parcourt uniquement les dossiers autorisés (<span class="mono">config/sources.yaml</span>), lit la première ligne de chaque
				fichier pour le reconnaître, et propose. Rien n’est importé sans votre validation.
			</p>
		</div>
		<div class="ebtns">
			<button class="btn primary" onclick={runScan} disabled={!!busy || !collectOn}>{busy === 'scan' ? 'Analyse…' : scan ? 'Analyser à nouveau' : 'Analyser les dossiers autorisés'}</button>
			<button class={['btn', 'sm', collectOn ? 'danger' : '']} onclick={toggleCollect} disabled={!!busy || !data.collect.config_enabled}>
				{collectOn ? 'Couper la collecte' : 'Réactiver la collecte'}
			</button>
		</div>
	</div>
	{#if !collectOn}
		<p class="off-note">Collecte coupée{data.collect.config_enabled ? '' : ' dans la configuration'} : aucun dossier n’est lu, rien n’est importé. Action journalisée.</p>
	{/if}
	{#if scan}
		<p class="muted small">{scan.scanned} fichiers analysés en {scan.seconds} s · dossiers : <span class="mono">{scan.roots.join(', ')}</span></p>
		<div class="wrap">
			<table>
				<thead>
					<tr><th scope="col">Fichier</th><th scope="col">Reconnu comme</th><th scope="col" class="r">Confiance</th><th scope="col">Pourquoi</th><th scope="col">Choisi</th></tr>
				</thead>
				<tbody>
					{#each scan.candidates as c (c.id)}
						{@const chosen = Object.values(pick).includes(c.id)}
						<tr class={{ off: !c.ingestible, chosen }} onclick={() => choose(c)}>
							<td><span class="fname">{c.name}</span><span class="muted small">{c.folder}</span><span class={['kind', 'kind-m', c.kind]}>{KIND[c.kind] ?? c.kind}</span></td>
							<td><span class={['kind', c.kind]}>{KIND[c.kind] ?? c.kind}</span></td>
							<td class="r num">{Math.round(c.confidence * 100)} %</td>
							<td class="small">{c.reason}</td>
							<td>{#if chosen}<span class="ok">✓ choisi</span>{:else if c.ingestible}<button class="btn sm">Choisir</button>{:else}<span class="muted small">—</span>{/if}</td>
						</tr>
					{/each}
				</tbody>
			</table>
		</div>
		<div class="actions">
			<button class="btn primary" onclick={approve} disabled={!canApprove || !!busy}>{busy === 'approve' ? 'Import…' : 'Approuver ces 3 sources et rapprocher'}</button>
			<span class="muted small">Google Sheets : exporté en .xlsx ou .csv dans un dossier autorisé, il est pris en charge. Connexion directe Drive et lecture des PDF : prochaines versions.</span>
		</div>
	{/if}
</section>

<div class="gate-slot"><GatePanel /></div>

{#if data.vpsProof?.available}
	<VpsOperationPanel vps={data.vpsProof} busy={busy === 'vps'} onLoadVps={() => demo('vps')} />
{/if}

{#if error}
	<div class="alert" role="alert">
		<strong>{error}</strong>
		{#if problems.length}
			<ul>{#each problems.slice(0, 8) as p, i (i)}<li>{p}</li>{/each}</ul>
		{/if}
		<p class="muted">Le fichier n’a pas été chargé. Corrigez-le puis réessayez.</p>
	</div>
{/if}

<section class="grid">
	<div class="card pad">
		<h2>Jeux de démonstration</h2>
		<p class="muted">Données <strong>synthétiques</strong>, générées par <code>eval/generate.py</code>. Deux formats de banque différents pour montrer que rien n’est codé en dur.</p>
		<ul class="demos">
			{#each data.datasets as d (d.id)}
				<li>
					<div>
						<strong>{d.title}</strong>
						<span class="mono muted">data/{d.id}/</span>
					</div>
					<button class="btn primary sm" disabled={!d.available || !!busy} onclick={() => demo(d.id)}>
						{busy === d.id ? 'Chargement…' : 'Charger et rapprocher'}
					</button>
				</li>
			{/each}
		</ul>
	</div>

	<form class="card pad" onsubmit={upload}>
		<h2>Vos fichiers</h2>
		{#each slots as s (s.key)}
			<label class={['drop', { has: files[s.key] }]}>
				<input
					type="file"
					accept=".csv,text/csv"
					onchange={(e) => (files[s.key] = e.currentTarget.files?.[0] ?? null)}
				/>
				<span class="t">{s.title}</span>
				<span class="h">{files[s.key]?.name ?? s.hint}</span>
			</label>
		{/each}
		<label class="field">
			<span>Profil banque</span>
			<select bind:value={profile}>
				<option value="">Détection automatique</option>
				{#each data.profiles as p (p)}<option value={p}>{p}</option>{/each}
			</select>
		</label>
		<button class="btn primary" type="submit" disabled={!ready || !!busy}>{busy === 'upload' ? 'Import…' : 'Importer et rapprocher'}</button>
		<p class="muted small">Contrôles à l’import : colonnes, dates, montants (centimes exacts), lignes identiques signalées, réimport du même fichier détecté.</p>
	</form>
</section>

<style>
	.gate-slot {
		margin: 1rem 0;
	}
	.head {
		margin-bottom: 1.25rem;
		display: grid;
		gap: 0.3rem;
	}
	.grid {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: 0.75rem;
		align-items: start;
	}
	.pad {
		padding: 1.2rem 1.25rem;
		display: grid;
		gap: 0.8rem;
	}
	.demos {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.5rem;
	}
	.demos li {
		display: flex;
		justify-content: space-between;
		align-items: center;
		gap: 1rem;
		padding: 0.75rem;
		border: 1px solid var(--border);
		border-radius: var(--radius-sm);
	}
	.demos li div {
		display: grid;
	}
	.drop {
		position: relative;
		display: grid;
		gap: 0.15rem;
		padding: 0.8rem 0.9rem;
		border: 1.5px dashed var(--border-strong);
		border-radius: var(--radius-sm);
		cursor: pointer;
	}
	.drop:hover {
		border-color: var(--green-2);
	}
	.drop.has {
		border-style: solid;
		border-color: var(--green);
		background: var(--green-soft);
	}
	.drop input {
		position: absolute;
		inset: 0;
		opacity: 0;
		cursor: pointer;
	}
	.drop:focus-within {
		box-shadow: var(--focus);
	}
	.t {
		font-weight: 600;
	}
	.h {
		font-size: 0.82rem;
		color: var(--text-3);
		overflow-wrap: anywhere;
	}
	.field {
		display: grid;
		gap: 0.3rem;
		font-size: 0.88rem;
	}
	.field select {
		padding: 0.45rem;
		border-radius: var(--radius-sm);
		border: 1px solid var(--border-strong);
		background: var(--surface);
	}
	.alert {
		border: 1px solid color-mix(in srgb, var(--red) 40%, var(--border));
		background: var(--red-soft);
		color: var(--text);
		border-radius: var(--radius);
		padding: 0.9rem 1.1rem;
		margin-bottom: 1rem;
		display: grid;
		gap: 0.4rem;
	}
	.alert ul {
		margin: 0;
		padding-left: 1.2rem;
		font-size: 0.88rem;
	}
	.small {
		font-size: 0.8rem;
	}
	code {
		font-family: var(--font-mono);
		font-size: 0.85em;
	}
	.engine {
		margin-bottom: 0.9rem;
		border-top: 4px solid #8b5cf6;
	}
	.ehead {
		display: flex;
		justify-content: space-between;
		align-items: flex-start;
		gap: 1rem;
		flex-wrap: wrap;
	}
	.ebtns {
		display: flex;
		flex-direction: column;
		align-items: flex-end;
		gap: 0.4rem;
	}
	.off-note {
		background: var(--red-soft);
		color: var(--red);
		border-radius: var(--radius-sm);
		padding: 0.5rem 0.8rem;
		font-size: 0.88rem;
	}
	.ehead > div {
		display: grid;
		gap: 0.3rem;
		max-width: 760px;
	}
	.engine .wrap {
		overflow-x: auto;
		border: 1px solid var(--border);
		border-radius: var(--radius-sm);
	}
	.engine table {
		width: 100%;
		border-collapse: collapse;
		font-size: 0.88rem;
	}
	.engine th,
	.engine td {
		padding: 0.5rem 0.7rem;
		border-bottom: 1px solid var(--border);
		text-align: left;
		vertical-align: middle;
	}
	.engine thead th {
		font-size: 0.75rem;
		color: var(--text-3);
		font-weight: 500;
	}
	.engine tbody tr {
		cursor: pointer;
	}
	.engine tr.off {
		cursor: default;
		color: var(--text-3);
	}
	.engine tr.chosen {
		background: var(--green-soft);
	}
	.engine .r {
		text-align: right;
	}
	.fname {
		display: block;
		font-weight: 500;
		overflow-wrap: anywhere;
	}
	.kind {
		font-size: 0.76rem;
		border-radius: 8px;
		padding: 0.05rem 0.5rem;
		background: var(--grey-soft);
		color: var(--grey);
		white-space: nowrap;
	}
	.kind.bank_statement,
	.kind.invoices,
	.kind.customers {
		background: var(--green-soft);
		color: var(--green);
	}
	.ok {
		color: var(--match);
		font-weight: 600;
		white-space: nowrap;
	}
	.actions {
		display: flex;
		gap: 1rem;
		align-items: center;
		flex-wrap: wrap;
	}
	.kind-m {
		display: none;
	}
	@media (max-width: 600px) {
		.engine th:nth-child(2),
		.engine td:nth-child(2),
		.engine th:nth-child(4),
		.engine td:nth-child(4),
		.engine th:nth-child(3),
		.engine td:nth-child(3) {
			display: none;
		}
		.fname {
			overflow-wrap: anywhere;
		}
		.kind-m {
			display: inline-block;
			margin-top: 0.25rem;
		}
		.engine td:first-child .small {
			display: block;
		}
	}
	@media (max-width: 900px) {
		.grid {
			grid-template-columns: 1fr;
		}
	}
</style>
