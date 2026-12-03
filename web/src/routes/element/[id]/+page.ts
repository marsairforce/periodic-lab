import type { Element } from '#lib/types.ts';
import { error } from '@sveltejs/kit';

export interface CrystalStructure {
	symbol: string;
	label: string;
	cif: string;
	source: string | null;
	space_group: string | null;
}

export const load = async ({ fetch, params }) => {
	const [res, cres] = await Promise.all([
		fetch(`/api/elements/${params.id}`),
		fetch(`/api/elements/${params.id}/crystals`)
	]);
	if (!res.ok) error(404, 'Element not found');
	return {
		element: (await res.json()) as Element,
		crystals: (cres.ok ? await cres.json() : []) as CrystalStructure[]
	};
};
