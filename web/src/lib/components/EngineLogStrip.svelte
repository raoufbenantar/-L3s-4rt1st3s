<script lang="ts">
	import { resolve } from '$app/paths';
	import type { AuditRow, EngineLogs, Ledger, Processes, Summary } from '#lib/api.js';
	import { date, time } from '#lib/format.js';

	let {
		summary,
		processes,
		ledger,
		engineLogs
	}: {
		summary: Summary;
		processes: Processes | null;
		ledger: Ledger | null;
		engineLogs: EngineLogs | null;
	} = $props();

	let showRaw = $state(true);

	const OUT: Record<string, string> = {
		customer_payment: 'paiements clients',
		fee: 'frais',
		cheque_rejection: 'rejets de chèque',
		other_debit: 'autres débits',
		matched_by_rule: 'trouvés par règle',
		scored: 'évalués',
		customer_confident: 'clients sûrs',
		abstained: 'abstentions',
		allocated: 'affectés',
		not_customer: 'hors clients',
		rejections: 'rejets',
		linked_to_deposit: 'reliés à remise',
		ok: 'invariants',
		violations: 'anomalies'
	};

	const trace = $derived(engineLogs?.trace?.length ? engineLogs.trace : (processes?.last_trace ?? []));
	const auditRows = $derived<AuditRow[]>(engineLogs?.audit?.slice(0, 6) ?? []);
</script>

<section class="card eng" id="engine-logs" aria-labelledby="eng-title">
	<div class="head">
		<div>
			<p class="eyebrow-text">Exécution &amp; traçabilité moteur</p>
			<h2 id="eng-title">Pipeline modulaire et journaux en direct</h2>
			<p class="muted small">
				{trace.length} modules chaînés en <strong class="num">{summary.run_seconds ?? 0} s</strong> ·
				configuration <span class="mono">{summary.config_version}</span> ·
				invariants MPA-1 : <strong class={ledger?.ok ? 'ok' : 'ko'}>{ledger?.ok ? '✓ respectés (I1–I6)' : '✗ anomalie'}</strong> ·
				appels externes : <strong>0</strong>.
			</p>
		</div>
		<div class="acts">
			<button class="btn sm" onclick={() => (showRaw = !showRaw)}>
				{showRaw ? 'Masquer la console' : 'Afficher la console'}
			</button>
			<a class="btn sm ghost" href={resolve('/audit') + '#logs'}>Journal complet &amp; BI →</a>
		</div>
	</div>

	{#if trace.length}
		<ol class="chain">
			{#each trace as t, i (i)}
				<li class={['mod', t.process === 'platform' ? 'plat' : t.process === 'bounced_cheque_guard' ? 'guard' : 'bm']}>
					<div class="mtop">
						<span class="mname mono">{t.module}</span>
						<span class="mms num">{t.ms} ms</span>
					</div>
					<span class="mout">
						{Object.entries(t.out)
							.map(([k, v]) => `${OUT[k] ?? k.replaceAll('_', ' ')}: ${v === true ? '✓' : v === false ? '✗' : v}`)
							.join(' · ')}
					</span>
				</li>
			{/each}
		</ol>
	{/if}

	{#if showRaw}
		<div class="console" role="region" aria-label="Console des journaux moteur">
			<div class="cbar">
				<span class="mono">matchpay-engine · trace + audit_log</span>
				<span class="mono muted-c">{engineLogs?.summary?.source ?? 'espace local'} · profil {engineLogs?.summary?.profile ?? 'auto'}</span>
			</div>
			<div class="clines mono">
				{#each trace as t, i (i)}
					<div class="cline">
						<span class="cidx num">[{String(i + 1).padStart(2, '0')}]</span>
						<span class="cproc">{t.process}</span>
						<span class="cmod">{t.module}</span>
						<span class="cout">{JSON.stringify(t.out)}</span>
						<span class="cms num">{t.ms}ms</span>
					</div>
				{/each}
				{#each auditRows as a, i (i)}
					<div class="cline audit">
						<span class="cidx num">{date(a.at)} {time(a.at)}</span>
						<span class="cactor">{a.actor}</span>
						<span class="cact">{a.action}</span>
						<span class="cout">{a.object} — {JSON.stringify(a.detail)}</span>
					</div>
				{/each}
			</div>
		</div>
	{/if}
</section>

<style>
	.eng {
		padding: 1.25rem 1.4rem;
		margin: 1rem 0;
		display: grid;
		gap: 0.9rem;
	}
	.head {
		display: flex;
		justify-content: space-between;
		align-items: flex-start;
		gap: 1rem;
		flex-wrap: wrap;
	}
	h2 {
		margin: 0.15rem 0 0.25rem;
		font-size: 1.2rem;
	}
	.small {
		font-size: 0.86rem;
	}
	.ok {
		color: var(--match);
	}
	.ko {
		color: var(--red);
	}
	.acts {
		display: flex;
		gap: 0.45rem;
		flex-wrap: wrap;
	}
	.chain {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(175px, 1fr));
		gap: 0.5rem;
	}
	.mod {
		display: grid;
		gap: 0.22rem;
		padding: 0.55rem 0.7rem;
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
	.mtop {
		display: flex;
		justify-content: space-between;
		align-items: baseline;
		gap: 0.4rem;
	}
	.mname {
		font-weight: 600;
		color: var(--ink);
	}
	.mms {
		font-size: 0.74rem;
		color: var(--text-3);
	}
	.mout {
		color: var(--text-2);
		line-height: 1.35;
	}
	.console {
		background: var(--console-bg);
		color: var(--console-text);
		border: 1px solid var(--console-border);
		border-radius: var(--radius-sm);
		overflow: hidden;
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
		max-height: 220px;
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
	.cmod,
	.cact {
		color: var(--console-amber);
		font-weight: 500;
		flex: none;
	}
	.cactor {
		color: var(--console-violet);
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
</style>
