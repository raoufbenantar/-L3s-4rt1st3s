<script lang="ts">
	// "Is the AI needed?" answered on the statement being shown: the invoice-number rule alone versus
	// MatchPay, and accuracy against the synthetic ground truth when the demo set ships one.
	import { resolve } from '$app/paths';
	import type { DemoProof } from '#lib/api.js';
	import { moneyShort, pct } from '#lib/format.js';

	let { proof }: { proof: DemoProof } = $props();
	const share = (v: number) => (proof.da_total ? v / proof.da_total : 0);
</script>

<section class="card proof" id="proof" aria-labelledby="proof-title">
	<p class="eyebrow-text">L’IA est-elle nécessaire ?</p>
	<h2 id="proof-title">Sur ce relevé : la règle seule contre MatchPay</h2>
	<div class="bars">
		<div class="row">
			<span class="lbl">Règle « n° de facture » seule</span>
			<div class="track"><div class="bar rule" style:width={`${share(proof.rule_only.da) * 100}%`}></div></div>
			<span class="val num">{proof.rule_only.lines} lignes · {moneyShort(proof.rule_only.da)} · {pct(share(proof.rule_only.da))}</span>
		</div>
		<div class="row">
			<span class="lbl">MatchPay propose</span>
			<div class="track"><div class="bar mp" style:width={`${share(proof.matchpay.da_proposed) * 100}%`}></div></div>
			<span class="val num">{proof.matchpay.proposed} lignes · {moneyShort(proof.matchpay.da_proposed)} · {pct(share(proof.matchpay.da_proposed))}</span>
		</div>
	</div>
	{#if proof.truth}
		<div class="truth">
			{#if proof.truth.exact}
				<div class="exact">
					<strong class="num">{proof.truth.exact.correct} / {proof.truth.exact.n}</strong>
					<span>lignes conformes à la vérité terrain (client + factures + hors client)</span>
				</div>
			{/if}
			<div><strong class="num">{proof.truth.confident.correct} / {proof.truth.confident.n}</strong><span>propositions confiantes correctes</span></div>
			<div><strong class="num">{proof.truth.review_top.correct} / {proof.truth.review_top.n}</strong><span>« à vérifier » : la meilleure proposition est juste, d’où la validation humaine</span></div>
			<div><strong class="num">{proof.truth.rule.correct} / {proof.truth.rule.n}</strong><span>règle n° de facture : elle gagne quand la facture est citée, donc elle passe en premier</span></div>
		</div>
		<p class="note muted">
			Comparé à la {proof.truth.note} (<span class="mono">{proof.truth.dataset}</span>).
			<a href={resolve('/audit')}>Tables BI &amp; journaux</a> ·
			{#if proof.truth.dataset === 'vps'}
				<a href={resolve('/import') + '#vps-proof'}>Preuve VPS 5 canaux</a> ·
			{/if}
			<a href={resolve('/results')}>Preuve IA (jeu B)</a>
		</p>
	{:else}
		<p class="note muted">Pas de vérité terrain pour ce relevé (vos fichiers) : seule la couverture est affichée.</p>
	{/if}
</section>

<style>
	.proof {
		padding: 1.3rem 1.4rem;
		margin: 1rem 0;
		scroll-margin-top: 6rem;
	}
	h2 {
		margin: 0.2rem 0 1rem;
		font-size: 1.25rem;
	}
	.bars {
		display: grid;
		gap: 0.7rem;
	}
	.row {
		display: grid;
		grid-template-columns: minmax(10rem, 14rem) 1fr auto;
		gap: 0.8rem;
		align-items: center;
	}
	.track {
		height: 14px;
		border-radius: 999px;
		background: var(--surface-2);
		overflow: hidden;
	}
	.bar {
		height: 100%;
		border-radius: 999px;
	}
	.rule {
		background: var(--text-3);
	}
	.mp {
		background: var(--action);
	}
	.val {
		font-size: 0.88rem;
		white-space: nowrap;
	}
	.truth {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(min(220px, 100%), 1fr));
		gap: 0.8rem;
		margin-top: 1.1rem;
	}
	.truth div {
		display: flex;
		flex-direction: column;
		gap: 0.2rem;
		padding: 0.8rem 1rem;
		border-radius: var(--radius-sm);
		background: var(--surface-2);
	}
	.truth .exact {
		background: var(--match-soft);
		border: 1px solid color-mix(in srgb, var(--match-fill) 45%, transparent);
	}
	.truth .exact strong {
		color: var(--match);
	}
	.truth strong {
		font-family: var(--font-display);
		font-size: 1.4rem;
	}
	.truth span {
		font-size: 0.85rem;
		color: var(--text-2);
	}
	.note {
		font-size: 0.82rem;
		margin: 0.8rem 0 0;
	}
	@media (max-width: 720px) {
		.row {
			grid-template-columns: 1fr;
			gap: 0.3rem;
		}
		.val {
			white-space: normal;
		}
	}
</style>
