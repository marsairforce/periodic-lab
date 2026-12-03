<script lang="ts">
	import { wavelengthToRgb, brightness } from './spectrum.ts';
	let { lines }: { lines: { wavelength_nm: number; intensity: number }[] } = $props();
	const LO = 380, HI = 780, W = 800, H = 120, PAD = 10;
	const x = (nm: number) => PAD + ((nm - LO) / (HI - LO)) * (W - 2 * PAD);
	const lo = $derived(Math.min(...lines.map((l) => l.intensity)));
	const hi = $derived(Math.max(...lines.map((l) => l.intensity)));
	const ticks = [400, 450, 500, 550, 600, 650, 700, 750];
	let hover = $state<{ wavelength_nm: number; intensity: number } | null>(null);
</script>

<svg viewBox="0 0 {W} {H + 28}" width="100%" role="img" aria-label="Emission spectrum">
	<!-- the black "slit" background stays dark in both themes, like a real spectrograph -->
	<rect x={PAD} y="0" width={W - 2 * PAD} height={H} fill="#000" rx="4" />
	{#each lines as l}
		<line
			x1={x(l.wavelength_nm)} x2={x(l.wavelength_nm)} y1="0" y2={H}
			stroke={wavelengthToRgb(l.wavelength_nm)}
			stroke-opacity={brightness(l.intensity, lo, hi)}
			stroke-width="1.6"
		/>
		<!-- wide invisible hit target for hover -->
		<line
			x1={x(l.wavelength_nm)} x2={x(l.wavelength_nm)} y1="0" y2={H}
			stroke="transparent" stroke-width="7"
			role="presentation"
			onmouseenter={() => (hover = l)} onmouseleave={() => (hover = null)}
		/>
	{/each}
	{#each ticks as t}
		<line x1={x(t)} x2={x(t)} y1={H} y2={H + 5} stroke="var(--muted)" />
		<text x={x(t)} y={H + 18} text-anchor="middle" font-size="11" fill="var(--muted)">{t}</text>
	{/each}
	<text x={W - PAD} y={H + 18} text-anchor="end" font-size="10" fill="var(--muted)">nm</text>
</svg>
<p class="readout">
	{#if hover}{hover.wavelength_nm.toFixed(2)} nm · intensity {hover.intensity}{:else}{lines.length} lines · hover a line{/if}
</p>

<style>
	.readout { color: var(--muted); font-size: 0.85rem; margin: 0.25rem 0 0; min-height: 1.2em; }
</style>
