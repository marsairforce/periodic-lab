import type { Facets } from '../molecules/+page.ts';

export interface MaterialSummary {
	id: string;
	name: string;
	formula: string;
	family: string | null;
	tags: string | null;
	crystal_system: string | null;
	space_group: string | null;
	space_group_number: number | null;
	nsites: number | null;
	density: number | null;
	band_gap: number | null;
	energy_above_hull: number | null;
	magnetic_ordering: string | null;
	total_magnetization: number | null;
	source: string;
	seed_only: number; // 1 = offline seed entry, structure not imported yet
}

export const load = async ({ fetch, url }) => {
	const q = url.searchParams.get('q') ?? '';
	const family = url.searchParams.get('family') ?? '';
	const tag = url.searchParams.get('tag') ?? '';
	const element = url.searchParams.get('element') ?? '';
	const ordering = url.searchParams.get('ordering') ?? '';
	const qs = new URLSearchParams();
	if (q) qs.set('q', q);
	if (family) qs.set('family', family);
	if (tag) qs.set('tag', tag);
	if (element) qs.set('element', element);
	if (ordering) qs.set('ordering', ordering);
	const [res, fres] = await Promise.all([fetch(`/api/materials?${qs}`), fetch('/api/materials/facets')]);
	return {
		q,
		family,
		tag,
		element,
		ordering,
		materials: (res.ok ? await res.json() : []) as MaterialSummary[],
		facets: (fres.ok ? await fres.json() : { families: [], tags: [] }) as Facets
	};
};
