<script lang="ts">
	import type { Route } from '#lib/api.js';
	let { route, p }: { route: Route | string; p?: number } = $props();
	const LABEL: Record<string, string> = { accept: 'Accepté', escalate: 'Escaladé (Système 2)', human: 'Revue humaine' };
</script>

<span class={['rb', route]} title="p ≥ 0,85 accepté · 0,50–0,85 escaladé · < 0,50 revue humaine">
	{LABEL[route] ?? route}{#if p !== undefined}<span class="num"> · {p.toFixed(2).replace('.', ',')}</span>{/if}
</span>

<style>
	.rb {
		display: inline-block;
		font-size: 0.78rem;
		padding: 0.1rem 0.5rem;
		border-radius: 999px;
		white-space: nowrap;
		border: 1px solid var(--border);
	}
	.accept {
		background: var(--green-soft);
		color: var(--green);
	}
	.escalate {
		background: var(--blue-soft);
		color: var(--blue);
	}
	.human {
		background: var(--amber-soft);
		color: var(--amber);
	}
</style>
