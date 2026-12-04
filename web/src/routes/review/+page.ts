import { api, type LineView } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, parent }) => {
	const { status } = await parent();
	const lines: LineView[] = status?.ran ? await api.lines(fetch) : [];
	return { lines, ran: !!status?.ran };
};
