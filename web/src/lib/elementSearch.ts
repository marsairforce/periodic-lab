export interface Searchable {
	atomic_number: number;
	symbol: string;
	name: string;
	category: string | null;
	standard_state: string | null;
}

/** Rank below this only means "belongs to a matching group", not "the element you named". */
export const NAMED_RANK = 40;

/** 0 = no match; higher = better. Empty query matches everything with rank 1. */
export function rank(e: Searchable, query: string): number {
	const q = query.trim().toLowerCase();
	if (!q) return 1;
	const name = e.name.toLowerCase();
	const sym = e.symbol.toLowerCase();
	if (/^\d+$/.test(q) && e.atomic_number === Number(q)) return 100;
	if (sym === q) return 90;
	if (name === q) return 85;
	if (name.startsWith(q)) return 70;
	if (q.length >= 2 && sym.startsWith(q)) return 60;
	if (q.length >= 2 && name.includes(q)) return NAMED_RANK;
	if (q.length >= 3 && (e.category ?? '').toLowerCase().includes(q)) return 20;
	if (q.length >= 3 && (e.standard_state ?? '').toLowerCase() === q) return 20;
	return 0;
}

/** The element Enter should open: the best "named" match, or null if the query only matched whole groups. */
export function bestMatch<T extends Searchable>(elements: T[], query: string): T | null {
	if (!query.trim()) return null;
	let best: T | null = null;
	let bestRank = 0;
	for (const e of elements) {
		const r = rank(e, query);
		if (r > bestRank) {
			best = e;
			bestRank = r;
		}
	}
	return bestRank >= NAMED_RANK ? best : null;
}
