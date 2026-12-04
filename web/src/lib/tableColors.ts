import type { Element } from './types.ts';

export type ColorMode =
	| 'cpk'
	| 'category'
	| 'phase'
	| 'electronegativity'
	| 'density'
	| 'melting_point'
	| 'boiling_point'
	| 'atomic_radius'
	| 'ionization_energy'
	| 'electron_affinity'
	| 'atomic_mass'
	| 'crust_ppm'
	| 'ocean_mg_l'
	| 'solar_ppma';

export const NO_DATA = '#6b7686';

interface NumericDef {
	label: string;
	unit: string;
	get: (e: Element) => number | null;
	log?: boolean; // spans orders of magnitude, so colour on a log scale
	digits: number;
}

/** The properties that can colour the table as a gradient. */
export const NUMERIC: Record<string, NumericDef> = {
	electronegativity: { label: 'Electronegativity', unit: '', get: (e) => e.electronegativity, digits: 2 },
	density: { label: 'Density', unit: 'g/cm³', get: (e) => e.density, log: true, digits: 2 },
	melting_point: { label: 'Melting point', unit: 'K', get: (e) => e.melting_point, digits: 0 },
	boiling_point: { label: 'Boiling point', unit: 'K', get: (e) => e.boiling_point, digits: 0 },
	atomic_radius: { label: 'Atomic radius', unit: 'pm', get: (e) => e.atomic_radius, digits: 0 },
	ionization_energy: { label: 'Ionization energy', unit: 'eV', get: (e) => e.ionization_energy, digits: 2 },
	electron_affinity: { label: 'Electron affinity', unit: 'eV', get: (e) => e.electron_affinity, digits: 2 },
	atomic_mass: { label: 'Atomic mass', unit: 'u', get: (e) => e.atomic_mass, log: true, digits: 1 },
	crust_ppm: { label: 'Abundance in Earth’s crust', unit: 'ppm', get: (e) => e.crust_ppm, log: true, digits: 1 },
	ocean_mg_l: { label: 'Abundance in seawater', unit: 'mg/L', get: (e) => e.ocean_mg_l, log: true, digits: 1 },
	solar_ppma: { label: 'Abundance in the Solar System', unit: 'ppm of atoms', get: (e) => e.solar_ppma, log: true, digits: 1 }
};

export const MODES: [ColorMode, string][] = [
	['cpk', 'Element color (CPK)'],
	['category', 'Family'],
	['phase', 'Phase at a temperature'],
	...Object.entries(NUMERIC).map(([k, d]) => [k as ColorMode, d.label] as [ColorMode, string])
];

export const CATEGORY_COLORS: [string, string][] = [
	['Alkali metal', '#ff6b6b'],
	['Alkaline earth metal', '#ffa94d'],
	['Transition metal', '#4dabf7'],
	['Post-transition metal', '#3bc9db'],
	['Metalloid', '#69db7c'],
	['Nonmetal', '#ffd43b'],
	['Halogen', '#da77f2'],
	['Noble gas', '#9775fa'],
	['Lanthanide', '#f783ac'],
	['Actinide', '#a9e34b']
];

export type Phase = 'solid' | 'liquid' | 'gas' | 'unknown';
export const PHASE_COLORS: Record<Phase, string> = { solid: '#8da2c0', liquid: '#2f9bff', gas: '#ff9f43', unknown: NO_DATA };

/** Phase of an element at temperature `t` (kelvin) and standard pressure, from its melting and boiling points. */
export function phaseAt(e: Element, t: number): Phase {
	const mp = e.melting_point, bp = e.boiling_point;
	if (mp != null && t < mp) return 'solid';
	if (bp != null && t >= bp) return 'gas';
	if (mp != null && bp != null) return 'liquid';
	return 'unknown'; // one of the two points is missing, so the range can't be decided
}

// viridis, sampled
const RAMP = ['#440154', '#3b528b', '#21908d', '#5dc863', '#fde725'];
const rgb = (h: string): [number, number, number] => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16)) as [number, number, number];

/** Colour for t in 0..1 along the ramp. */
export function ramp(t: number): string {
	const x = Math.min(1, Math.max(0, t)) * (RAMP.length - 1);
	const i = Math.min(RAMP.length - 2, Math.floor(x));
	const a = rgb(RAMP[i]), b = rgb(RAMP[i + 1]), f = x - i;
	return `rgb(${a.map((v, k) => Math.round(v + (b[k] - v) * f)).join(',')})`;
}
export const RAMP_CSS = `linear-gradient(to right, ${RAMP.join(', ')})`;

export interface Scale {
	min: number;
	max: number;
	t: (v: number) => number;
}

export function scaleFor(elements: Element[], key: string): Scale | null {
	const def = NUMERIC[key];
	if (!def) return null;
	const vals = elements.map(def.get).filter((v): v is number => v != null && (!def.log || v > 0));
	if (!vals.length) return null;
	const min = Math.min(...vals), max = Math.max(...vals);
	const f = def.log ? Math.log10 : (v: number) => v;
	return { min, max, t: (v) => (max === min ? 0.5 : (f(v) - f(min)) / (f(max) - f(min))) };
}

export function formatValue(v: number, digits: number): string {
	// very small values (gas densities) would round to 0, so keep two significant figures instead
	if (v !== 0 && Math.abs(v) < 0.01 || (v !== 0 && Math.abs(v) < 1 && digits < 2)) return String(Number(v.toPrecision(2)));
	return v.toLocaleString(undefined, { maximumFractionDigits: digits, minimumFractionDigits: 0 });
}
