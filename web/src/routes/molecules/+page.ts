export interface MoleculeSummary {
	cid: number;
	name: string;
	iupac_name: string | null;
	formula: string;
	molecular_weight: number | null;
	smiles: string;
	inchikey: string | null;
}

export const load = async ({ fetch, url }) => {
	const q = url.searchParams.get('q') ?? '';
	const res = await fetch(`/api/molecules${q ? `?q=${encodeURIComponent(q)}` : ''}`);
	return { q, molecules: (res.ok ? await res.json() : []) as MoleculeSummary[] };
};
