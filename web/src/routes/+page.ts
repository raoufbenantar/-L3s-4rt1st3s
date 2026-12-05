import {
	api,
	type DemoProof,
	type EngineLogs,
	type Ledger,
	type LineView,
	type Processes,
	type VpsProof
} from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, parent, depends }) => {
	depends('app:status');
	const { status } = await parent();
	let ledger: Ledger | null = null;
	let processes: Processes | null = null;
	let lines: LineView[] = [];
	let proof: DemoProof | null = null;
	let engineLogs: EngineLogs | null = null;
	let vpsProof: VpsProof | null = null;

	const [procRes, vpsRes, logRes] = await Promise.allSettled([
		api.processes(fetch),
		api.vpsProof(fetch),
		api.engineLogs(fetch)
	]);
	processes = procRes.status === 'fulfilled' ? procRes.value : null;
	vpsProof = vpsRes.status === 'fulfilled' ? vpsRes.value : null;
	engineLogs = logRes.status === 'fulfilled' ? logRes.value : null;

	if (status?.ran) {
		const [l, ls, p] = await Promise.allSettled([api.ledger(fetch), api.lines(fetch), api.proof(fetch)]);
		ledger = l.status === 'fulfilled' ? l.value : null;
		lines = ls.status === 'fulfilled' ? ls.value : [];
		proof = p.status === 'fulfilled' ? p.value : null;
	}
	return { ledger, processes, lines, proof, engineLogs, vpsProof };
};
