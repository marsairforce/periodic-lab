import { error } from '@sveltejs/kit';
import type { MoleculeSummary } from '../+page.ts';

export const load = async ({ fetch, params }) => {
	const res = await fetch(`/api/molecules/${encodeURIComponent(params.id)}`);
	if (!res.ok) error(404, 'Molecule not found');
	return { molecule: (await res.json()) as MoleculeSummary & { sdf_3d: string | null; model_source: string | null; uses: string | null } };
};
