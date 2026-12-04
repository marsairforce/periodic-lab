import { error } from '@sveltejs/kit';
import type { MaterialSummary } from '../+page.ts';

export const load = async ({ fetch, params }) => {
	const res = await fetch(`/api/materials/${encodeURIComponent(params.id)}`);
	if (!res.ok) error(404, 'Material not found');
	return { material: (await res.json()) as MaterialSummary & { cif: string; uses: string | null } };
};
