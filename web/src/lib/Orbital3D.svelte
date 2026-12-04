<script lang="ts">
	import { onMount } from 'svelte';
	import { theme } from './theme.svelte.ts';
	import { parseConfig } from './bohr.ts';
	import { ORBITALS, sampleOrbital } from './orbitals.ts';

	let { config, symbol }: { config: string | null; symbol: string } = $props();

	const L = 'spdf';
	const subshells = $derived(parseConfig(config));
	// default to the outermost subshell that gives an interesting shape: the highest-energy occupied one
	const outer = $derived(
		subshells.length ? subshells.reduce((a, b) => (b.n + b.l > a.n + a.l || (b.n + b.l === a.n + a.l && b.n > a.n) ? b : a)) : null
	);
	let pick = $state<{ n: number; l: number } | null>(null);
	const cur = $derived(pick && subshells.some((s) => s.n === pick!.n && s.l === pick!.l) ? pick : outer ? { n: outer.n, l: outer.l } : null);
	let which = $state<number | 'all'>('all');
	let axes = $state(true);
	let busy = $state(false);

	// a new element (or subshell) starts with the whole subshell shown
	$effect(() => { symbol; pick = null; which = 'all'; });
	$effect(() => { cur?.n; cur?.l; which = 'all'; });

	const PHASE_POS = '#4dabf7', PHASE_NEG = '#ff6b6b';
	const PALETTE = ['#ff6b6b', '#4dabf7', '#69db7c', '#ffd43b', '#da77f2', '#38d9a9', '#ffa94d'];

	let el = $state<HTMLDivElement>();
	let viewer: any;
	let mol = $state<any>(null);
	let ready = $state(false);

	const css = (name: string, fallback: string) => (el ? getComputedStyle(el).getPropertyValue(name).trim() : '') || fallback;

	function render() {
		if (!viewer || !cur) return;
		busy = true;
		// let the "Drawing…" state paint before the (synchronous) grid sampling
		setTimeout(() => {
			if (!viewer) return;
			viewer.clear();
			viewer.setBackgroundColor(css('--surface', '#151b23'));
			const { n, l } = cur!;
			const idx = which === 'all' ? ORBITALS[l].map((_, i) => i) : [which];
			let extent = 0;
			for (const i of idx) {
				// several orbitals together get a tighter surface so their lobes stay apart; a lone orbital gets the full 90%
				const together = which === 'all' && ORBITALS[l].length > 1;
				const s = together ? sampleOrbital(n, l, i, 44, 0.45) : sampleOrbital(n, l, i, 56, 0.9);
				extent = Math.max(extent, s.extent);
				const vol = new mol.VolumeData(s.cube, 'cube');
				if (together) {
					const c = PALETTE[i % PALETTE.length];
					viewer.addIsosurface(vol, { isoval: s.iso, color: c, opacity: 0.8, smoothness: 3 });
					viewer.addIsosurface(vol, { isoval: -s.iso, color: c, opacity: 0.8, smoothness: 3 });
				} else {
					viewer.addIsosurface(vol, { isoval: s.iso, color: PHASE_POS, opacity: 0.85, smoothness: 3 });
					viewer.addIsosurface(vol, { isoval: -s.iso, color: PHASE_NEG, opacity: 0.85, smoothness: 3 });
				}
			}
			viewer.addSphere({ center: { x: 0, y: 0, z: 0 }, radius: Math.max(0.08, extent * 0.02), color: '#ffffff' }); // nucleus
			if (axes) {
				const len = extent * 0.7, muted = css('--muted', '#8b98a9');
				for (const [a, end] of [['x', { x: len, y: 0, z: 0 }], ['y', { x: 0, y: len, z: 0 }], ['z', { x: 0, y: 0, z: len }]] as const) {
					viewer.addArrow({ start: { x: 0, y: 0, z: 0 }, end, radius: extent * 0.008, radiusRatio: 3, color: muted });
					viewer.addLabel(a, { position: { x: end.x * 1.08, y: end.y * 1.08, z: end.z * 1.08 }, fontColor: muted, backgroundOpacity: 0, fontSize: 14 });
				}
			}
			viewer.zoomTo();
			viewer.rotate(-25, 'x');
			viewer.rotate(30, 'y');
			viewer.zoom(0.85);
			viewer.render();
			busy = false;
		}, 20);
	}

	onMount(() => {
		import('3dmol').then((m) => (mol = m));
		return () => viewer?.clear();
	});
	// (re)create the viewer whenever its container appears
	$effect(() => {
		if (!mol || !el) return;
		viewer = mol.createViewer(el, { backgroundColor: css('--surface', '#151b23') });
		ready = true;
		return () => {
			viewer?.clear();
			viewer = null;
			ready = false;
		};
	});
	$effect(() => { ready; cur?.n; cur?.l; which; axes; render(); });
	$effect(() => {
		theme.value;
		queueMicrotask(render);
	});

	const SUB_HINT = ['one orbital: a sphere', 'three orbitals: dumbbells along x, y and z', 'five orbitals: clovers, plus one dumbbell with a ring', 'seven orbitals: complex multi-lobed shapes'];
	const curDef = $derived(cur && which !== 'all' ? ORBITALS[cur.l][which] : null);
	const curElectrons = $derived(subshells.find((s) => s.n === cur?.n && s.l === cur?.l)?.e ?? 0);
