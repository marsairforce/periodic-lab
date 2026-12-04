export type Counts = Record<string, number>;

export const AVOGADRO = 6.02214076e23;

/** Expand parenthesised groups textually: "Ca(OH)2" -> "CaOHOH". Brackets count as parentheses. */
function expandGroups(s: string): string {
	s = s.replace(/[[{]/g, '(').replace(/[\]}]/g, ')');
	for (let guard = 0; guard < 50; guard++) {
		const open = s.lastIndexOf('(');
		if (open < 0) break;
		const close = s.indexOf(')', open);
		if (close < 0) break;
		const digits = /^\d+/.exec(s.slice(close + 1))?.[0] ?? '';
		const times = Math.min(99, Math.max(1, parseInt(digits || '1')));
		s = s.slice(0, open) + s.slice(open + 1, close).repeat(times) + s.slice(close + 1 + digits.length);
	}
	return s;
}

/** Parse a formula strictly (case-sensitive element symbols), with groups, charges and hydrates ("CuSO4·5H2O"). */
export function parseFormula(formula: string, symbols: Set<string>): Counts | null {
	const total: Counts = {};
	const parts = formula.replace(/\s+/g, '').split(/[·.*•]/).filter(Boolean);
	if (!parts.length) return null;
	for (const part of parts) {
		const lead = /^(\d+)(?=[A-Z(])/.exec(part)?.[0] ?? ''; // hydrate coefficient: the 5 in 5H2O
		const mult = lead ? parseInt(lead) : 1;
		const body = expandGroups(part.slice(lead.length)).split(/[-+^]/)[0]; // ignore a trailing charge
		if (!body) return null;
		let i = 0;
		while (i < body.length) {
			const m = /^([A-Z][a-z]?)(\d*)/.exec(body.slice(i));
			if (!m || !symbols.has(m[1])) return null;
			total[m[1]] = (total[m[1]] ?? 0) + mult * (m[2] ? parseInt(m[2]) : 1);
			i += m[0].length;
		}
	}
	return total;
}

/** Fallback for lowercase or loosely typed input ("hcl", "h2so4"): the first reading whose symbols all exist. */
export function parseLenient(formula: string, symbols: Set<string>): Counts | null {
	const lower = new Map([...symbols].map((s) => [s.toLowerCase(), s]));
	const body = expandGroups(formula.replace(/\s+/g, ''));
	if (!body || !/^[A-Za-z0-9]+$/.test(body)) return null;
	const go = (i: number, acc: Counts): Counts | null => {
		if (i === body.length) return acc;
		for (const len of [2, 1]) {
			const sym = lower.get(body.slice(i, i + len).toLowerCase());
			if (!sym || i + len > body.length) continue;
			const digits = /^\d*/.exec(body.slice(i + len))![0];
			const next = { ...acc, [sym]: (acc[sym] ?? 0) + (digits ? parseInt(digits) : 1) };
			const r = go(i + len + digits.length, next);
			if (r) return r;
		}
		return null;
	};
	return go(0, {});
}

/** Hill-order formula string, e.g. {H:2, S:1, O:4} -> "H2O4S" (no carbon: alphabetical). */
export function hill(counts: Counts): string {
	const keys = Object.keys(counts);
	const order = keys.includes('C') ? ['C', ...(keys.includes('H') ? ['H'] : []), ...keys.filter((k) => k !== 'C' && k !== 'H').sort()] : keys.sort();
	return order.map((k) => k + (counts[k] > 1 ? counts[k] : '')).join('');
}

export interface Row {
	symbol: string;
	count: number;
	mass: number; // atomic mass, g/mol
	subtotal: number; // count * mass
	fraction: number; // share of the total mass
}

/** Molar mass and per-element breakdown. Returns null if an element has no known mass. */
export function breakdown(counts: Counts, masses: Map<string, number>): { total: number; rows: Row[] } | null {
	const rows: Row[] = [];
	let total = 0;
	for (const [symbol, count] of Object.entries(counts)) {
		const mass = masses.get(symbol);
		if (mass == null) return null;
		rows.push({ symbol, count, mass, subtotal: mass * count, fraction: 0 });
		total += mass * count;
	}
	for (const r of rows) r.fraction = r.subtotal / total;
	rows.sort((a, b) => b.subtotal - a.subtotal);
	return { total, rows };
}

/** Compact number for converters: plain for ordinary sizes, scientific for very large or small. */
export function fmt(v: number, digits = 4): string {
	if (!isFinite(v)) return '';
	if (v === 0) return '0';
	const a = Math.abs(v);
	return a >= 1e6 || a < 1e-3 ? v.toExponential(3).replace('e+', ' × 10^').replace('e-', ' × 10^-') : Number(v.toPrecision(digits)).toString();
}
