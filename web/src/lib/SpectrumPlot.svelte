<script lang="ts">
	import { wavelengthToRgb } from './spectrum.ts';
	let { lines, axis = $bindable('wavelength') }: { lines: { wavelength_nm: number; intensity: number }[]; axis?: 'wavelength' | 'frequency' } = $props();

	const C = 299792.458; // nm * THz
	const LO = 380, HI = 780;
	const W = 800, H = 260, L = 48, R = 14, T = 22, B = 40;
	let scale = $state<'linear' | 'log'>('linear');
	let hover = $state<{ wavelength_nm: number; intensity: number } | null>(null);

	const max = $derived(Math.max(...lines.map((l) => l.intensity)));
	const min = $derived(Math.min(...lines.map((l) => l.intensity)));
	const freq = (nm: number) => C / nm;
	// x position: wavelength grows to the right; frequency grows to the right too (violet on the right)
	const x = (nm: number) => {
		const t = axis === 'wavelength' ? (nm - LO) / (HI - LO) : (freq(nm) - freq(HI)) / (freq(LO) - freq(HI));
		return L + t * (W - L - R);
	};
	const floor = $derived(Math.log10(min) - 0.3);
	// y position for a relative intensity (fraction of the strongest line)
	const y = (i: number) => {
		const t = scale === 'linear' ? i / max : (Math.log10(i) - floor) / (Math.log10(max) - floor);
		return T + (1 - Math.min(1, Math.max(0, t))) * (H - T - B);
	};

	// smooth envelope: each line broadened by a Gaussian, like a spectrometer with finite resolution
	const curve = $derived.by(() => {
		const sigma = 1.6; // nm
		const pts: string[] = [];
		for (let nm = LO; nm <= HI; nm += 0.5) {
			let s = 0;
			for (const l of lines) {
				const d = (nm - l.wavelength_nm) / sigma;
				if (Math.abs(d) < 6) s += l.intensity * Math.exp(-0.5 * d * d);
			}
			// the broadened sum is only used for its shape; scale against the strongest line
			const t = scale === 'linear' ? s / max : s > 0 ? (Math.log10(s) - floor) / (Math.log10(max) - floor) : 0;
			const yy = T + (1 - Math.min(1, Math.max(0, t))) * (H - T - B);
			pts.push(`${x(nm).toFixed(1)},${yy.toFixed(1)}`);
		}
		const sorted = axis === 'frequency' ? pts : pts;
		return `M${L},${H - B} L${sorted.join(' L')} L${W - R},${H - B} Z`;
	});

	const xTicks = $derived(
		axis === 'wavelength'
			? [400, 450, 500, 550, 600, 650, 700, 750].map((v) => ({ nm: v, label: String(v) }))
			: [400, 450, 500, 550, 600, 650, 700, 750].map((f) => ({ nm: C / f, label: String(f) }))
	);
	const yTicks = $derived(
		scale === 'linear'
			? [0, 0.25, 0.5, 0.75, 1].map((f) => ({ v: f * max, label: `${f * 100}%` }))
			: [1, 0.1, 0.01, 0.001].filter((f) => f * max >= Math.pow(10, floor)).map((f) => ({ v: f * max, label: `${f * 100}%` }))
	);

	// label the few strongest lines, skipping any that would collide with one already labelled
	const labelled = $derived.by(() => {
		const out: typeof lines = [];
		for (const l of [...lines].sort((a, b) => b.intensity - a.intensity)) {
			if (out.length >= 4) break;
			if (out.every((o) => Math.abs(x(o.wavelength_nm) - x(l.wavelength_nm)) > 46)) out.push(l);
		}
		return out;
	});

	function move(ev: MouseEvent) {
		const svg = ev.currentTarget as SVGElement;
		const r = svg.getBoundingClientRect();
		const px = ((ev.clientX - r.left) / r.width) * W;
		let best: (typeof lines)[number] | null = null;
		let bd = 10;
		for (const l of lines) {
			const d = Math.abs(x(l.wavelength_nm) - px);
			if (d < bd) (best = l), (bd = d);
		}
		hover = best;
	}
</script>