</script>

{#if cur}
	<div class="picker" role="group" aria-label="Subshell">
		<span class="lbl">Subshell</span>
		{#each subshells as s}
			<button class:on={cur.n === s.n && cur.l === s.l} onclick={() => (pick = { n: s.n, l: s.l })}>{s.n}{L[s.l]}<sup>{s.e}</sup></button>
		{/each}
	</div>
	<div class="picker" role="group" aria-label="Orbital">
		<span class="lbl">Orbital</span>
		<button class:on={which === 'all'} onclick={() => (which = 'all')}>{ORBITALS[cur.l].length > 1 ? `All ${ORBITALS[cur.l].length}` : ORBITALS[cur.l][0].name}</button>
		{#each ORBITALS[cur.l] as o, i}
			{#if ORBITALS[cur.l].length > 1}<button class:on={which === i} onclick={() => (which = i)}>{o.name}</button>{/if}
		{/each}
		<label class="ax"><input type="checkbox" bind:checked={axes} /> axes</label>
	</div>

	<div class="frame"><div bind:this={el} class="viewer"></div>{#if busy}<span class="busy">Drawing…</span>{/if}</div>

	<p class="meta">
		<b>{cur.n}{L[cur.l]}</b>: {SUB_HINT[cur.l]}. {symbol} has {curElectrons} electron{curElectrons === 1 ? '' : 's'} here, out of {2 * (2 * cur.l + 1)} possible.
		{#if curDef}This one is {curDef.hint}.{/if}
		{#if which !== 'all'}<span class="phase"><i style="background:{PHASE_POS}"></i>+ lobe <i style="background:{PHASE_NEG}"></i>− lobe</span> (the sign of the wave, not charge).{/if}
		Drag to rotate, scroll to zoom.
	</p>
	<p class="meta small">Shapes are hydrogen-like orbitals: exact for hydrogen and a good picture for other atoms. A single orbital's surface encloses about 90% of the electron probability; the combined view uses a tighter surface so the lobes stay apart. Sizes are relative to each orbital, not to one another.</p>
{:else}
	<p class="meta">No electron configuration on file for {symbol}.</p>
{/if}

<style>
	.picker { display: flex; flex-wrap: wrap; align-items: center; gap: 0.35rem; margin: 0 0 0.5rem; }
	.lbl { color: var(--muted); font-size: 0.78rem; text-transform: uppercase; letter-spacing: 0.06em; width: 5.2rem; }
	.picker button { background: var(--surface); color: var(--muted); border: 1px solid var(--border); border-radius: 6px; padding: 0.25rem 0.65rem; font: inherit; font-size: 0.88rem; cursor: pointer; }
	.picker button:hover { color: var(--text); border-color: var(--accent); }
	.picker button.on { color: var(--text); border-color: var(--accent); background: var(--surface-2); font-weight: 600; }
	.ax { margin-left: auto; color: var(--muted); font-size: 0.85rem; display: inline-flex; gap: 0.3rem; align-items: center; }
	.frame { position: relative; border: 1px solid var(--border); border-radius: 6px; overflow: hidden; }
	.viewer { position: relative; width: 100%; height: 460px; }
	.busy { position: absolute; top: 0.6rem; left: 0.8rem; color: var(--muted); font-size: 0.85rem; pointer-events: none; }
	.meta { color: var(--muted); font-size: 0.9rem; margin: 0.6rem 0 0; line-height: 1.5; }
	.meta b { color: var(--text); }
	.meta.small { font-size: 0.8rem; }
	.phase { display: inline-flex; gap: 0.4rem; align-items: center; margin: 0 0.2rem; }
	.phase i { width: 0.8rem; height: 0.8rem; border-radius: 3px; display: inline-block; }
</style>
