/** Hydrogen-like atomic orbitals sampled on a grid, for isosurface rendering. Lengths are in Bohr radii (Z = 1). */

export interface OrbitalDef {
	name: string; // e.g. "dz²"
	hint: string; // what the shape looks like
	angular: (x: number, y: number, z: number) => number; // evaluated on the unit vector
}

const s2 = (x: number) => x * x;

/** Real orbitals of each subshell, in the order textbooks list them. */
export const ORBITALS: OrbitalDef[][] = [
	[{ name: 's', hint: 'a sphere', angular: () => 1 }],
	[
		{ name: 'px', hint: 'a dumbbell along x', angular: (x) => x },
		{ name: 'py', hint: 'a dumbbell along y', angular: (_x, y) => y },
		{ name: 'pz', hint: 'a dumbbell along z', angular: (_x, _y, z) => z }
	],
	[
		{ name: 'dz²', hint: 'a dumbbell along z with a ring (the "donut") around its middle', angular: (x, y, z) => 3 * s2(z) - (s2(x) + s2(y) + s2(z)) },
		{ name: 'dxz', hint: 'four lobes in the xz plane', angular: (x, _y, z) => x * z },
		{ name: 'dyz', hint: 'four lobes in the yz plane', angular: (_x, y, z) => y * z },
		{ name: 'dxy', hint: 'four lobes in the xy plane, between the axes', angular: (x, y) => x * y },
		{ name: 'dx²−y²', hint: 'four lobes in the xy plane, along the axes', angular: (x, y) => s2(x) - s2(y) }
	],
	[
		{ name: 'fz³', hint: 'a dumbbell along z with two rings', angular: (x, y, z) => z * (5 * s2(z) - 3 * (s2(x) + s2(y) + s2(z))) },
		{ name: 'fxz²', hint: 'lobes around the x axis', angular: (x, y, z) => x * (5 * s2(z) - (s2(x) + s2(y) + s2(z))) },
		{ name: 'fyz²', hint: 'lobes around the y axis', angular: (x, y, z) => y * (5 * s2(z) - (s2(x) + s2(y) + s2(z))) },
		{ name: 'fxyz', hint: 'eight lobes pointing into the cube corners', angular: (x, y, z) => x * y * z },
		{ name: 'fz(x²−y²)', hint: 'eight lobes, alternating above and below the xy plane', angular: (x, y, z) => z * (s2(x) - s2(y)) },
		{ name: 'fx(x²−3y²)', hint: 'six lobes in a ring', angular: (x, y) => x * (s2(x) - 3 * s2(y)) },
		{ name: 'fy(3x²−y²)', hint: 'six lobes in a ring, rotated', angular: (x, y) => y * (3 * s2(x) - s2(y)) }
	]
];

/** Generalised Laguerre polynomial L_k^alpha(x) by recurrence. */
export function laguerre(k: number, alpha: number, x: number): number {
	let a = 1;
	if (k === 0) return a;
	let b = 1 + alpha - x;
	for (let j = 1; j < k; j++) [a, b] = [b, ((2 * j + 1 + alpha - x) * b - (j + alpha) * a) / (j + 1)];
	return b;
}

/** Radial part (unnormalised) of the hydrogen-like orbital n, l at radius r. Has n - l - 1 radial nodes. */
export function radial(n: number, l: number, r: number): number {
	const rho = (2 * r) / n;
	// the overall sign is arbitrary; flip it so the outermost lobe is positive (drawn blue)
	const flip = (n - l - 1) % 2 === 1 ? -1 : 1;
	return flip * Math.exp(-rho / 2) * Math.pow(rho, l) * laguerre(n - l - 1, 2 * l + 1, rho);
}

export interface Sampled {
	cube: string; // Gaussian cube text, ready for 3Dmol
	iso: number; // isovalue enclosing ~90% of the electron probability
	extent: number; // half-width of the grid, Bohr
}

const BOHR_TO_ANGSTROM = 0.529177;

/** Sample psi on an N^3 grid and find the isovalue whose surface encloses `mass` of the probability. */
export function sampleOrbital(n: number, l: number, which: number, N = 56, mass = 0.9): Sampled {
	const def = ORBITALS[l][which];
	const meanR = (3 * n * n - l * (l + 1)) / 2;
	const extent = 2.6 * meanR + 3;
	const step = (2 * extent) / (N - 1);
	const psi = new Float32Array(N * N * N);
	let k = 0;
	for (let i = 0; i < N; i++) {
		const x = -extent + i * step;
		for (let j = 0; j < N; j++) {
			const y = -extent + j * step;
			for (let m = 0; m < N; m++) {
				const z = -extent + m * step;
				const r = Math.hypot(x, y, z);
				psi[k++] = r === 0 ? (l === 0 ? radial(n, 0, 0) : 0) : radial(n, l, r) * def.angular(x / r, y / r, z / r);
			}
		}
	}
	const p = Float64Array.from(psi, (v) => v * v).sort();
	const total = p.reduce((a, b) => a + b, 0);
	let acc = 0, thr = p[p.length - 1];
	for (let i = p.length - 1; i >= 0; i--) {
		acc += p[i];
		thr = p[i];
		if (acc >= mass * total) break;
	}
	const iso = Math.sqrt(thr);

	const lines = [
		`${n}${'spdf'[l]} ${def.name}`,
		'hydrogen-like orbital',
		`1 ${(-extent).toFixed(4)} ${(-extent).toFixed(4)} ${(-extent).toFixed(4)}`,
		`${N} ${step.toFixed(5)} 0 0`,
		`${N} 0 ${step.toFixed(5)} 0`,
		`${N} 0 0 ${step.toFixed(5)}`,
		'1 0 0 0 0' // one dummy atom: the cube format needs at least one
	];
	const rows: string[] = [];
	for (let a = 0; a < psi.length; a += 6) rows.push(Array.from(psi.subarray(a, a + 6), (v) => v.toExponential(4)).join(' '));
	return { cube: lines.join('\n') + '\n' + rows.join('\n') + '\n', iso, extent: extent * BOHR_TO_ANGSTROM };
}
