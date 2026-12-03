<script lang="ts">
	import { parseConfig, fillOrbitals } from './bohr.ts';
	let { config }: { config: string | null } = $props();
	const subshells = $derived(parseConfig(config));
	const names = 'spdf';
	const box = 26, gap = 2, rowH = 34, labelW = 34;
	// Energy-ish ordering: show highest-energy subshells at the top (reverse Aufbau-order by n+l, then n).
	const rows = $derived(
		[...subshells].sort((a, b) => b.n + b.l - (a.n + a.l) || b.n - a.n)
	);
	const width = $derived(labelW + (2 * 3 + 1) * (box + gap) + 8);
	const height = $derived(rows.length * rowH + 8);
</script>

<svg viewBox="0 0 {width} {height}" width="100%" role="img" aria-label="Orbital diagram">
	{#each rows as s, r}
		{@const y = 4 + r * rowH}
		<text x="2" y={y + box * 0.7} font-size="13" font-family="monospace" fill="var(--text)">{s.n}{names[s.l]}<tspan font-size="9" dy="-5">{s.e}</tspan></text>
		{#each fillOrbitals(s.l, s.e) as occ, i}
			{@const x = labelW + i * (box + gap)}
			<rect {x} {y} width={box} height={box} fill="var(--surface-2)" stroke="var(--muted)" />
			{#if occ >= 1}
				<text x={x + box * (occ === 2 ? 0.32 : 0.5)} y={y + box * 0.78} text-anchor="middle" font-size="17" fill="var(--electron)">↑</text>
			{/if}
			{#if occ === 2}
				<text x={x + box * 0.68} y={y + box * 0.78} text-anchor="middle" font-size="17" fill="var(--accent)">↓</text>
			{/if}
		{/each}
	{/each}
</svg>
