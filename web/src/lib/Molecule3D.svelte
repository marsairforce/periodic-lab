<script lang="ts">
	import { onMount } from 'svelte';
	import { theme } from './theme.svelte.ts';
	let { sdf }: { sdf: string } = $props();
	let el: HTMLDivElement;
	let viewer: any;

	function render() {
		if (!viewer) return;
		viewer.clear();
		viewer.addModel(sdf, 'sdf');
		viewer.setStyle({}, { stick: { radius: 0.14 }, sphere: { scale: 0.28 } });
		viewer.zoomTo();
		viewer.render();
	}

	onMount(() => {
		import('3dmol').then((mol) => {
			if (!el) return;
			viewer = mol.createViewer(el, { backgroundColor: getComputedStyle(el).getPropertyValue('--surface').trim() || '#111826' });
			render();
		});
		return () => viewer?.clear();
	});

	$effect(() => {
		sdf;
		render();
	});
	// the viewer background follows the theme
	$effect(() => {
		theme.value;
		queueMicrotask(() => {
			if (!viewer || !el) return;
			viewer.setBackgroundColor(getComputedStyle(el).getPropertyValue('--surface').trim());
			viewer.render();
		});
	});
</script>

<div class="frame"><div bind:this={el} class="viewer"></div></div>

<style>
	.frame { border: 1px solid var(--border); border-radius: 6px; overflow: hidden; }
	.viewer { position: relative; width: 100%; height: 420px; }
</style>
