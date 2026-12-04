<script lang="ts">
	import Composition from '#lib/Composition.svelte';
	let { data } = $props();
	let text = $state('H2SO4');
	const formula = $derived(text.trim());
	const examples = ['H2O', 'NaCl', 'CO2', 'C6H12O6', 'H2SO4', 'Ca(OH)2', 'Al2(SO4)3', 'CuSO4·5H2O'];
</script>

<svelte:head><title>Molar Mass Calculator · Periodic Lab</title></svelte:head>

<h1>Molar mass calculator</h1>
<p class="lede">
	Type a chemical formula to find how much one mole of it weighs, which elements make it up, and how to convert between grams, moles and number of particles.
	Capital letters start each element (<code>Co</code> is cobalt, <code>CO</code> is carbon plus oxygen). Use brackets for groups, and <code>·</code> or <code>.</code> for water of hydration.
</p>

<input class="f" bind:value={text} placeholder="e.g. H2SO4" aria-label="Chemical formula" spellcheck="false" autocomplete="off" />
<div class="ex">
	Try:
	{#each examples as x}<button onclick={() => (text = x)}>{x}</button>{/each}
</div>

{#if formula}
	<Composition {formula} elements={data.elements} particle="molecules" />
{/if}

<style>
	.lede { color: var(--muted); max-width: 70ch; line-height: 1.5; }
	code { background: var(--surface-2); padding: 0.05rem 0.35rem; border-radius: 4px; }
	.f { width: 100%; max-width: 560px; padding: 0.7rem 0.9rem; font-size: 1.4rem; background: var(--surface); color: var(--text);
		border: 1px solid var(--border); border-radius: 8px; }
	.f:focus { outline: none; border-color: var(--accent); }
	.ex { margin: 0.6rem 0 1rem; color: var(--muted); font-size: 0.9rem; display: flex; flex-wrap: wrap; gap: 0.4rem; align-items: center; }
	.ex button { background: var(--surface-2); color: var(--text); border: 1px solid var(--border); border-radius: 999px; padding: 0.15rem 0.7rem; cursor: pointer; }
	.ex button:hover { border-color: var(--accent); }
</style>
