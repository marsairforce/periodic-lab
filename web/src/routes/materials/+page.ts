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
	source: string;
}

export const load = async ({ fetch, url }) => {
	const q = url.searchParams.get('q') ?? '';
	const family = url.searchParams.get('family') ?? '';
	const tag = url.searchParams.get('tag') ?? '';
	const element = url.searchParams.get('element') ?? '';
	const qs = new URLSearchParams();
	if (q) qs.set('q', q);
	if (family) qs.set('family', family);
	if (tag) qs.set('tag', tag);
	if (element) qs.set('element', element);
	const [res, fres] = await Promise.all([fetch(`/api/materials?${qs}`), fetch('/api/materials/facets')]);
	return {
		q,
		family,
		tag,
		element,
		materials: (res.ok ? await res.json() : []) as MaterialSummary[],
		facets: (fres.ok ? await fres.json() : { families: [], tags: [] }) as Facets
	};
};
