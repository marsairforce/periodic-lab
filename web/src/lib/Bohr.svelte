<script lang="ts">
	import { shellsFromConfig } from './bohr.ts';
	let { config, z, color = '#4a90d9' }: { config: string | null; z: number; color?: string } = $props();
	const shells = $derived(shellsFromConfig(config, z));
	const size = 320, c = size / 2;
	const r = (i: number) => 30 + i * ((c - 40) / Math.max(shells.length, 1));
</script>

<svg viewBox="0 0 {size} {size}" width="100%" role="img" aria-label="Bohr model">
	<circle cx={c} cy={c} r="16" fill={color} />
	<text x={c} y={c + 4} text-anchor="middle" font-size="11" fill="#000">{z}+</text>
	{#each shells as n, i}
		<circle cx={c} cy={c} r={r(i)} fill="none" stroke="var(--muted)" stroke-width="1" />
		{#each Array(n) as _, k}
			{@const a = (2 * Math.PI * k) / n - Math.PI / 2}
			<circle cx={c + r(i) * Math.cos(a)} cy={c + r(i) * Math.sin(a)} r="4" fill="var(--electron)" />
		{/each}
	{/each}
</svg>
