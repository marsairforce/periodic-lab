import { error } from '@sveltejs/kit';
import type { Element } from '#lib/types.ts';
import type { MaterialSummary } from '../+page.ts';

export const load = async ({ fetch, params }) => {
	const [res, eres] = await Promise.all([fetch(`/api/materials/${encodeURIComponent(params.id)}`), fetch('/api/elements')]);
	if (!res.ok) error(404, 'Material not found');
	return { elements: (eres.ok ? await eres.json() : []) as Element[], material: (await res.json()) as MaterialSummary & { cif: string; uses: string | null } };
};
