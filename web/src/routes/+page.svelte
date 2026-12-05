<script lang="ts">
	import { api, ApiError } from '#lib/api.js';
	import { money, moneyShort, pct, date, time, METHOD_LABEL } from '#lib/format.js';
	import { getSession } from '#lib/session.svelte.js';
	import { toasts } from '#lib/toast.svelte.js';
	import { resolve } from '$app/paths';
	import { goto, refreshAll } from '$app/navigation';
	import DecisionPanel from '#lib/components/DecisionPanel.svelte';
	import ProofPanel from '#lib/components/ProofPanel.svelte';
	import DashHero from '#lib/components/DashHero.svelte';
	import EngineLogStrip from '#lib/components/EngineLogStrip.svelte';
	import VpsHighlightCard from '#lib/components/VpsHighlightCard.svelte';
	import { guide } from '#lib/guide.svelte.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	const session = getSession();
	let running = $state(false);

	const s = $derived(data.summary);
	const st = $derived(data.status);
	const reviewed = $derived(s ? (s.by_status.approved ?? 0) + (s.by_status.changed ?? 0) + (s.by_status.rejected ?? 0) : 0);
	const step = $derived(!st?.loaded ? 1 : !st.ran ? 2 : reviewed < (s?.payments ?? 0) ? 3 : 4);

	async function run() {
		running = true;
		try {
			const r = await api.run(session.role.id);
			await refreshAll();
			toasts.push(`${r.payments} paiements rapprochés en ${r.run_seconds}s`);
		} catch (e) {
			toasts.push(e instanceof ApiError ? e.message : 'Échec du rapprochement', 'error');
		} finally {
			running = false;
		}
	}

	async function startDemo() {
		running = true;
		try {
			await api.importDemo('demo');
			await api.run(session.role.id);
			await refreshAll();
			guide.open = true;
			guide.go(1);
			setTimeout(() => document.getElementById('decision')?.scrollIntoView({ behavior: 'smooth', block: 'start' }), 300);
		} catch (e) {
			toasts.push(e instanceof ApiError ? e.message : 'Échec', 'error');
		} finally {
			running = false;
		}
	}

	async function loadDemo() {
		running = true;
		try {
			await api.importDemo('demo');
			await api.run(session.role.id);
			await refreshAll();
			goto(resolve('/review'));
		} catch (e) {
			toasts.push(e instanceof ApiError ? e.message : 'Échec', 'error');
		} finally {
			running = false;
		}
	}

	async function loadSet(id: string) {
		running = true;
		try {
			await api.importDemo(id);
			const r = await api.run(session.role.id);
			await refreshAll();
			toasts.push(`Jeu « ${id} » chargé : ${r.payments} paiements rapprochés en ${r.run_seconds} s`);
		} catch (e) {
			toasts.push(e instanceof ApiError ? e.message : 'Échec du chargement', 'error');
		} finally {
			running = false;
		}
	}

	const OUT: Record<string, string> = {
		customer_payment: 'paiements clients',
		fee: 'frais',
		cheque_rejection: 'rejets de chèque',
		other_debit: 'autres débits',
		matched_by_rule: 'trouvés par la règle',
		scored: 'évalués',
		customer_confident: 'client sûr',
		abstained: 'abstentions',
		allocated: 'affectés',
		not_customer: 'hors clients',
		rejections: 'rejets',
		linked_to_deposit: 'reliés à la remise',
		ok: 'invariants',
		violations: 'anomalies'
	};

	const steps = [
		{ n: 1, title: 'Importer', text: 'Relevé bancaire + factures ouvertes', href: '/import' },
		{ n: 2, title: 'Rapprocher', text: 'Règles, modèle local, combinaisons', href: '/' },
		{ n: 3, title: 'Vérifier', text: 'Le comptable valide chaque proposition', href: '/review' },
		{ n: 4, title: 'Exporter', text: "Fichier d'import pour votre ERP", href: '/export' }
	] as const;
</script>

<svelte:head><title>Tableau de bord · MatchPay</title></svelte:head>

