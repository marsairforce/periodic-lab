import type { Element } from '#lib/types.ts';

export const load = async ({ fetch }) => {
	const res = await fetch('/api/elements');
	return { elements: (res.ok ? await res.json() : []) as Element[] };
};
