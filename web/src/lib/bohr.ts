export interface Subshell {
	n: number;
	l: number; // 0=s 1=p 2=d 3=f
	e: number; // electrons
}

const L = 'spdf';
const CORES: Record<string, string> = {
	He: '1s2',
	Ne: '1s2 2s2 2p6',
	Ar: '1s2 2s2 2p6 3s2 3p6',
	Kr: '1s2 2s2 2p6 3s2 3p6 4s2 3d10 4p6',
	Xe: '',
	Rn: '1s2 2s2 2p6 3s2 3p6 4s2 3d10 4p6 5s2 4d10 5p6 6s2 4f14 5d10 6p6'
};
CORES.Xe = '1s2 2s2 2p6 3s2 3p6 4s2 3d10 4p6 5s2 4d10 5p6';

/** Parse a PubChem config such as "[Ar]4s2 3d6" into subshells, expanding noble-gas cores. Sorted by n then l. */
export function parseConfig(config: string | null): Subshell[] {
	if (!config) return [];
	const core = config.match(/^\[(\w+)\]/);
	const text = (core ? (CORES[core[1]] ?? '') + ' ' + config.slice(core[0].length) : config);
	const out = new Map<string, Subshell>();
	for (const m of text.matchAll(/(\d)([spdf])(\d+)/g)) {
		const key = m[1] + m[2];
		const prev = out.get(key);
		out.set(key, { n: +m[1], l: L.indexOf(m[2]), e: (prev?.e ?? 0) + +m[3] });
	}
	return [...out.values()].sort((a, b) => a.n - b.n || a.l - b.l);
}

/** Electrons per principal shell (n=1..). */
export function shellsFromConfig(config: string | null, _z?: number): number[] {
	const shells: number[] = [];
	for (const s of parseConfig(config)) {
		while (shells.length < s.n) shells.push(0);
		shells[s.n - 1] += s.e;
	}
	return shells;
}

/** Hund's rule: occupancy (0,1,2) of each of the 2l+1 orbitals in a subshell. */
export function fillOrbitals(l: number, e: number): number[] {
	const k = 2 * l + 1;
	const boxes = Array(k).fill(0);
	for (let i = 0; i < Math.min(e, k); i++) boxes[i] = 1;
	for (let i = 0; i < e - k; i++) boxes[i] = 2;
	return boxes;
}
