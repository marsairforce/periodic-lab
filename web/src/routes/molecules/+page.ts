export interface MoleculeSummary {
	cid: number;
	name: string;
	iupac_name: string | null;
	formula: string;
	molecular_weight: number | null;
	smiles: string;
	inchikey: string | null;
	family: string | null;
	tags: string | null;
	source: string | null; // 'seed' name-only | 'snapshot' bundled PubChem snapshot | 'pubchem' importer-enriched
	seed_only: number; // 1 = name-only seed entry, no structure yet
}

export interface Facets {
	families: [string, number][];
	tags: [string, number][];
	orderings?: [string, number][];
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
	const [res, fres] = await Promise.all([fetch(`/api/molecules?${qs}`), fetch('/api/molecules/facets')]);
	return {
		q,
		family,
		tag,
		element,
		molecules: (res.ok ? await res.json() : []) as MoleculeSummary[],
		facets: (fres.ok ? await fres.json() : { families: [], tags: [] }) as Facets
	};
};
