import { api } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, depends }) => {
	depends('app:catalog');
	const [catalog, ontology, jobs] = await Promise.all([api.catalog(fetch), api.ontology(fetch), api.jobs(fetch)]);
	return { catalog, ontology, jobs };
};
