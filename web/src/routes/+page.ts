import { api, type DemoProof, type Ledger, type LineView, type Processes } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, parent, depends }) => {
	depends('app:status');
	const { status } = await parent();
	let ledger: Ledger | null = null;
	let processes: Processes | null = null;
	let lines: LineView[] = [];
	let proof: DemoProof | null = null;
	try {
		processes = await api.processes(fetch);
	} catch {
		processes = null;
	}
	if (status?.ran) {
		const [l, ls, p] = await Promise.allSettled([api.ledger(fetch), api.lines(fetch), api.proof(fetch)]);
		ledger = l.status === 'fulfilled' ? l.value : null;
		lines = ls.status === 'fulfilled' ? ls.value : [];
		proof = p.status === 'fulfilled' ? p.value : null;
	}
	return { ledger, processes, lines, proof };
};
