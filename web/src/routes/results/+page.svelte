<script lang="ts">
	import { pct } from '#lib/format.js';
	import type { Metrics } from '#lib/api.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	let scope = $state<'overall' | 'no_reference'>('no_reference');

	const KIND_LABEL: Record<string, string> = {
		ref_in_label: 'N° de facture dans le libellé',
		latin_variant: 'Variante de nom (latin)',
		arabic_script: 'Nom en arabe',
		grouped: 'Paiement groupé',
		partial: 'Paiement partiel',
		ambiguous: 'Ambigu (doit s’abstenir)'
	};
	const systems = $derived(data.results ? Object.entries(data.results.systems) : []);
	const best = $derived.by(() => {
		let max = -1;
		for (const [, v] of systems) max = Math.max(max, v[scope].coverage);
		return max;
	});
	const upper = (m: Metrics) => (m.cust_err_upper95 == null ? '—' : `≤ ${pct(m.cust_err_upper95)}`);
</script>

<svelte:head><title>IA vs règles · MatchPay</title></svelte:head>

<header class="head">
	<p class="eyebrow-text">Traitements métier · Bank Match</p>
	<h1>Le modèle face aux règles simples</h1>
	<p class="muted">
		Quatre méthodes pour « quel client a payé ? », avec le même normaliseur, la même table de translittération, la même règle de n° de facture et la
		même recherche de combinaisons. Seuils choisis sur le jeu A, mesure sur le jeu B jamais vu.
	</p>
</header>

{#if !data.results}
	<section class="card pad"><p class="muted">Lancez <code>make eval</code> pour produire les résultats.</p></section>
{:else}
	{@const r = data.results}
	<p class="synth">
		<strong>Données synthétiques.</strong> {r.n} paiements, 80 clients différents du jeu d’entraînement, 5 familles de variantes jamais vues. Ces chiffres
		montrent que le logiciel fait ce qu’il annonce ; ils ne prouvent rien sur des données bancaires réelles.
	</p>

	<div class="seg" role="radiogroup" aria-label="Périmètre">
		<button role="radio" aria-checked={scope === 'no_reference'} class={{ on: scope === 'no_reference' }} onclick={() => (scope = 'no_reference')}>Lignes sans n° de facture</button>
		<button role="radio" aria-checked={scope === 'overall'} class={{ on: scope === 'overall' }} onclick={() => (scope = 'overall')}>Toutes les lignes</button>
	</div>

	<div class="card wrap">
		<table>
			<thead>
				<tr>
					<th scope="col">Méthode</th>
					<th scope="col" class="r">Lignes</th>
					<th scope="col">Couverture confiante</th>
					<th scope="col" class="r">Erreurs client (confiant)</th>
					<th scope="col" class="r">Borne haute 95 %</th>
					<th scope="col" class="r">1ʳᵉ proposition juste</th>
					<th scope="col" class="r">À vérifier</th>
				</tr>
			</thead>
			<tbody>
				{#each systems as [name, v] (name)}
					{@const m = v[scope]}
					<tr class={{ ours: name.startsWith('MatchPay') }}>
						<th scope="row">{name}</th>
						<td class="r num">{m.n}</td>
						<td>
							<span class="cov"><span class="meter"><span style:--w="{m.coverage * 100}%" class={{ top: m.coverage === best }}></span></span><span class="num">{pct(m.coverage)}</span></span>
						</td>
						<td class="r num">{m.cust_errors} / {m.confident}</td>
						<td class="r num">{upper(m)}</td>
						<td class="r num">{pct(m.proposal_cust_correct)}</td>
						<td class="r num">{m.review + m.unmatched}</td>
					</tr>
				{/each}
			</tbody>
		</table>
	</div>

	<h2 class="sub">Par type de ligne — couverture confiante</h2>
	<div class="card wrap">
		<table>
			<thead>
				<tr>
					<th scope="col">Type</th>
					{#each systems as [name] (name)}<th scope="col" class="r">{name}</th>{/each}
				</tr>
			</thead>
			<tbody>
				{#each Object.keys(KIND_LABEL) as k (k)}
					<tr>
						<th scope="row">{KIND_LABEL[k]}</th>
						{#each systems as [name, v] (name)}
							<td class="r num">{pct(v.by_kind[k]?.coverage)}</td>
						{/each}
					</tr>
				{/each}
			</tbody>
		</table>
	</div>

	<section class="card pad notes">
		<h2>Ce que l’on peut dire</h2>
		<ul>
			<li>La règle gagne quand le libellé contient un n° de facture : c’est pour cela qu’elle passe en premier.</li>
			<li>Sur les lignes sans référence, l’écart entre le modèle et la meilleure règle (nom flou + montant) est mesuré ci-dessus — s’il est faible, nous le disons et vendons le flux de vérification.</li>
			<li>« 0 erreur sur N » se lit avec sa borne haute à 95 % (≈ 3/N), jamais comme « 100 % ».</li>
			<li>Prochaine étape : 20 à 30 lignes réelles anonymisées, avec accord écrit, étiquetées par un comptable hors équipe.</li>
		</ul>
		<p class="muted small">Seuils : {Object.entries(r.thresholds).map(([k, v]) => `${k}=${v}`).join(' · ')}</p>
	</section>
{/if}

<style>
	.head {
		display: grid;
		gap: 0.4rem;
		margin-bottom: 1rem;
		max-width: 820px;
	}
	.synth {
		background: var(--amber-soft);
		border-radius: var(--radius-sm);
		padding: 0.6rem 0.9rem;
		font-size: 0.9rem;
		margin-bottom: 1rem;
	}
	.seg {
		display: inline-flex;
		border: 1px solid var(--border-strong);
		border-radius: 999px;
		padding: 2px;
		margin-bottom: 0.75rem;
		background: var(--surface);
	}
	.seg button {
		border: 0;
		background: none;
		padding: 0.35rem 0.85rem;
		border-radius: 999px;
		cursor: pointer;
		font-size: 0.88rem;
	}
	.seg button.on {
		background: var(--text);
		color: var(--bg);
	}
	.wrap {
		overflow-x: auto;
		margin-bottom: 1rem;
	}
	table {
		width: 100%;
		border-collapse: collapse;
		font-size: 0.9rem;
	}
	th,
	td {
		padding: 0.6rem 0.8rem;
		border-bottom: 1px solid var(--border);
		text-align: left;
		white-space: nowrap;
	}
	thead th {
		font-size: 0.75rem;
		text-transform: uppercase;
		letter-spacing: 0.04em;
		color: var(--text-3);
		font-weight: 500;
	}
	tbody th {
		font-weight: 500;
	}
	.r {
		text-align: right;
	}
	tr.ours {
		background: var(--green-soft);
	}
	.cov {
		display: flex;
		align-items: center;
		gap: 0.6rem;
		min-width: 180px;
	}
	.meter {
		flex: 1;
		height: 8px;
		border-radius: 99px;
		background: var(--surface-2);
		overflow: hidden;
	}
	.meter span {
		display: block;
		height: 100%;
		width: var(--w);
		background: var(--border-strong);
	}
	.meter span.top {
		background: var(--green);
	}
	.sub {
		margin: 1.25rem 0 0.6rem;
	}
	.pad {
		padding: 1.1rem 1.25rem;
	}
	.notes ul {
		margin: 0.5rem 0;
		padding-left: 1.2rem;
		display: grid;
		gap: 0.3rem;
	}
	.small {
		font-size: 0.78rem;
	}
	code {
		font-family: var(--font-mono);
	}
</style>
