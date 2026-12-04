import { api, type Ledger, type Processes } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, parent, depends }) => {
	depends('app:status');
	const { status } = await parent();
	let ledger: Ledger | null = null;
	let processes: Processes | null = null;
	try {
		processes = await api.processes(fetch);
	} catch {
		processes = null;
	}
	if (status?.ran) {
		try {
			ledger = await api.ledger(fetch);
		} catch {
			ledger = null;
		}
	}
	return { ledger, processes };
};
