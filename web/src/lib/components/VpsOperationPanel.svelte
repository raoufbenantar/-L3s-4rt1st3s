<script lang="ts">
	import type { VpsProof } from '#lib/api.js';
	import { money } from '#lib/format.js';

	let {
		vps,
		busy = false,
		onLoadVps
	}: {
		vps: VpsProof;
		busy?: boolean;
		onLoadVps: () => void;
	} = $props();

	let activeStep = $state<string>('all');
	let view = $state<'verify' | 'triage' | 'logs'>('verify');

	const meta = $derived(vps.meta);
	const channels = $derived(vps.channels ?? []);
	const candidates = $derived(vps.scan_candidates ?? []);
	const rows = $derived(vps.verification_rows ?? []);
	const steps = $derived(vps.log_steps ?? []);

	const shownSteps = $derived(activeStep === 'all' ? steps : steps.filter((s) => s.step === activeStep));

	const TRIAGE_LABEL: Record<string, string> = {
		approved: 'Approuvé',
		duplicate_overridden: 'Doublon écarté',
		decoy_refused: 'Leurre refusé',
		rejected: 'Ignoré (non ingérable)'
	};
</script>

{#if vps.available && meta}
	<section class="card pad vps-panel" id="vps-proof" aria-labelledby="vps-proof-title">
		<div class="vhead">
			<div>
				<p class="eyebrow-text">Opération d’injection VPS · eval/vps/PROOF.md</p>
				<h2 id="vps-proof-title">Preuve live : 5 canaux d’ingestion sur serveur externe → {meta.matched_ok}/{meta.matched_total} exacts</h2>
				<p class="muted small">
					Arbre désordonné créé sur <span class="mono">{meta.user}@{meta.host}:{meta.port}</span> (<span class="mono">{meta.remote_base}/demo/</span>),
					rapatrié par <span class="mono">rsync</span> dans <span class="mono">data/vps-inbox/</span>, vérifié SHA-256 des deux côtés, puis confronté à
					<span class="mono">truth_remote.json</span> (jamais scanné).
				</p>
			</div>
			<button class="btn primary sm" onclick={onLoadVps} disabled={busy}>
				{busy ? 'Chargement…' : 'Charger ce relevé VPS et rapprocher'}
			</button>
		</div>

		<div class="channels" aria-label="5 canaux de dépôt sur le VPS">
			{#each channels as ch (ch.id)}
				<article class="chcard">
					<div class="chtop">
						<span class="chname mono">{ch.label}</span>
						<span class="chcount num">{ch.files.length} fichier{ch.files.length > 1 ? 's' : ''}</span>
					</div>
					<p class="chdesc">{ch.description}</p>
					<ul class="chfiles">
						{#each ch.files.slice(0, 4) as f (f.name)}
							<li>
								<span class="mono fname">{f.name}</span>
								<span class="mono hash">{f.sha256}</span>
							</li>
						{/each}
						{#if ch.files.length > 4}
							<li class="muted tiny">+{ch.files.length - 4} autre(s) fichier(s) bruit</li>
						{/if}
					</ul>
				</article>
			{/each}
		</div>

		<div class="tabs" role="tablist" aria-label="Vues de la preuve VPS">
			<button role="tab" aria-selected={view === 'verify'} class={['tab', { on: view === 'verify' }]} onclick={() => (view = 'verify')}>
				Vérité terrain ({meta.matched_ok}/{meta.matched_total} OK)
			</button>
			<button role="tab" aria-selected={view === 'triage'} class={['tab', { on: view === 'triage' }]} onclick={() => (view = 'triage')}>
				Tri par en-tête ({meta.files_scanned} fichiers · {meta.scan_seconds} s)
			</button>
			<button role="tab" aria-selected={view === 'logs'} class={['tab', { on: view === 'logs' }]} onclick={() => (view = 'logs')}>
				Journal d’exécution brut ({steps.length} étapes)
			</button>
		</div>

		{#if view === 'verify'}
			<div class="table-wrap">
				<table class="stack">
					<thead>
						<tr>
							<th scope="col">Ligne</th>
							<th scope="col">Libellé bancaire</th>
							<th scope="col" class="r">Montant</th>
							<th scope="col">Client</th>
							<th scope="col">Factures</th>
							<th scope="col">Méthode</th>
							<th scope="col">Cas démontré</th>
							<th scope="col">Verdict</th>
						</tr>
					</thead>
					<tbody>
						{#each rows as r (r.row)}
							<tr>
								<td data-label="Ligne" class="num mono">#{r.row}</td>
								<td data-label="Libellé"><span class="label-text">{r.label}</span></td>
								<td data-label="Montant" class="r num">{money(r.amount)}</td>
								<td data-label="Client">
									{#if r.customer_key}
										<span class="mono">{r.customer_key}</span>
										<span class="muted small">{r.customer_name}</span>
									{:else}
										<span class="muted">-</span>
									{/if}
								</td>
								<td data-label="Factures" class="mono">{r.invoices.join(', ') || '-'}</td>
								<td data-label="Méthode" class="small">
									<span class="mono">{r.method ?? '-'}</span>
									{#if r.confidence != null}<span class="muted num">({Math.round(r.confidence * 1000) / 10}%)</span>{/if}
								</td>
								<td data-label="Cas" class="small">{r.highlight}</td>
								<td data-label="Verdict">
									<span class={['vbadge', r.verdict === 'OK' ? 'ok' : 'bad']}>
										{r.verdict === 'OK' ? '✓ OK' : r.verdict}
									</span>
								</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
		{:else if view === 'triage'}
			<div class="table-wrap">
				<table class="stack">
					<thead>
						<tr>
							<th scope="col">Fichier</th>
							<th scope="col">Classe</th>
							<th scope="col" class="r">Confiance</th>
							<th scope="col">SHA-256</th>
							<th scope="col">Décision porte admin</th>
						</tr>
					</thead>
					<tbody>
						{#each candidates as c (c.id)}
							<tr class={{ dim: !c.ingestible }}>
								<td data-label="Fichier">
									<span class="mono">{c.folder === '.' ? c.name : `${c.folder}/${c.name}`}</span>
									<span class="muted tiny block">{c.reason}</span>
									{#if c.duplicate_of}
										<span class="dup">⚠ Même empreinte SHA-256 que {c.duplicate_of}</span>
									{/if}
								</td>
								<td data-label="Classe" class="mono small">{c.kind}</td>
								<td data-label="Confiance" class="r num">{Math.round(c.confidence * 100)} %</td>
								<td data-label="SHA-256" class="mono small">{c.sha256 || '—'}</td>
								<td data-label="Décision">
									<span class={['tbadge', c.triage_status]}>{TRIAGE_LABEL[c.triage_status] ?? c.triage_status}</span>
								</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
		{:else}
			<div class="logbox">
				<div class="stepfilter">
					<button class={['pill', { on: activeStep === 'all' }]} onclick={() => (activeStep = 'all')}>Toutes ({steps.length})</button>
					{#each steps as st (st.step)}
						<button class={['pill', { on: activeStep === st.step }]} onclick={() => (activeStep = st.step)}>
							{st.step}
						</button>
					{/each}
				</div>
				<div class="console mono">
					{#each shownSteps as st (st.step)}
						<div class="stepblock">
							<div class="steptitle">[{st.time}] STEP {st.step} — {st.title}</div>
							{#each st.lines as line, idx (idx)}
								<div class="stepline">{line}</div>
							{/each}
						</div>
					{/each}
				</div>
			</div>
		{/if}
	</section>
{/if}

<style>
	.vps-panel {
		margin-bottom: 1rem;
		scroll-margin-top: 6rem;
		display: grid;
		gap: 0.9rem;
	}
	.vhead {
		display: flex;
		justify-content: space-between;
		align-items: flex-start;
		gap: 1rem;
		flex-wrap: wrap;
	}
	h2 {
		margin: 0.15rem 0 0.25rem;
		font-size: 1.15rem;
	}
	.channels {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(190px, 1fr));
		gap: 0.6rem;
	}
	.chcard {
		background: var(--surface-2);
		border: 1px solid var(--border);
		border-radius: var(--radius-sm);
		padding: 0.7rem 0.8rem;
		display: grid;
		gap: 0.35rem;
		align-content: start;
	}
	.chtop {
		display: flex;
		justify-content: space-between;
		align-items: baseline;
		gap: 0.4rem;
	}
	.chname {
		font-weight: 600;
		color: var(--action);
	}
	.chcount {
		font-size: 0.76rem;
		color: var(--text-3);
	}
	.chdesc {
		font-size: 0.8rem;
		color: var(--text-2);
		line-height: 1.35;
	}
	.chfiles {
		list-style: none;
		padding: 0.3rem 0 0;
		margin: 0;
		border-top: 1px solid var(--border);
		display: grid;
		gap: 0.2rem;
	}
	.chfiles li {
		display: flex;
		justify-content: space-between;
		gap: 0.4rem;
		font-size: 0.72rem;
	}
	.fname {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.hash {
		color: var(--text-3);
		flex: none;
	}
	.tabs {
		display: flex;
		flex-wrap: wrap;
		gap: 0.4rem;
		border-bottom: 1px solid var(--border);
		padding-bottom: 0.6rem;
	}
	.tab {
		border: 1px solid var(--border-strong);
		background: var(--surface);
		color: var(--text-2);
		border-radius: var(--radius-sm);
		padding: 0.35rem 0.75rem;
		font-size: 0.85rem;
		font-weight: 500;
		cursor: pointer;
	}
	.tab.on {
		background: var(--action);
		border-color: var(--action);
		color: var(--on-action);
	}
	.table-wrap {
		overflow-x: auto;
		border: 1px solid var(--border);
		border-radius: var(--radius-sm);
	}
	table {
		width: 100%;
		border-collapse: collapse;
		font-size: 0.85rem;
	}
	th,
	td {
		padding: 0.5rem 0.65rem;
		border-bottom: 1px solid var(--border);
		text-align: left;
		vertical-align: middle;
	}
	thead th {
		font-size: 0.75rem;
		color: var(--text-3);
		font-weight: 500;
	}
	.r {
		text-align: right;
	}
	.dim {
		color: var(--text-3);
	}
	.block {
		display: block;
	}
	.tiny {
		font-size: 0.75rem;
	}
	.dup {
		display: inline-block;
		margin-top: 0.2rem;
		font-size: 0.74rem;
		font-weight: 500;
		background: var(--green-soft);
		color: var(--green);
		padding: 0.05rem 0.45rem;
		border-radius: 6px;
	}
	.vbadge,
	.tbadge {
		display: inline-flex;
		align-items: center;
		font-size: 0.76rem;
		font-weight: 600;
		padding: 0.1rem 0.5rem;
		border-radius: 7px;
		white-space: nowrap;
	}
	.vbadge.ok,
	.tbadge.approved {
		background: var(--match-soft);
		color: var(--match);
	}
	.vbadge.bad,
	.tbadge.decoy_refused {
		background: var(--red-soft);
		color: var(--red);
	}
	.tbadge.duplicate_overridden {
		background: var(--green-soft);
		color: var(--green);
	}
	.tbadge.rejected {
		background: var(--grey-soft);
		color: var(--grey);
	}
	.logbox {
		display: grid;
		gap: 0.55rem;
	}
	.stepfilter {
		display: flex;
		flex-wrap: wrap;
		gap: 0.35rem;
	}
	.pill {
		border: 1px solid var(--border-strong);
		background: var(--surface-2);
		color: var(--text-2);
		border-radius: 999px;
		padding: 0.18rem 0.6rem;
		font-size: 0.76rem;
		cursor: pointer;
	}
	.pill.on {
		background: var(--midnight);
		color: #f4f4f6;
		border-color: var(--midnight);
	}
	.console {
		background: var(--console-bg);
		color: var(--console-text);
		border: 1px solid var(--console-border);
		border-radius: var(--radius-sm);
		padding: 0.75rem 0.9rem;
		max-height: 360px;
		overflow: auto;
		display: grid;
		gap: 0.7rem;
		font-size: 0.76rem;
		line-height: 1.45;
	}
	.steptitle {
		color: var(--console-amber);
		font-weight: 600;
		margin-bottom: 0.2rem;
	}
	.stepline {
		color: var(--console-text);
		white-space: pre-wrap;
		overflow-wrap: anywhere;
	}
</style>
