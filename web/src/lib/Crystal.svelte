<script lang="ts">
	import { onMount } from 'svelte';
	import { theme } from './theme.svelte.ts';
	let {
		cif,
		spacefill = true,
		supercell = 1,
		colors
	}: { cif: string; spacefill?: boolean; supercell?: 1 | 2; colors?: Record<string, string> } = $props();
	let el: HTMLDivElement;
	let viewer: any;

	const css = (name: string, fallback: string) => getComputedStyle(el).getPropertyValue(name).trim() || fallback;

	function render() {
		if (!viewer) return;
		viewer.clear();
		viewer.setBackgroundColor(css('--surface', '#151b23'));
		const model = viewer.addModel(cif, 'cif');
		const style = (color?: string) => {
			const c = color ? { color } : {};
			return spacefill ? { sphere: { scale: 0.3, ...c } } : { stick: { radius: 0.12, ...c }, sphere: { scale: 0.22, ...c } };
		};
		viewer.setStyle({}, style());
		// optional per-element colors (a legend elsewhere on the page uses the same map)
		for (const [elem, color] of Object.entries(colors ?? {})) viewer.setStyle({ elem }, style(color));
		viewer.addUnitCell?.(model, {
			box: { color: css('--muted', '#8b98a9') },
			astyle: { hidden: true },
			bstyle: { hidden: true },
			cstyle: { hidden: true }
		});
		// 1x1x1: also draw the periodic images that sit on the cell's faces/edges/corners (prune keeps only those
		// inside the closed cell), so a cube looks like a cube. Larger: a plain supercell.
		if (supercell > 1) viewer.replicateUnitCell(supercell, supercell, supercell, model);
		else viewer.replicateUnitCell(3, 3, 3, model, false, true);
		viewer.zoomTo();
		// oblique camera: straight-on views stack atoms along the viewing axis and hide the 3D structure
		viewer.rotate(-28, 'x');
		viewer.rotate(35, 'y');
		viewer.zoom(0.9);
		viewer.render();
	}

	onMount(() => {
		import('3dmol').then((mol) => {
			// browser-only import; guards against unmount before load
			if (!el) return;
			viewer = mol.createViewer(el, { backgroundColor: css('--surface', '#151b23') });
			render();
		});
		return () => viewer?.clear();
	});

	$effect(() => {
		cif; spacefill; supercell; colors;
		render();
	});
	// redraw (background + cell outline colors) when the theme changes
	$effect(() => {
		theme.value;
		queueMicrotask(render);
	});
</script>

<div class="frame"><div bind:this={el} class="viewer"></div></div>

<style>
	.frame { border: 1px solid var(--border); border-radius: 6px; overflow: hidden; }
	.viewer { position: relative; width: 100%; height: 420px; }
</style>
