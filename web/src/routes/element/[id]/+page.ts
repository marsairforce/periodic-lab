import type { Element } from '#lib/types.ts';
import { ABUNDANCE, abundanceStats } from '#lib/abundance.ts';
import { error } from '@sveltejs/kit';
import type { MaterialSummary } from '../../materials/+page.ts';
import type { MoleculeSummary } from '../../molecules/+page.ts';

export interface CrystalStructure {
	symbol: string;
	label: string;
	cif: string;
	source: string | null;
	space_group: string | null;
}

export interface Isotope {
	label: string;
	mass_number: number;
	atomic_mass: number;
	abundance: number;
	stable: number | null;
	half_life: string | null;
	decay: string | null;
}

export const load = async ({ fetch, params }) => {
	const [res, cres, sres, lres, ires] = await Promise.all([
		fetch(`/api/elements/${params.id}`),
		fetch(`/api/elements/${params.id}/crystals`),
		fetch(`/api/elements/${params.id}/spectrum`),
		fetch('/api/elements'),
		fetch(`/api/elements/${params.id}/isotopes`)
	]);
	if (!res.ok) error(404, 'Element not found');
	const element = (await res.json()) as Element;
	// compounds containing this element (the API tokenizes formulas, so C never matches Ca/Cu)
	const [mres, mores] = await Promise.all([
		fetch(`/api/materials?element=${encodeURIComponent(element.symbol)}`),
		fetch(`/api/molecules?element=${encodeURIComponent(element.symbol)}`)
	]);
	const all = (lres.ok ? await lres.json() : []) as Element[];
	const at = (z: number) => all.find((x) => x.atomic_number === z) ?? null;
	const abundance = ABUNDANCE.flatMap((a) => {
		const v = element[a.key];
		return v != null && v > 0 ? [{ ...a, value: v, ...abundanceStats(all, a.key, v) }] : [];
	});
	return {
		abundance,
		element,
		materials: (mres.ok ? await mres.json() : []) as MaterialSummary[],
		molecules: (mores.ok ? await mores.json() : []) as MoleculeSummary[],
		prev: at(element.atomic_number - 1),
		next: at(element.atomic_number + 1),
		crystals: (cres.ok ? await cres.json() : []) as CrystalStructure[],
		isotopes: (ires.ok ? await ires.json() : []) as Isotope[],
		spectrum: (sres.ok ? await sres.json() : []) as { wavelength_nm: number; intensity: number }[]
	};
};
