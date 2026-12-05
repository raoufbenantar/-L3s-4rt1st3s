import { api } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, depends }) => {
	depends('app:status');
	const [audit, quality, biTables, engineLogs] = await Promise.all([
		api.audit(fetch),
		api.quality(fetch),
		api.biTables(fetch),
		api.engineLogs(fetch)
	]);
	return { audit, quality, biTables, engineLogs };
};
