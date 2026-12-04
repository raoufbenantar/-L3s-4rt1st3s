<script lang="ts">
	import { BAND_LABEL, STATUS_LABEL } from '#lib/format.js';

	// Identity v2 (team kit): every status = colour + icon + word. Amber only for the matched moment.
	let { band, status = null }: { band: string | null; status?: string | null } = $props();
	const decided = $derived(!!status && status !== 'proposed');
	const key = $derived(
		status === 'rejected'
			? 'rejected'
			: decided
				? 'done'
				: band === 'confident'
					? 'confident'
					: band === 'review'
						? 'review'
						: band === 'event'
							? 'event'
							: band === 'unmatched'
								? 'unmatched'
								: 'other'
	);
	const text = $derived(decided ? STATUS_LABEL[status!] : (BAND_LABEL[band ?? ''] ?? '—'));
	const GLYPH: Record<string, string> = {
		review: 'M6 6a2 2 0 1 1 2.8 1.8c-.5.3-.8.7-.8 1.2V10M8 12.6v.1',
		unmatched: 'M3.5 12.5l9-9M8 3a5 5 0 1 0 0 10A5 5 0 0 0 8 3z',
		event: 'M3.5 8a4.5 4.5 0 1 0 1.3-3.2M3.5 3v2.4h2.4',
		done: 'M8 2.5a5.5 5.5 0 1 0 0 11 5.5 5.5 0 0 0 0-11zM5.5 8.2l1.8 1.8 3.3-3.6',
		rejected: 'M4.5 4.5l7 7M11.5 4.5l-7 7',
		other: 'M4.5 8h7'
	};
</script>

<span class={['badge', key]}>
	{#if key === 'confident'}
		<!-- the kit's matched moment: amber ring + check -->
		<svg width="14" height="14" viewBox="0 0 16 16" aria-hidden="true">
			<circle cx="8" cy="8" r="5.6" fill="none" stroke="var(--match-fill)" stroke-width="2.2" />
			<path d="M5.6 8.2l1.7 1.7 3.2-3.5" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="square" />
		</svg>
	{:else}
		<svg width="13" height="13" viewBox="0 0 16 16" aria-hidden="true">
			<path d={GLYPH[key]} fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" />
		</svg>
	{/if}{text}
</span>

<style>
	.badge {
		display: inline-flex;
		align-items: center;
		gap: 0.32rem;
		padding: 0.1rem 0.55rem 0.1rem 0.42rem;
		border-radius: 999px;
		font-size: 0.78rem;
		font-weight: 500;
		white-space: nowrap;
	}
	.confident {
		background: var(--match-soft);
		color: var(--match);
	}
	.review {
		background: var(--green-soft);
		color: var(--green);
	}
	.event {
		background: var(--red-soft);
		color: var(--red);
	}
	.done {
		background: var(--blue-soft);
		color: var(--blue);
	}
	.unmatched,
	.other,
	.rejected {
		background: var(--grey-soft);
		color: var(--grey);
	}
	.rejected {
		text-decoration: line-through;
		text-decoration-thickness: 1px;
	}
</style>
