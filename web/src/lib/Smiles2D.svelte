<script lang="ts">
	import SmilesDrawer from 'smiles-drawer';
	import { theme } from './theme.svelte.ts';
	let {
		smiles,
		width = 400,
		height = 300,
		onerror
	}: { smiles: string; width?: number; height?: number; onerror?: (msg: string | null) => void } = $props();
	let svg: SVGSVGElement;

	$effect(() => {
		const s = smiles.trim();
		const t = theme.value;
		if (!svg) return;
		svg.replaceChildren();
		if (!s) return onerror?.(null);
		const drawer = new SmilesDrawer.SvgDrawer({ width, height, padding: 12, compactDrawing: false });
		SmilesDrawer.parse(
			s,
			(tree) => {
				drawer.draw(tree, svg, t);
				// The drawer sets a tight viewBox around the molecule, which blows up tiny ones (NH3, CO).
				// Enforce a minimum extent (in drawing units) around the same center.
				const vb = svg.getAttribute('viewBox')?.split(/\s+/).map(Number);
				if (vb?.length === 4 && vb.every(Number.isFinite)) {
					const MIN = 110;
					const [x, y, w, h] = vb;
					const f = Math.max(1, MIN / Math.max(w, h));
					if (f > 1) svg.setAttribute('viewBox', `${x + w / 2 - (w * f) / 2} ${y + h / 2 - (h * f) / 2} ${w * f} ${h * f}`);
				}
				onerror?.(null);
			},
			(e) => onerror?.(e?.message ?? 'Invalid SMILES')
		);
	});
</script>

<svg bind:this={svg} viewBox="0 0 {width} {height}" width="100%" role="img" aria-label="2D structure of {smiles}"></svg>
