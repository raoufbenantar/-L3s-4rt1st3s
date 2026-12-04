<script lang="ts">
	import { api } from '#lib/api.js';
	import { money } from '#lib/format.js';
	import { getSession } from '#lib/session.svelte.js';
	import { resolve } from '$app/paths';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	const session = getSession();
	const s = $derived(data.summary);
	const approved = $derived(s ? (s.by_status.approved ?? 0) + (s.by_status.changed ?? 0) : 0);
	const pending = $derived(s ? s.payments - approved - (s.by_status.rejected ?? 0) : 0);

	const files = [
		{
			kind: 'odoo_payments.csv',
			title: 'Paiements pour import ERP',
			text: 'Une ligne par affectation (paiement → facture), colonnes au format import Odoo. À vérifier avec votre modèle d’import avant le test gratuit.',
			only: 'Lignes validées ou corrigées uniquement'
		},
		{
			kind: 'matched_statement.csv',
			title: 'Relevé rapproché (Excel)',
			text: 'Le relevé complet avec la décision, la méthode, la confiance, le valideur et la ligne source. Sert de piste d’audit.',
			only: 'Toutes les lignes'
		},
		{
			kind: 'cheque_reversals.csv',
			title: 'Écritures d’annulation (chèques rejetés)',
			text: 'Débit 411 client / crédit 512 banque pour chaque rejet validé. Le client repasse en impayé.',
			only: 'Rejets validés uniquement'
		},
		{
			kind: 'money_ledger.csv',
			title: 'Bilan monétaire par facture (MPA-1)',
			text: 'Pour chaque facture : reste dû avant, validé, réservé, annulé, reste dû après. Totaux du relevé et contrôle des invariants.',
			only: 'Toutes les factures touchées'
		}
	] as const;
</script>

<svelte:head><title>Exporter · MatchPay</title></svelte:head>

<header class="head">
	<p class="eyebrow-text">Traitements métier · Bank Match</p>
	<h1>Exporter</h1>
	<p class="muted">MatchPay n’écrit jamais dans votre ERP : vous importez le fichier vous-même. Chaque export est journalisé.</p>
</header>

{#if !s}
	<section class="card pad">
		<p class="muted">Rien à exporter. <a href={resolve('/import')}>Importer un relevé</a>.</p>
	</section>
{:else}
	<section class="card pad sum">
		<div><span class="muted">Validées</span><strong class="num">{approved}</strong></div>
		<div><span class="muted">En attente</span><strong class="num">{pending}</strong></div>
		<div><span class="muted">Écartées</span><strong class="num">{s.by_status.rejected ?? 0}</strong></div>
		<div><span class="muted">Montant validé</span><strong class="num">{money(s.da_approved)}</strong></div>
		<div><span class="muted">Non affecté</span><strong class="num">{money(s.da_unapplied)}</strong></div>
	</section>
	{#if pending > 0}
		<p class="warn">{pending} lignes ne sont pas encore validées : elles ne seront pas dans le fichier d’import. <a href={resolve('/review')}>Continuer la vérification</a></p>
	{/if}
	<ul class="files">
		{#each files as f (f.kind)}
			<li class="card">
				<div>
					<h2>{f.title}</h2>
					<p class="muted">{f.text}</p>
					<p class="only">{f.only}</p>
				</div>
				<a class="btn primary" href={api.exportUrl(f.kind, session.role.id)} download={f.kind}>Télécharger <span class="mono">{f.kind}</span></a>
			</li>
		{/each}
	</ul>
{/if}

<style>
	.head {
		display: grid;
		gap: 0.3rem;
		margin-bottom: 1.25rem;
	}
	.pad {
		padding: 1.1rem 1.25rem;
	}
	.sum {
		display: flex;
		flex-wrap: wrap;
		gap: 1rem 2.5rem;
		margin-bottom: 0.75rem;
	}
	.sum div {
		display: grid;
	}
	.sum strong {
		font-size: 1.25rem;
	}
	.warn {
		background: var(--amber-soft);
		color: var(--text);
		border-radius: var(--radius-sm);
		padding: 0.6rem 0.9rem;
		margin-bottom: 0.75rem;
		font-size: 0.9rem;
	}
	.files {
		list-style: none;
		padding: 0;
		margin: 0;
		display: grid;
		gap: 0.75rem;
	}
	.files li {
		padding: 1.1rem 1.25rem;
		display: flex;
		justify-content: space-between;
		align-items: center;
		gap: 1.5rem;
	}
	.files li div {
		display: grid;
		gap: 0.3rem;
	}
	.only {
		font-size: 0.8rem;
		color: var(--green);
	}
	@media (max-width: 700px) {
		.files li {
			flex-direction: column;
			align-items: stretch;
		}
	}
</style>
