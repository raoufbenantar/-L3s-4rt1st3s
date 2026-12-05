<script lang="ts">
	// Dashboard hero: the decision in one sentence, the money ring (validated / proposed / to clarify)
	// and the 4-step progress. Continues the midnight header band. Amber is the "rapproché" colour only.
	import { resolve } from '$app/paths';
	import type { AppStatus, Summary } from '#lib/api.js';
	import { moneyShort, pct, date } from '#lib/format.js';
	import mark from '#lib/assets/brand/matchpay-mark-color-on-dark.svg';

	let {
		st,
		s,
		step,
		running,
		onDemo,
		onLoadSet,
		onRun,
		onGuide
	}: {
		st: AppStatus | null;
		s: Summary | null;
		step: number;
		running: boolean;
		onDemo: () => void;
		onLoadSet: (id: string) => void;
		onRun: () => void;
		onGuide: () => void;
	} = $props();

	const activeSeed = $derived(
		st?.source?.startsWith('vps/')
			? 'vps'
			: st?.source?.startsWith('demo2/')
				? 'demo2'
				: st?.source?.startsWith('demo/')
					? 'demo'
					: ''
	);
	const SEEDS = [
		{ id: 'demo', label: 'Démo mensuelle · 415 lignes' },
		{ id: 'demo2', label: 'cp1256 + Arabe · demo2' },
		{ id: 'vps', label: 'Injection VPS · 5 canaux' }
	] as const;

	const total = $derived(s?.da_total ?? 0);
	const validated = $derived(s?.da_approved ?? 0);
	const proposed = $derived(Math.max(0, (s?.da.confident ?? 0) + (s?.da.review ?? 0) - validated));
	const clarify = $derived(Math.max(0, total - validated - proposed));
	const found = $derived(total ? (validated + proposed) / total : 0);
	const R = 84;
	const C = 2 * Math.PI * R;
	const arc = (v: number) => (total ? (v / total) * C : 0);
	const checks = $derived((st as unknown as { checks?: { date_from?: string; date_to?: string } })?.checks);

	const steps = [
		{ n: 1, title: 'Importer', href: '/import' },
		{ n: 2, title: 'Rapprocher', href: '/' },
		{ n: 3, title: 'Vérifier', href: '/review' },
		{ n: 4, title: 'Exporter', href: '/export' }
	] as const;
</script>

