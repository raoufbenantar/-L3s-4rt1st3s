<script lang="ts">
	// Identity v2 (team kit): Space Grotesk + Inter, Arabic fallbacks Readex Pro + IBM Plex Sans Arabic. All bundled.
	import '@fontsource-variable/space-grotesk';
	import '@fontsource-variable/inter';
	import '@fontsource-variable/readex-pro';
	import '@fontsource/ibm-plex-sans-arabic/400.css';
	import '@fontsource/ibm-plex-sans-arabic/500.css';
	import '@fontsource/ibm-plex-mono/400.css';
	import '../app.css';
	import favicon from '#lib/assets/favicon.svg';
	import lockupDark from '#lib/assets/brand/matchpay-lockup-on-dark.svg';
	import { page } from '$app/state';
	import { resolve } from '$app/paths';
	import { ROLES, Session, setSession } from '#lib/session.svelte.js';
	import { toasts } from '#lib/toast.svelte.js';
	import DemoGuide from '#lib/components/DemoGuide.svelte';
	import type { LayoutProps } from './$types';

	let { children, data }: LayoutProps = $props();

	const session = new Session();
	setSession(session);

	// The three pillars: 1 Collect → 2 Organize → 3 Serve (extensions; Bank Match first).
	const home = { href: resolve('/'), id: '/', label: 'Vue d’ensemble', short: 'Accueil', icon: 'M3 12l9-8 9 8M5 10v10h14V10' };
	const collect = { href: resolve('/import'), id: '/import', label: 'Sources', short: 'Collecte', icon: 'M12 3v12m0 0l-4-4m4 4l4-4M4 17v3h16v-3' };
	const organize = { href: resolve('/audit'), id: '/audit', label: 'Données', short: 'Données', icon: 'M4 6c0-1.7 3.6-3 8-3s8 1.3 8 3-3.6 3-8 3-8-1.3-8-3zm0 0v12c0 1.7 3.6 3 8 3s8-1.3 8-3V6M4 12c0 1.7 3.6 3 8 3s8-1.3 8-3' };
	const review = { href: resolve('/review'), id: '/review', label: 'Vérifier', short: 'Vérifier', icon: 'M9 11l3 3 8-8M20 12v7H4V5h11' };
	const exportNav = { href: resolve('/export'), id: '/export', label: 'Exporter', short: 'Exporter', icon: 'M12 15V3m0 0L8 7m4-4l4 4M4 17v3h16v-3' };
	const catalogNav = { href: resolve('/catalog'), id: '/catalog', label: 'Catalogue', short: 'Catalogue', icon: 'M4 5h16M4 12h16M4 19h10' };
	const processNav = { href: resolve('/processes'), id: '/processes', label: 'Processus', short: 'Agent', icon: 'M5 12h4l2-5 2 10 2-5h4' };
	const proof = { href: resolve('/results'), id: '/results', label: 'Preuve IA', short: 'Preuve', icon: 'M4 20V10m6 10V4m6 16v-7m4 7H2' };
	const groups = [
		{ id: 'home', pillar: '', items: [home] },
		{ id: 'p1', pillar: 'Moteur de collecte', items: [collect] },
		{ id: 'p2', pillar: 'Plateforme BI', items: [organize, catalogNav] },
		{ id: 'p3', pillar: 'Automatisations · Bank Match', items: [review, exportNav, proof] },
		{ id: 'p4', pillar: 'Agent', items: [processNav] }
	];
	const mobileNav = [home, collect, catalogNav, review, exportNav, processNav];
	const toReview = $derived((data.summary?.by_band?.review ?? 0) + (data.summary?.by_band?.unmatched ?? 0) + (data.summary?.events_pending ?? 0));
	const isActive = (id: string) => (id === '/' ? page.route.id === '/' : page.route.id?.startsWith(id));
</script>

<svelte:head>
	<link rel="icon" href={favicon} />
	<title>MatchPay</title>
</svelte:head>

<a class="skip" href="#main">Aller au contenu</a>