{#if data.offline}
	<section class="card empty">
		<h1>Le serveur local ne répond pas</h1>
		<p class="muted">Lancez <code>make demo</code> dans le dossier du projet, puis rechargez cette page.</p>
	</section>
{:else}
	<DashHero {st} {s} {step} {running} onDemo={startDemo} onLoadSet={loadSet} onRun={run} onGuide={() => guide.start()} />

	{#if s && data.lines.length}
		<DecisionPanel lines={data.lines} ledger={data.ledger} />
	{/if}
	{#if s && data.proof && data.proof.payments > 0}
		<ProofPanel proof={data.proof} />
	{/if}
	{#if data.vpsProof?.available}
		<VpsHighlightCard vps={data.vpsProof} {running} onLoadVps={() => loadSet('vps')} />
	{/if}
	{#if s}
		<EngineLogStrip summary={s} processes={data.processes} ledger={data.ledger} engineLogs={data.engineLogs} />
		{#if data.ledger}
			{@const t = data.ledger.totals}
			<section class="card pad money" aria-label="Bilan monétaire">
				<div class="mhead">
					<h2>Bilan monétaire du relevé</h2>
					<span class={['inv', data.ledger.ok ? 'ok' : 'ko']} title={data.ledger.violations.join('\n')}>
						{data.ledger.ok ? '✓ Invariants respectés' : `✗ ${data.ledger.violations.length} anomalie(s)`}
					</span>
				</div>
				<div class="eq num" aria-label="Encaissements = validé + proposé + non affecté">
					<span><small>Encaissements</small><strong>{money(t.credits)}</strong></span>
					<span class="op">=</span>
					<span><small>Validé</small><strong>{money(t.allocated_committed)}</strong></span>
					<span class="op">+</span>
					<span><small>Proposé (réservé)</small><strong>{money(t.allocated_reserved)}</strong></span>
					<span class="op">+</span>
					<span><small>Non affecté</small><strong>{money(t.unapplied)}</strong></span>
				</div>
				<p class="muted small">
					Décaissements {money(t.debits)} = frais {money(t.fees)} + chèques rejetés {money(t.reversals)} + autres {money(t.other_debits)} ·
					{t.invoices_touched} factures touchées, {t.invoices_closed_if_all_approved} soldées si tout est validé. Aucune facture n’est payée deux fois,
					ni avant sa date d’émission (algorithme MPA-1).
				</p>
			</section>
		{/if}

		<details class="card under">
			<summary>
				<strong>Sous le capot</strong>
				<span class="muted">3 piliers · {data.processes?.last_trace?.length ?? 0} modules exécutés en {s.run_seconds}s · configuration <span class="mono">{s.config_version}</span> · appels externes : aucun</span>
			</summary>
			<div class="under-body">
				<!-- The three pillars: the mark reads left to right as the product (arrows → ring → check) -->
				<section class="pillars" aria-label="Les trois piliers">
					<a class="pillar card p1" href={resolve('/import')}>
						<svg class="pi" width="46" height="34" viewBox="0 0 38 34" aria-hidden="true"><path d="M2 4H24L17 12H2Z" fill="#7C3AED" /><path d="M2 23H20L13 31H2Z" fill="#8B5CF6" /><path d="M20 6.5L33 18M16 28.5L33 18" fill="none" stroke="#8B5CF6" stroke-width="4" /></svg>
						<span class="pt"><small>Moteur de collecte</small><strong>Trouver les données</strong></span>
						<span class="pd">
							{#if st?.loaded}
								Relevé <span class="mono">{st.profile}</span> · {st.counts.lines} lignes · {st.counts.customers} clients · {st.counts.invoices} factures
							{:else}
								Aucune source importée
							{/if}
						</span>
						<span class="pn">Analyse des dossiers autorisés, reconnaissance par en-tête, validation par l’administrateur. CSV et Excel (exports Google Sheets) aujourd’hui ; PDF et Drive ensuite.</span>
					</a>
					<a class="pillar card p2" href={resolve('/audit')}>
						<svg class="pi" width="34" height="34" viewBox="0 0 34 34" aria-hidden="true"><circle cx="17" cy="17" r="12.5" fill="none" stroke="#7C3AED" stroke-width="5" /></svg>
						<span class="pt"><small>Plateforme BI</small><strong>Une seule vérité</strong></span>
						<span class="pd">
							{#if data.ledger}
								6 tables canoniques · traçabilité ligne à ligne · {data.ledger.ok ? 'invariants respectés' : 'anomalies détectées'}
							{:else}
								6 tables canoniques · traçabilité ligne à ligne
							{/if}
						</span>
						<span class="pn">Même modèle pour chaque client, quel que soit l’ERP ou la banque. Lisible par Power BI, Metabase, Excel.</span>
					</a>
					<a class="pillar card p3" href={resolve('/review')}>
						<svg class="pi" width="34" height="34" viewBox="0 0 34 34" aria-hidden="true"><circle cx="17" cy="17" r="12.5" fill="none" stroke="#F59E0B" stroke-width="5" /><path d="M11 17.5L15.5 22L24 12.5" fill="none" stroke="currentColor" stroke-width="3.5" stroke-linecap="square" /></svg>
						<span class="pt"><small>Automatisations</small><strong>Des décisions</strong></span>
						<span class="pd">
							<b>Bank Match</b>{#if s}{' '}· {s.by_band.confident ?? 0} confiants, {(s.by_band.review ?? 0) + (s.by_band.unmatched ?? 0)} à vérifier{/if}{' '}· <b>Chèques rejetés</b>{#if s}{' '}· {s.events}{/if}
						</span>
						<span class="pn">Des modules réutilisables assemblés en processus métier (fichiers YAML). Un nouveau processus = un nouvel assemblage.</span>
					</a>
				</section>
	{#if data.processes?.last_trace?.length}
		<section class="card pad trace" aria-label="Dernière exécution, module par module">
			<div class="mhead">
				<h2>Dernière exécution, module par module</h2>
				<span class="muted small">{data.processes.active.join(' → ')} → vérification</span>
			</div>
			<ol class="chain">
				{#each data.processes.last_trace as t, i (i)}
					<li class={['mod', t.process === 'platform' ? 'plat' : t.process === 'bounced_cheque_guard' ? 'guard' : 'bm']}>
						<span class="mname mono">{t.module}</span>
						<span class="mout">{Object.entries(t.out).map(([k, v]) => `${OUT[k] ?? k.replaceAll('_', ' ')} ${v === true ? '✓' : v === false ? '✗' : v}`).join(' · ')}</span>
						<span class="mms num muted">{t.ms} ms</span>
					</li>
				{/each}
			</ol>
		</section>
	{/if}
				<section class="grid2">
			<div class="card pad">
				<h2>Qui a trouvé quoi</h2>
				<ul class="methods">
					{#each Object.entries(s.by_method).sort((a, b) => b[1] - a[1]) as [m, n] (m)}
						<li>
							<span>{METHOD_LABEL[m] ?? (m === 'none' ? 'Aucun client trouvé' : m)}</span>
							<span class="meter"><span style:--w="{(100 * n) / Math.max(1, s.payments)}%"></span></span>
							<span class="num">{n}</span>
						</li>
					{/each}
				</ul>
				<p class="muted small">
					Règles d'abord (n° de facture), modèle local ensuite pour le nom du client, puis recherche de combinaison dans les factures de ce
					client uniquement. En pilote, chaque ligne est validée par un humain.
				</p>
			</div>
		<div class="card pad meta">
			<div><span class="muted">Rapprochement</span> {date(s.ran_at)} à {time(s.ran_at)} · {s.run_seconds}s</div>
			<div><span class="muted">Configuration</span> <span class="mono">{s.config_version}</span></div>
			<div><span class="muted">Hors clients</span> {s.not_customer} lignes (frais, agios)</div>
			<div><span class="muted">Appels externes</span> aucun</div>
		</div>
				</section>
			</div>
		</details>
	{:else}
	<!-- The three pillars: the mark reads left to right as the product (arrows → ring → check) -->
	<section class="pillars" aria-label="Les trois piliers">
		<a class="pillar card p1" href={resolve('/import')}>
			<svg class="pi" width="46" height="34" viewBox="0 0 38 34" aria-hidden="true"><path d="M2 4H24L17 12H2Z" fill="#7C3AED" /><path d="M2 23H20L13 31H2Z" fill="#8B5CF6" /><path d="M20 6.5L33 18M16 28.5L33 18" fill="none" stroke="#8B5CF6" stroke-width="4" /></svg>
			<span class="pt"><small>Moteur de collecte</small><strong>Trouver les données</strong></span>
			<span class="pd">
				{#if st?.loaded}
					Relevé <span class="mono">{st.profile}</span> · {st.counts.lines} lignes · {st.counts.customers} clients · {st.counts.invoices} factures
				{:else}
					Aucune source importée
				{/if}
			</span>
			<span class="pn">Analyse des dossiers autorisés, reconnaissance par en-tête, validation par l’administrateur. CSV et Excel (exports Google Sheets) aujourd’hui ; PDF et Drive ensuite.</span>
		</a>
		<a class="pillar card p2" href={resolve('/audit')}>
			<svg class="pi" width="34" height="34" viewBox="0 0 34 34" aria-hidden="true"><circle cx="17" cy="17" r="12.5" fill="none" stroke="#7C3AED" stroke-width="5" /></svg>
			<span class="pt"><small>Plateforme BI</small><strong>Une seule vérité</strong></span>
			<span class="pd">
				{#if data.ledger}
					6 tables canoniques · traçabilité ligne à ligne · {data.ledger.ok ? 'invariants respectés' : 'anomalies détectées'}
				{:else}
					6 tables canoniques · traçabilité ligne à ligne
				{/if}
			</span>
			<span class="pn">Même modèle pour chaque client, quel que soit l’ERP ou la banque. Lisible par Power BI, Metabase, Excel.</span>
		</a>
		<a class="pillar card p3" href={resolve('/review')}>
			<svg class="pi" width="34" height="34" viewBox="0 0 34 34" aria-hidden="true"><circle cx="17" cy="17" r="12.5" fill="none" stroke="#F59E0B" stroke-width="5" /><path d="M11 17.5L15.5 22L24 12.5" fill="none" stroke="currentColor" stroke-width="3.5" stroke-linecap="square" /></svg>
			<span class="pt"><small>Automatisations</small><strong>Des décisions</strong></span>
			<span class="pd">
				<b>Bank Match</b> · <b>Chèques rejetés</b>
			</span>
			<span class="pn">Des modules réutilisables assemblés en processus métier (fichiers YAML). Un nouveau processus = un nouvel assemblage.</span>
		</a>
	</section>
	{/if}
{/if}

<style>
	.under {
		margin: 1rem 0;
		padding: 0;
		overflow: hidden;
	}
	.under summary {
		cursor: pointer;
		list-style: none;
		display: flex;
		flex-wrap: wrap;
		gap: 0.4rem 1rem;
		align-items: baseline;
		padding: 1rem 1.3rem;
	}
	.under summary::-webkit-details-marker {
		display: none;
	}
	.under summary strong {
		font-family: var(--font-display);
		font-size: 1.1rem;
	}
	.under summary strong::before {
		content: '▸';
		display: inline-block;
		margin-right: 0.5rem;
		color: var(--action);
		transition: transform var(--dur-base) var(--ease-out);
	}
	.under[open] summary strong::before {
		transform: rotate(90deg);
	}
	.under summary .muted {
		font-size: 0.88rem;
	}
	.under-body {
		padding: 0 1.3rem 1.3rem;
		display: grid;
		gap: 1rem;
	}
	.pillars {
		display: grid;
		grid-template-columns: repeat(3, 1fr);
		gap: 0.75rem;
		margin-bottom: 1.4rem;
	}
	.pillar {
		position: relative;
		display: grid;
		grid-template-columns: auto 1fr;
		grid-template-areas: 'icon title' 'desc desc' 'note note';
		gap: 0.55rem 0.8rem;
		padding: 1.1rem 1.2rem;
		text-decoration: none;
		color: var(--text);
		border-top: 4px solid var(--border-strong);
		transition: border-color 0.15s;
	}
	.pillar:hover {
		border-color: var(--border-strong);
	}
	.p1 {
		border-top-color: #8b5cf6;
	}
	.p2 {
		border-top-color: #7c3aed;
	}
	.p3 {
		border-top-color: var(--match-fill);
	}
	.pi {
		grid-area: icon;
		align-self: center;
		color: var(--ink);
	}
	.pt {
		grid-area: title;
		display: grid;
		align-self: center;
	}
	.pt small {
		font-family: var(--font-display);
		font-size: 0.75rem;
		font-weight: 600;
		color: var(--action);
	}
	.p3 .pt small {
		color: var(--match);
	}
	.pt strong {
		font-family: var(--font-display);
		font-size: 1.15rem;
	}
	.pd {
		grid-area: desc;
		font-size: 0.9rem;
	}
	.pn {
		grid-area: note;
		font-size: 0.8rem;
		color: var(--text-3);
	}
	.trace {
		margin-bottom: 1.2rem;
	}
	.chain {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(180px, 1fr));
		gap: 0.5rem;
	}
	.mod {
		display: grid;
		gap: 0.2rem;
		padding: 0.6rem 0.75rem;
		border-radius: var(--radius-sm);
		background: var(--surface-2);
		border-left: 3px solid var(--action);
		font-size: 0.8rem;
	}
	.mod.guard {
		border-left-color: var(--red);
	}
	.mod.plat {
		border-left-color: var(--match-fill);
	}
	.mname {
		font-weight: 600;
		font-size: 0.82rem;
	}
	.mout {
		color: var(--text-2);
	}
	.mms {
		font-size: 0.75rem;
	}
	.empty {
		padding: 2rem;
		display: grid;
		gap: 0.75rem;
		justify-items: start;
	}
	.grid2 {
		display: grid;
		grid-template-columns: 1.2fr 1fr;
		gap: 0.75rem;
		margin-bottom: 0.75rem;
	}
	.pad {
		padding: 1.15rem 1.25rem;
		display: grid;
		gap: 0.6rem;
		align-content: start;
	}
	.meter {
		display: block;
		height: 8px;
		border-radius: 99px;
		background: var(--surface-2);
		overflow: hidden;
	}
	.meter span {
		display: block;
		height: 100%;
		width: var(--w);
		background: var(--green);
		border-radius: inherit;
	}
	.methods {
		list-style: none;
		padding: 0;
		margin: 0;
		display: grid;
		gap: 0.55rem;
	}
	.methods li {
		display: grid;
		grid-template-columns: 11rem 1fr 2.5rem;
		gap: 0.6rem;
		align-items: center;
		font-size: 0.9rem;
	}
	.methods .num {
		text-align: right;
	}
	.small {
		font-size: 0.82rem;
	}
	.money {
		margin-bottom: 0.75rem;
	}
	.mhead {
		display: flex;
		justify-content: space-between;
		align-items: center;
		gap: 1rem;
		flex-wrap: wrap;
	}
	.inv {
		font-size: 0.8rem;
		border-radius: 8px;
		padding: 0.1rem 0.6rem;
	}
	.inv.ok {
		background: var(--match-soft);
		color: var(--match);
	}
	.inv.ko {
		background: var(--red-soft);
		color: var(--red);
	}
	.eq {
		display: flex;
		align-items: center;
		gap: 0.6rem;
		flex-wrap: wrap;
	}
	.eq span:not(.op) {
		display: grid;
		background: var(--surface-2);
		border-radius: var(--radius-sm);
		padding: 0.45rem 0.7rem;
	}
	.eq small {
		color: var(--text-3);
		font-size: 0.75rem;
	}
	.eq strong {
		font-weight: 600;
	}
	.op {
		font-family: var(--font-display);
		color: var(--ink);
		font-size: 1.6rem;
		font-weight: 600;
		line-height: 1;
	}
	.meta {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem 2rem;
		font-size: 0.88rem;
	}
	code {
		font-family: var(--font-mono);
		background: var(--surface-2);
		padding: 0.05rem 0.3rem;
		border-radius: 4px;
	}
	@media (max-width: 900px) {
		.pillars {
			grid-template-columns: 1fr;
		}
		.pn {
			display: none;
		}
		.grid2 {
			grid-template-columns: 1fr;
		}
		.methods li {
			grid-template-columns: 8.5rem 1fr 2rem;
		}
	}
</style>
