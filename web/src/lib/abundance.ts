import type { Element } from './types.ts';

export type AbundanceKey = 'crust_ppm' | 'ocean_mg_l' | 'solar_ppma' | 'human_ppm';

export const ABUNDANCE: { key: AbundanceKey; label: string; where: string; unit: string }[] = [
	{ key: 'crust_ppm', label: 'Earth’s crust', where: 'by mass', unit: 'ppm' },
	{ key: 'ocean_mg_l', label: 'Seawater', where: 'concentration', unit: 'mg/L' },
	{ key: 'solar_ppma', label: 'Solar System', where: 'by number of atoms (a stand-in for the universe)', unit: 'ppm of atoms' },
	{ key: 'human_ppm', label: 'Human body', where: 'by mass', unit: 'ppm' }
];

const sig = (v: number, n = 3) => String(Number(v.toPrecision(n)));

/** "46.1%" for big shares, otherwise "0.004 ppm" with the unit. Values are ppm-like (parts per million). */
export function fmtAbundance(v: number, unit: string): string {
	if (unit === 'mg/L') return v >= 1000 ? `${Number((v / 1000).toPrecision(3))} g/L` : `${sig(v)} mg/L`;
	if (v >= 10000) return `${sig(v / 10000)}%`;
	return `${sig(v)} ppm`;
}

/** Rank (1 = most abundant) and the log-scale range of one abundance column over all elements. */
export function abundanceStats(all: Element[], key: AbundanceKey, value: number) {
	const vals = all.map((e) => e[key]).filter((v): v is number => v != null && v > 0);
	const lo = Math.log10(Math.min(...vals)), hi = Math.log10(Math.max(...vals));
	return {
		rank: vals.filter((v) => v > value).length + 1,
		of: vals.length,
		t: hi === lo ? 1 : Math.max(0.02, (Math.log10(value) - lo) / (hi - lo))
	};
}
