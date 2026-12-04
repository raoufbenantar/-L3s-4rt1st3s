import { api, type Results } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch }) => {
	let results: Results | null = null;
	try {
		results = await api.results(fetch);
	} catch {
		results = null;
	}
	return { results };
};
