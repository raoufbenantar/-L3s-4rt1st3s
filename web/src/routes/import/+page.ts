import { api } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch }) => {
	const [datasets, health, collect, vpsProof] = await Promise.all([
		api.datasets(fetch),
		api.health(fetch),
		api.sourcesState(fetch),
		api.vpsProof(fetch)
	]);
	return { datasets, profiles: health.profiles, collect, vpsProof };
};
