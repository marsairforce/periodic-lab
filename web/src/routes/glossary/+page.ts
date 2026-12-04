export interface GlossaryEntry {
	slug: string;
	term: string;
	category: string;
	definition: string;
	see_also: string[];
}

export const load = async ({ fetch }) => {
	const res = await fetch('/api/glossary');
	return { entries: (res.ok ? await res.json() : []) as GlossaryEntry[] };
};