<section class="hero" aria-label="Synthèse">
	<div class="copy">
		{#if !st?.loaded}
			<h1 class="wide">Chaque virement, son client.<br />Chaque facture, son paiement.</h1>
			<p class="sub">MatchPay rapproche vos encaissements de vos clients et factures, sur votre machine, et votre comptable valide chaque ligne.</p>
			<div class="ctas">
				<button class="btn primary lg" onclick={onDemo} disabled={running}>{running ? 'Chargement…' : 'Lancer la démo'}</button>
				<a class="btn ghost-dark lg" href={resolve('/import')}>Importer mes fichiers</a>
			</div>
		{:else if !s}
			<h1>{st.counts.lines} lignes importées, prêtes à rapprocher.</h1>
			<p class="sub">{st.counts.customers} clients et {st.counts.invoices} factures ouvertes. Le rapprochement prend environ une seconde.</p>
			<div class="ctas">
				<button class="btn primary lg" onclick={onRun} disabled={running}>{running ? 'Rapprochement…' : 'Lancer le rapprochement'}</button>
				<button class="btn ghost-dark lg" onclick={onGuide}>Démo guidée</button>
			</div>
		{:else}
			{#if checks?.date_from}<p class="period">Relevé du {date(checks.date_from)} au {date(checks.date_to)}</p>{/if}
			<h1><span class="num">{moneyShort(total)}</span> encaissés. <span class="hl num">{s.payments - (s.by_band.unmatched ?? 0)} paiements sur {s.payments}</span> trouvent leur client.</h1>
			<p class="sub">
				{s.by_band.confident ?? 0} propositions sûres, {(s.by_band.review ?? 0) + (s.by_band.unmatched ?? 0)} à vérifier, {s.events} chèques rejetés. Votre comptable valide chaque ligne.
			</p>
			<div class="ctas">
				<a class="btn primary lg" href={resolve('/review')}>Ouvrir la file de vérification</a>
				<button class="btn ghost-dark lg" onclick={onGuide}>Démo guidée</button>
				<button class="link" onclick={onRun} disabled={running}>{running ? 'Rapprochement…' : 'Relancer'}</button>
			</div>
		{/if}
		<div class="seedbar" aria-label="Jeux de données de démonstration">
			<span class="seedlbl">Jeux synthétiques :</span>
			{#each SEEDS as seed (seed.id)}
				<button
					class={['seedbtn', { on: activeSeed === seed.id }]}
					onclick={() => onLoadSet(seed.id)}
					disabled={running}
				>
					{seed.label}
				</button>
			{/each}
		</div>
	</div>

	<div class="visual" aria-hidden={!s}>
		{#if s}
			<figure class="ring" aria-label="Part des encaissements rapprochés">
				<svg viewBox="0 0 200 200" width="220" height="220">
					<circle cx="100" cy="100" r={R} class="track" />
					<circle cx="100" cy="100" r={R} class="seg prop" style:stroke-dasharray={`${arc(proposed + validated)} ${C}`} />
					{#if validated > 0}<circle cx="100" cy="100" r={R} class="seg val" style:stroke-dasharray={`${arc(validated)} ${C}`} />{/if}
				</svg>
				<figcaption>
					<strong class="num">{pct(validated > 0 ? validated / total : found)}</strong>
					<span>{validated > 0 ? 'validés' : 'proposés'}</span>
				</figcaption>
			</figure>
			<ul class="legend">
				<li><i class="val"></i><span>Validés</span><b class="num">{moneyShort(validated)}</b></li>
				<li><i class="prop"></i><span>Proposés, à valider</span><b class="num">{moneyShort(proposed)}</b></li>
				<li><i class="cl"></i><span>Sans client proposé</span><b class="num">{moneyShort(clarify)}</b></li>
			</ul>
		{:else}
			<img class="mark" src={mark} alt="" width="230" height="128" />
		{/if}
	</div>

	<ol class="stepper" aria-label="Étapes Bank Match">
		{#each steps as x (x.n)}
			<li class={{ done: step > x.n, current: step === x.n }}>
				<a href={resolve(x.href)}>
					<span class="n num">{step > x.n ? '✓' : x.n}</span>
					<span class="t">{x.title}</span>
				</a>
			</li>
		{/each}
	</ol>
</section>

<style>
	.hero {
		position: relative;
		display: grid;
		grid-template-columns: minmax(0, 1.35fr) minmax(0, 1fr);
		grid-template-areas: 'copy visual' 'steps steps';
		gap: 1.5rem 2.5rem;
		padding: 2.4rem 2.6rem 1.4rem;
		margin: 0 0 1.25rem;
		border-radius: var(--radius);
		color: #f4f4f6;
		background:
			radial-gradient(ellipse 60% 90% at 85% 10%, rgb(124 58 237 / 32%), transparent 70%),
			radial-gradient(ellipse 50% 70% at 0% 100%, rgb(124 58 237 / 18%), transparent 70%),
			var(--header-bg);
		border: 1px solid rgb(167 139 250 / 22%);
		overflow: hidden;
	}
	.copy {
		grid-area: copy;
		align-self: center;
	}
	.visual {
		grid-area: visual;
		display: flex;
		align-items: center;
		justify-content: center;
		gap: 1.6rem;
	}
	.period {
		margin: 0 0 0.6rem;
		font-size: 0.88rem;
		color: #a9a9c2;
	}
	h1 {
		color: #f4f4f6;
		margin: 0;
		font-family: var(--font-display);
		font-size: clamp(1.9rem, 3.2vw, 2.85rem);
		line-height: 1.1;
		letter-spacing: -0.02em;
		max-width: 22ch;
		text-wrap: balance;
	}
	h1.wide {
		max-width: none;
	}
	.hl {
		color: #fbbf24;
	}
	.sub {
		margin: 0.9rem 0 1.4rem;
		max-width: 52ch;
		font-size: 1.05rem;
		line-height: 1.55;
		color: #cfcfe0;
	}
	.ctas {
		display: flex;
		flex-wrap: wrap;
		gap: 0.6rem;
		align-items: center;
	}
	.btn.lg {
		min-height: 46px;
		padding: 0 1.3rem;
		font-size: 1rem;
	}
	.ghost-dark {
		background: rgb(255 255 255 / 6%);
		border-color: rgb(255 255 255 / 22%);
		color: #f4f4f6;
	}
	.ghost-dark:hover {
		background: rgb(255 255 255 / 12%);
	}
	.link {
		background: none;
		border: 0;
		color: #a9a9c2;
		font: inherit;
		text-decoration: underline;
		text-underline-offset: 3px;
		cursor: pointer;
		padding: 0 0.4rem;
	}
	.link:hover {
		color: #f4f4f6;
	}
	.seedbar {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.45rem;
		margin-top: 1rem;
	}
	.seedlbl {
		font-size: 0.78rem;
		color: #a9a9c2;
		margin-right: 0.2rem;
	}
	.seedbtn {
		border: 1px solid rgb(255 255 255 / 16%);
		background: rgb(255 255 255 / 5%);
		color: #cfcfe0;
		font-size: 0.8rem;
		font-weight: 500;
		padding: 0.28rem 0.65rem;
		border-radius: 999px;
		cursor: pointer;
		transition: background var(--dur-fast) var(--ease-out), border-color var(--dur-fast) var(--ease-out);
	}
	.seedbtn:hover {
		background: rgb(255 255 255 / 12%);
		color: #f4f4f6;
	}
	.seedbtn.on {
		border-color: #fbbf24;
		background: rgb(245 158 11 / 16%);
		color: #fbbf24;
	}
	.ring {
		position: relative;
		margin: 0;
		flex: none;
	}
	.ring svg {
		display: block;
		transform: rotate(-90deg);
	}
	.track,
	.seg {
		fill: none;
		stroke-width: 18;
	}
	.track {
		stroke: rgb(255 255 255 / 9%);
	}
	.seg {
		stroke-linecap: round;
		transition: stroke-dasharray 1.1s cubic-bezier(0.16, 1, 0.3, 1);
	}
	.prop {
		stroke: #8b5cf6;
	}
	.val {
		stroke: #f59e0b;
	}
	figcaption {
		position: absolute;
		inset: 0;
		display: grid;
		place-content: center;
		text-align: center;
	}
	figcaption strong {
		font-family: var(--font-display);
		font-size: 2.3rem;
		line-height: 1;
	}
	figcaption span {
		font-size: 0.85rem;
		color: #a9a9c2;
		margin-top: 0.3rem;
	}
	.legend {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.75rem;
		min-width: 12rem;
	}
	.legend li {
		display: grid;
		grid-template-columns: 12px 1fr;
		column-gap: 0.6rem;
		align-items: center;
	}
	.legend i {
		width: 12px;
		height: 12px;
		border-radius: 4px;
	}
	.legend i.val {
		background: #f59e0b;
	}
	.legend i.prop {
		background: #8b5cf6;
	}
	.legend i.cl {
		background: rgb(255 255 255 / 22%);
	}
	.legend span {
		font-size: 0.85rem;
		color: #a9a9c2;
	}
	.legend b {
		grid-column: 2;
		font-family: var(--font-display);
		font-size: 1.15rem;
		font-weight: 700;
	}
	.mark {
		width: min(230px, 80%);
		height: auto;
		filter: drop-shadow(0 18px 40px rgb(124 58 237 / 35%));
	}
	.stepper {
		grid-area: steps;
		list-style: none;
		margin: 0.4rem 0 0;
		padding: 1.1rem 0 0;
		border-top: 1px solid rgb(255 255 255 / 10%);
		display: grid;
		grid-template-columns: repeat(4, 1fr);
		gap: 0.5rem;
	}
	.stepper a {
		display: flex;
		align-items: center;
		gap: 0.6rem;
		color: #a9a9c2;
		text-decoration: none;
		padding: 0.35rem 0.5rem;
		border-radius: var(--radius-sm);
	}
	.stepper a:hover {
		background: rgb(255 255 255 / 6%);
		color: #f4f4f6;
	}
	.stepper .n {
		display: grid;
		place-items: center;
		width: 28px;
		height: 28px;
		border-radius: 50%;
		border: 1.5px solid rgb(255 255 255 / 25%);
		font-size: 0.85rem;
		flex: none;
	}
	.stepper .done .n {
		background: #8b5cf6;
		border-color: #8b5cf6;
		color: #fff;
	}
	.stepper .current a {
		color: #f4f4f6;
	}
	.stepper .current .n {
		border-color: #fbbf24;
		color: #fbbf24;
		box-shadow: 0 0 0 4px rgb(251 191 36 / 15%);
	}
	.stepper .t {
		font-weight: 600;
		font-size: 0.95rem;
	}
	@media (prefers-reduced-motion: no-preference) {
		.copy,
		.visual {
			animation: rise 0.7s cubic-bezier(0.16, 1, 0.3, 1) both;
		}
		.visual {
			animation-delay: 0.08s;
		}
		.seg {
			animation: draw 1.2s cubic-bezier(0.16, 1, 0.3, 1) 0.15s both;
		}
	}
	@keyframes rise {
		from {
			opacity: 0;
			transform: translateY(10px);
		}
	}
	@keyframes draw {
		from {
			stroke-dasharray: 0 999;
		}
	}
	@media (max-width: 900px) {
		.hero {
			grid-template-columns: 1fr;
			grid-template-areas: 'copy' 'visual' 'steps';
			padding: 1.6rem 1.3rem 1.1rem;
		}
		.visual {
			justify-content: flex-start;
			flex-wrap: wrap;
		}
		.ring svg {
			width: 170px;
			height: 170px;
		}
		.stepper {
			grid-template-columns: repeat(2, 1fr);
		}
	}
</style>
