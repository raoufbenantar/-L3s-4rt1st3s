import type { PageLoad } from './$types';

export const load: PageLoad = async ({ parent }) => {
	const { summary } = await parent();
	return { summary };
};
