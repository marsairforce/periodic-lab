<svelte:head><title>Draw molecule · Periodic Lab</title></svelte:head>

<script lang="ts">
	import Smiles2D from '#lib/Smiles2D.svelte';
	let smiles = $state('CC(=O)Oc1ccccc1C(=O)O');
	let err = $state<string | null>(null);
	const examples: [string, string][] = [
		['Ethanol', 'CCO'],
		['Benzene', 'c1ccccc1'],
		['Aspirin', 'CC(=O)Oc1ccccc1C(=O)O'],
		['Caffeine', 'CN1C=NC2=C1C(=O)N(C(=O)N2C)C'],
		['Glycine', 'NCC(=O)O'],
		['Cyclohexane', 'C1CCCCC1']
	];
</script>

<h1>SMILES Sketch</h1>
<p class="lead">Type or paste a SMILES string to see its 2D structure. SMILES is a compact text notation: atoms are letters, <code>=</code> is a double bond, <code>c</code> is an aromatic carbon, and ring numbers close rings.</p>

<input bind:value={smiles} spellcheck="false" autocomplete="off" aria-label="SMILES string" class:bad={!!err} />
<div class="chips">
	{#each examples as [label, s]}<button onclick={() => (smiles = s)}>{label}</button>{/each}
</div>

<div class="draw">
	<Smiles2D {smiles} width={700} height={460} onerror={(e) => (err = e)} />
</div>
{#if err}<p class="err">Not valid SMILES: {err}</p>{/if}

<style>
	.lead { color: var(--muted); max-width: 70ch; }
	code { background: var(--surface-2); padding: 0 0.3rem; border-radius: 4px; }
	input { width: 100%; max-width: 700px; padding: 0.6rem 0.8rem; font: 1rem ui-monospace, monospace; background: var(--surface);
		color: var(--text); border: 1px solid var(--border); border-radius: 8px; }
	input:focus { outline: none; border-color: var(--accent); }
	input.bad { border-color: var(--electron); }
	.chips { display: flex; flex-wrap: wrap; gap: 0.4rem; margin: 0.7rem 0 1rem; }
	.chips button { background: var(--surface-2); color: var(--text); border: 1px solid var(--border); border-radius: 999px; padding: 0.2rem 0.75rem; cursor: pointer; }
	.chips button:hover { border-color: var(--accent); }
	.draw { max-width: 700px; background: var(--surface); border: 1px solid var(--border); border-radius: 10px; }
	.err { color: var(--electron); }
</style>
