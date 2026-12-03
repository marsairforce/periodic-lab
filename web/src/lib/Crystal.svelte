<script lang="ts">
	import { onMount } from 'svelte';
	let { cif, spacefill = true }: { cif: string; spacefill?: boolean } = $props();
	let el: HTMLDivElement;
	let viewer: any;

	function render() {
		if (!viewer) return;
		viewer.clear();
		viewer.addModel(cif, 'cif');
		viewer.setStyle({}, spacefill ? { sphere: { scale: 0.3 } } : { stick: {}, sphere: { scale: 0.2 } });
		viewer.addUnitCell?.();
		viewer.zoomTo();
		viewer.render();
	}

	onMount(() => {
		import('3dmol').then((mol) => {
			// browser-only import; guards against unmount before load
			if (!el) return;
			viewer = mol.createViewer(el, {
				backgroundColor: getComputedStyle(el).getPropertyValue('--surface').trim() || '#151b23'
			});
			render();
		});
		return () => viewer?.clear();
	});

	$effect(() => {
		cif; spacefill;
		render();
	});
</script>

<div class="frame"><div bind:this={el} class="viewer"></div></div>

<style>
	.frame { border: 1px solid var(--border); border-radius: 6px; overflow: hidden; }
	.viewer { position: relative; width: 100%; height: 360px; }
</style>
