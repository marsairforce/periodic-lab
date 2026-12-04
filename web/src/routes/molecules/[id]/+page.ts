import { error } from '@sveltejs/kit';
import type { Element } from '#lib/types.ts';
import type { MoleculeSummary } from '../+page.ts';

export const load = async ({ fetch, params }) => {
	const [res, eres] = await Promise.all([fetch(`/api/molecules/${encodeURIComponent(params.id)}`), fetch('/api/elements')]);
	if (!res.ok) error(404, 'Molecule not found');
	return { elements: (eres.ok ? await eres.json() : []) as Element[], molecule: (await res.json()) as MoleculeSummary & { sdf_3d: string | null; model_source: string | null; uses: string | null } };
};