<div class="bar" role="group" aria-label="Plot options">
	<span class="grp" role="group" aria-label="X axis">
		<button class:on={axis === 'wavelength'} onclick={() => (axis = 'wavelength')}>Wavelength</button>
		<button class:on={axis === 'frequency'} onclick={() => (axis = 'frequency')}>Frequency</button>
	</span>
	<span class="grp" role="group" aria-label="Intensity scale">
		<button class:on={scale === 'linear'} onclick={() => (scale = 'linear')}>Linear</button>
		<button class:on={scale === 'log'} onclick={() => (scale = 'log')}>Log</button>
	</span>
</div>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<svg viewBox="0 0 {W} {H}" width="100%" role="img" aria-label="Emission intensity against {axis}" onmousemove={move} onmouseleave={() => (hover = null)}>
	{#each yTicks as t}
		<line x1={L} x2={W - R} y1={y(t.v)} y2={y(t.v)} stroke="var(--border)" />
		<text x={L - 6} y={y(t.v) + 4} text-anchor="end" font-size="11" fill="var(--muted)">{t.label}</text>
	{/each}
	<line x1={L} x2={W - R} y1={H - B} y2={H - B} stroke="var(--muted)" />
	<line x1={L} x2={L} y1={T} y2={H - B} stroke="var(--muted)" />

	<path d={curve} fill="var(--accent)" fill-opacity="0.12" stroke="var(--accent)" stroke-opacity="0.5" />
	{#each lines as l}
		<line x1={x(l.wavelength_nm)} x2={x(l.wavelength_nm)} y1={H - B} y2={y(l.intensity)}
			stroke={wavelengthToRgb(l.wavelength_nm)} stroke-width={hover === l ? 3 : 1.6} />
		<circle cx={x(l.wavelength_nm)} cy={y(l.intensity)} r={hover === l ? 4 : 2.2} fill={wavelengthToRgb(l.wavelength_nm)} />
	{/each}
	{#each labelled as l}
		<text x={x(l.wavelength_nm)} y={y(l.intensity) - 8} text-anchor="middle" font-size="11" fill="var(--text)">
			{axis === 'wavelength' ? `${l.wavelength_nm.toFixed(1)} nm` : `${freq(l.wavelength_nm).toFixed(0)} THz`}
		</text>
	{/each}

	{#each xTicks as t}
		<line x1={x(t.nm)} x2={x(t.nm)} y1={H - B} y2={H - B + 5} stroke="var(--muted)" />
		<text x={x(t.nm)} y={H - B + 18} text-anchor="middle" font-size="11" fill="var(--muted)">{t.label}</text>
	{/each}
	<text x={(L + W - R) / 2} y={H - 6} text-anchor="middle" font-size="12" fill="var(--muted)">
		{axis === 'wavelength' ? 'Wavelength (nm)' : 'Frequency (THz)'}
	</text>
	<text transform="translate(12 {(T + H - B) / 2}) rotate(-90)" text-anchor="middle" font-size="12" fill="var(--muted)">
		Relative intensity{scale === 'log' ? ' (log)' : ''}
	</text>
</svg>
<p class="readout">
	{#if hover}
		{hover.wavelength_nm.toFixed(2)} nm · {freq(hover.wavelength_nm).toFixed(1)} THz · {((hover.intensity / max) * 100).toFixed(hover.intensity / max < 0.1 ? 2 : 0)}% of the strongest line
	{:else}
		Hover a line. Linear scale shows how dominant the brightest lines are; log reveals the weak ones.
	{/if}
</p>

<style>
	.bar { display: flex; gap: 0.75rem; margin: 0.9rem 0 0.4rem; flex-wrap: wrap; }
	.grp { display: inline-flex; border: 1px solid var(--border); border-radius: 6px; overflow: hidden; }
	.grp button { background: var(--surface); color: var(--muted); border: 0; padding: 0.3rem 0.8rem; font: inherit; font-size: 0.85rem; cursor: pointer; }
	.grp button.on { background: var(--surface-2); color: var(--text); font-weight: 600; }
	.readout { color: var(--muted); font-size: 0.85rem; margin: 0.25rem 0 0; min-height: 1.2em; }
</style>