<header class="top">
	<div class="inner">
		<a class="brand" href={resolve('/')} aria-label="MatchPay, accueil">
			<img src={lockupDark} alt="MatchPay" width="128" height="34" />
		</a>
		<nav aria-label="Navigation principale" class="desk">
			{#each groups as g (g.id)}
				<div class={['group', g.id]}>
					{#if g.pillar}<span class="pillar">{g.pillar}</span>{/if}
					<div class="links">
						{#each g.items as item (item.id)}
							<a href={item.href} aria-current={isActive(item.id) ? 'page' : undefined}>
								{item.label}
								{#if item.id === '/review' && toReview > 0}<span class="count num">{toReview}</span>{/if}
							</a>
						{/each}
					</div>
				</div>
			{/each}
		</nav>
		<div class="right">
			<span class="local" title="Tout tourne sur cette machine. Aucun appel externe.">
				<svg width="14" height="14" viewBox="0 0 24 24" aria-hidden="true"><path d="M12 3l7 3v6c0 4.5-3 7.5-7 9-4-1.5-7-4.5-7-9V6z" fill="none" stroke="currentColor" stroke-width="2" /></svg>
				Local
			</span>
			<label class="role">
				<span class="sr-only">Rôle (démo)</span>
				<select value={session.role.id} onchange={(e) => session.setRole(e.currentTarget.value)}>
					{#each ROLES as r (r.id)}<option value={r.id}>{r.label}</option>{/each}
				</select>
			</label>
		</div>
	</div>
	{#if data.status?.source}
		<div class="source">
			<span class="muted">Relevé :</span>
			<span class="mono">{data.status.source}</span>
			{#if data.status.source.includes('SYNTHETIC')}<span class="synth">Données synthétiques</span>{/if}
		</div>
	{/if}
</header>

<main id="main">
	{@render children()}
</main>

<nav class="tabbar" aria-label="Navigation mobile">
	{#each mobileNav as item (item.id)}
		<a href={item.href} aria-current={isActive(item.id) ? 'page' : undefined}>
			<svg width="22" height="22" viewBox="0 0 24 24" aria-hidden="true"><path d={item.icon} fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" /></svg>
			<span>{item.short}</span>
			{#if item.id === '/review' && toReview > 0}<span class="pip num">{toReview}</span>{/if}
		</a>
	{/each}
</nav>

<DemoGuide />

<div class="toasts" aria-live="polite">
	{#each toasts.items as t (t.id)}
		<div class={['toast', t.kind]} role={t.kind === 'error' ? 'alert' : 'status'}>
			<span>{t.text}</span>
			<button class="btn ghost sm" onclick={() => toasts.dismiss(t.id)} aria-label="Fermer">×</button>
		</div>
	{/each}
</div>

<style>
	.skip {
		position: absolute;
		left: -999px;
	}
	.skip:focus {
		left: 1rem;
		top: 1rem;
		z-index: 100;
		background: var(--surface);
		padding: 0.5rem 1rem;
	}
	/* Identity v2: ink header bar, paper wordmark, paper pill for the current page */
	.top {
		position: sticky;
		top: 0;
		z-index: 20;
		background: var(--header-bg);
		color: var(--header-text);
		box-shadow: 0 1px 0 rgb(0 0 0 / 20%);
	}
	.inner {
		max-width: 1320px;
		margin: 0 auto;
		display: flex;
		align-items: center;
		gap: 1.5rem;
		padding: 0.6rem 1.25rem;
	}
	.brand {
		display: flex;
		align-items: center;
		gap: 0.55rem;
		text-decoration: none;
		color: var(--header-text);
	}
	.brand {
		min-height: 44px;
	}
	.brand img {
		display: block;
		height: 34px;
		width: auto;
	}
	.desk {
		display: flex;
		align-items: flex-end;
		gap: 0.35rem;
		flex: 1;
	}
	.group {
		display: flex;
		flex-direction: column;
		gap: 0.1rem;
		padding-left: 0.6rem;
		border-left: 1px solid color-mix(in srgb, var(--header-text) 14%, transparent);
	}
	.group.home {
		border-left: 0;
		padding-left: 0;
	}
	.pillar {
		font-family: var(--font-display);
		font-size: 0.75rem;
		font-weight: 600;
		color: var(--header-accent);
		padding-left: 0.7rem;
		white-space: nowrap;
	}
	.group.p3 .pillar {
		color: var(--match-fill);
	}
	.links {
		display: flex;
		gap: 0.1rem;
	}
	.desk a {
		position: relative;
		display: flex;
		align-items: center;
		gap: 0.4rem;
		padding: 0.45rem 0.7rem;
		border-radius: 8px;
		color: var(--header-muted);
		text-decoration: none;
		font-weight: 500;
		font-size: 0.92rem;
		white-space: nowrap;
	}
	.desk a:hover {
		color: var(--header-text);
		background: color-mix(in srgb, var(--header-text) 10%, transparent);
	}
	.desk a[aria-current='page'] {
		color: var(--header-bg);
		background: var(--header-text);
	}
	.count {
		background: var(--action);
		color: var(--on-action);
		border-radius: 8px;
		font-size: 0.75rem;
		padding: 0 0.42rem;
		line-height: 1.35;
	}
	.right {
		display: flex;
		align-items: center;
		gap: 0.6rem;
		margin-left: auto;
	}
	.local {
		display: inline-flex;
		align-items: center;
		gap: 0.3rem;
		font-size: 0.78rem;
		color: var(--header-accent);
		border: 1px solid color-mix(in srgb, var(--header-accent) 45%, transparent);
		padding: 0.1rem 0.55rem;
		border-radius: 8px;
	}
	.role select {
		border: 1px solid color-mix(in srgb, var(--header-text) 30%, transparent);
		background: transparent;
		color: var(--header-text);
		border-radius: 8px;
		padding: 0.3rem 0.6rem;
		font-size: 0.85rem;
	}
	.role option {
		color: var(--midnight);
	}
	.source {
		color: var(--header-muted);
		max-width: 1320px;
		margin: 0 auto;
		padding: 0 1.25rem 0.45rem;
		font-size: 0.8rem;
		display: flex;
		gap: 0.5rem;
		align-items: center;
		flex-wrap: wrap;
		row-gap: 0.25rem;
		min-width: 0;
	}
	.source .mono {
		overflow-wrap: anywhere;
	}
	.source .mono {
		color: var(--header-text);
	}
	.synth {
		font-size: 0.75rem;
		color: var(--on-action);
		background: var(--action);
		border-radius: 8px;
		padding: 0 0.5rem;
	}
	main {
		max-width: 1320px;
		margin: 0 auto;
		padding: 1.5rem 1.25rem 5rem;
	}
	.tabbar {
		display: none;
	}
	.toasts {
		position: fixed;
		right: 1rem;
		bottom: 1rem;
		display: grid;
		gap: 0.5rem;
		z-index: 60;
		max-width: min(420px, calc(100vw - 2rem));
	}
	.toast {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		justify-content: space-between;
		padding: 0.5rem 0.5rem 0.5rem 0.9rem;
		border-radius: var(--radius-sm);
		background: var(--text);
		color: var(--bg);
		box-shadow: var(--shadow);
		font-size: 0.9rem;
	}
	.toast.error {
		background: var(--red);
		color: #fff;
	}
	.toast .btn {
		color: inherit;
	}

	@media (max-width: 1180px) {
		.ext,
		.local {
			display: none;
		}
		.desk a {
			padding: 0.45rem 0.5rem;
			font-size: 0.88rem;
		}
	}
	@media (max-width: 900px) {
		.desk {
			display: none;
		}
		.inner {
			padding: 0.55rem 1rem;
		}
		main {
			padding: 1rem 1rem 6rem;
		}
		.source {
			padding: 0 1rem 0.45rem;
		}
		.tabbar {
			display: grid;
			grid-template-columns: repeat(6, 1fr);
			position: fixed;
			bottom: 0;
			left: 0;
			right: 0;
			z-index: 30;
			background: var(--surface);
			border-top: 1px solid var(--border);
			padding-bottom: env(safe-area-inset-bottom);
		}
		.tabbar a {
			position: relative;
			display: flex;
			flex-direction: column;
			align-items: center;
			gap: 0.1rem;
			padding: 0.45rem 0 0.4rem;
			font-size: 0.75rem;
			color: var(--text-3);
			text-decoration: none;
		}
		.tabbar a[aria-current='page'] {
			color: var(--green);
		}
		.pip {
			position: absolute;
			top: 0.2rem;
			left: calc(50% + 6px);
			background: var(--amber);
			color: var(--surface);
			font-size: 0.75rem;
			border-radius: 8px;
			padding: 0 0.32rem;
		}
		.toasts {
			bottom: 5rem;
		}
	}
</style>
