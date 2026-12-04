<script lang="ts">
	import { AVOGADRO } from './molarMass.ts';
	let {
		molarMass,
		particle = 'atoms',
		density = null
	}: { molarMass: number; particle?: string; density?: number | null } = $props();

	// whichever field was edited last is the source of truth; the others are derived from it
	let source = $state<'g' | 'mol' | 'n'>('mol');
	let text = $state('1');
	const val = $derived(parseFloat(text.replace(/\s*×\s*10\^?/i, 'e').replace(/,/g, '')));
	const moles = $derived(!isFinite(val) ? NaN : source === 'mol' ? val : source === 'g' ? val / molarMass : val / AVOGADRO);
	const grams = $derived(moles * molarMass);
	const count = $derived(moles * AVOGADRO);
	const volume = $derived(density && density > 0 ? grams / density : null); // cm³

	const sci = (v: number) => {
		if (!isFinite(v)) return '';
		const [m, e] = v.toExponential(4).split('e');
		return `${Number(m)}e${parseInt(e)}`;
	};
	const plain = (v: number) => (!isFinite(v) ? '' : Number(v.toPrecision(5)).toString());
	const shown = (which: 'g' | 'mol' | 'n') => {
		if (source === which) return text;
		const v = which === 'g' ? grams : which === 'mol' ? moles : count;
		return which === 'n' ? sci(v) : Math.abs(v) >= 1e7 || (v !== 0 && Math.abs(v) < 1e-4) ? sci(v) : plain(v);
	};
	function input(which: 'g' | 'mol' | 'n', v: string) {
		source = which;
		text = v;
	}
	const vol = (cm3: number) => (cm3 >= 1000 ? `${Number((cm3 / 1000).toPrecision(3))} L` : `${Number(cm3.toPrecision(3))} cm³`);
</script>

<div class="conv">
	<label>Grams <input inputmode="decimal" value={shown('g')} oninput={(e) => input('g', e.currentTarget.value)} /></label>
	<span class="eq">=</span>
	<label>Moles <input inputmode="decimal" value={shown('mol')} oninput={(e) => input('mol', e.currentTarget.value)} /></label>
	<span class="eq">=</span>
	<label>{particle[0].toUpperCase() + particle.slice(1)} <input inputmode="decimal" value={shown('n')} oninput={(e) => input('n', e.currentTarget.value)} /></label>
</div>
<p class="hint">
	One mole is 6.022 × 10²³ {particle}, and weighs {Number(molarMass.toPrecision(5))} g here.
	{#if volume != null && isFinite(volume) && volume > 0}This amount takes up about {vol(volume)} at the density on file.{/if}
</p>

<style>
	.conv { display: flex; flex-wrap: wrap; align-items: flex-end; gap: 0.6rem; margin: 0.4rem 0; }
	label { display: flex; flex-direction: column; gap: 0.25rem; color: var(--muted); font-size: 0.78rem; text-transform: uppercase; letter-spacing: 0.05em; }
	input { width: 11rem; padding: 0.45rem 0.6rem; font: inherit; font-size: 1rem; background: var(--surface); color: var(--text);
		border: 1px solid var(--border); border-radius: 6px; font-variant-numeric: tabular-nums; text-transform: none; letter-spacing: 0; }
	input:focus { outline: none; border-color: var(--accent); }
	.eq { color: var(--muted); padding-bottom: 0.5rem; }
	.hint { color: var(--muted); font-size: 0.85rem; margin: 0.3rem 0 0; }
</style>
