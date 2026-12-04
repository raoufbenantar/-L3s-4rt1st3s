import { api } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, depends }) => {
	depends('app:status');
	const [audit, quality] = await Promise.all([api.audit(fetch), api.quality(fetch)]);
	return { audit, quality };
};
