<script lang="ts">
	import { resolve } from '$app/paths';
	import type { VpsProof } from '#lib/api.js';

	let {
		vps,
		running = false,
		onLoadVps
	}: {
		vps: VpsProof;
		running?: boolean;
		onLoadVps: () => void;
	} = $props();

	const meta = $derived(vps.meta);
	const channels = $derived(vps.channels ?? []);
</script>

{#if vps.available && meta}
	<section class="vps card" aria-labelledby="vps-card-title">
		<div class="top">
			<div>
				<p class="eyebrow">Opération d’injection VPS · Données synthétiques</p>
				<h2 id="vps-card-title">Collecte multi-canaux vérifiée bout en bout</h2>
				<p class="sub">
					Serveur externe <span class="mono">{meta.node}</span> (<span class="mono">{meta.host}:{meta.port}</span>) →
					miroir autorisé <span class="mono">data/vps-inbox/</span> · intégrité SHA-256 contrôlée sur les deux machines.
				</p>
			</div>
			<div class="acts">
				<button class="btn primary sm" onclick={onLoadVps} disabled={running}>
					{running ? 'Chargement…' : 'Charger le jeu VPS'}
				</button>
				<a class="btn ghost-dark sm" href={resolve('/import') + '#vps-proof'}>Preuve &amp; logs VPS →</a>
			</div>
		</div>

		<div class="kpis">
			<div class="kpi">
				<strong class="num">{channels.length} canaux</strong>
				<span>scp · ssh-py · rsync · sftp · curl</span>
			</div>
			<div class="kpi">
				<strong class="num">{meta.files_scanned} / {meta.files_remote} fichiers</strong>
				<span>classés par en-tête en {meta.scan_seconds} s</span>
			</div>
			<div class="kpi">
				<strong class="num">{meta.approved_count} approuvés · {meta.rejected_count} ignorés</strong>
				<span>doublon et leurre écartés par l’admin</span>
			</div>
			<div class="kpi ok">
				<strong class="num">{meta.matched_ok} / {meta.matched_total} OK</strong>
				<span>vérité terrain · {meta.run_seconds} s · {meta.ledger_ok ? 'ledger ✓' : 'anomalie'}</span>
			</div>
		</div>

		<div class="chrow" aria-label="Canaux d’injection">
			{#each channels as ch (ch.id)}
				<div class="chip">
					<span class="cname mono">{ch.id}</span>
					<span class="ccount num">{ch.files.length} fichier{ch.files.length > 1 ? 's' : ''}</span>
				</div>
			{/each}
			<span class="tags">
				Inclut <span class="mono">cp1256</span> arabe (<span class="label-text">مدينة جبس</span>), alias <span class="mono">BOIS ORAN</span>,
				doublon <span class="mono">- copie.csv</span> et classeur corrompu <span class="mono">~$factures.xlsx</span> isolé sans erreur.
			</span>
		</div>
	</section>
{/if}

<style>
	.vps {
		padding: 1.25rem 1.4rem;
		margin: 1rem 0;
		background:
			radial-gradient(ellipse 55% 90% at 100% 0%, rgb(124 58 237 / 22%), transparent 70%),
			var(--console-bg);
		border: 1px solid var(--console-border);
		color: var(--console-text);
	}
	.top {
		display: flex;
		justify-content: space-between;
		align-items: flex-start;
		gap: 1rem;
		flex-wrap: wrap;
	}
	.eyebrow {
		font-family: var(--font-display);
		font-size: 0.76rem;
		font-weight: 600;
		color: var(--console-violet);
		margin: 0 0 0.2rem;
	}
	h2 {
		color: var(--console-text);
		font-size: 1.2rem;
		margin: 0 0 0.3rem;
	}
	.sub {
		color: var(--console-muted);
		font-size: 0.88rem;
		max-width: 68ch;
	}
	.acts {
		display: flex;
		gap: 0.5rem;
		flex-wrap: wrap;
	}
	.ghost-dark {
		background: rgb(255 255 255 / 7%);
		border-color: rgb(255 255 255 / 22%);
		color: var(--console-text);
	}
	.ghost-dark:hover {
		background: rgb(255 255 255 / 14%);
	}
	.kpis {
		display: grid;
		grid-template-columns: repeat(4, minmax(0, 1fr));
		gap: 0.65rem;
		margin: 1rem 0 0.85rem;
	}
	.kpi {
		background: var(--console-surface);
		border: 1px solid var(--console-border);
		border-radius: var(--radius-sm);
		padding: 0.7rem 0.85rem;
		display: grid;
		gap: 0.15rem;
	}
	.kpi strong {
		font-family: var(--font-display);
		font-size: 1.05rem;
		color: var(--console-text);
	}
	.kpi span {
		font-size: 0.78rem;
		color: var(--console-muted);
	}
	.kpi.ok {
		border-color: rgb(245 158 11 / 45%);
		background: rgb(245 158 11 / 10%);
	}
	.kpi.ok strong {
		color: var(--console-amber);
	}
	.chrow {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.45rem;
		padding-top: 0.7rem;
		border-top: 1px solid var(--console-border);
	}
	.chip {
		display: inline-flex;
		align-items: center;
		gap: 0.4rem;
		background: var(--console-surface);
		border: 1px solid var(--console-border);
		border-radius: 999px;
		padding: 0.18rem 0.6rem;
		font-size: 0.78rem;
	}
	.cname {
		color: var(--console-violet);
		font-weight: 500;
	}
	.ccount {
		color: var(--console-muted);
	}
	.tags {
		font-size: 0.8rem;
		color: var(--console-muted);
		margin-left: 0.25rem;
	}
	@media (max-width: 900px) {
		.kpis {
			grid-template-columns: repeat(2, minmax(0, 1fr));
		}
	}
	@media (max-width: 560px) {
		.kpis {
			grid-template-columns: 1fr;
		}
	}
</style>
