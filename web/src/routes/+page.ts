import type { Element } from '#lib/types.ts';
export const load = async ({ fetch }) => ({
	elements: (await (await fetch('/api/elements')).json()) as Element[]
});
