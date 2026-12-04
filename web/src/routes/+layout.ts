import { api, type AppStatus, type Summary } from '#lib/api.js';
import type { LayoutLoad } from './$types';

// Single-page app served by the local MatchPay API; all data comes from /api on the same machine.
export const ssr = false;
export const prerender = false;

export const load: LayoutLoad = async ({ fetch, depends }) => {
	depends('app:status');
	let status: AppStatus | null = null;
	let summary: Summary | null = null;
	let offline = false;
	try {
		status = await api.status(fetch);
		if (status.ran) summary = await api.summary(fetch);
	} catch {
		offline = true;
	}
	return { status, summary, offline };
};
