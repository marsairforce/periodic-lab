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
	const [res, cres, sres, lres] = await Promise.all([
		fetch(`/api/elements/${params.id}`),
		fetch(`/api/elements/${params.id}/crystals`),
		fetch(`/api/elements/${params.id}/spectrum`),
		fetch('/api/elements')
	]);
	if (!res.ok) error(404, 'Element not found');
	const element = (await res.json()) as Element;
	const all = (lres.ok ? await lres.json() : []) as Element[];
	const at = (z: number) => all.find((x) => x.atomic_number === z) ?? null;
	return {
		element,
		prev: at(element.atomic_number - 1),
		next: at(element.atomic_number + 1),
		crystals: (cres.ok ? await cres.json() : []) as CrystalStructure[],
		spectrum: (sres.ok ? await sres.json() : []) as { wavelength_nm: number; intensity: number }[]
	};
};
