<script lang="ts">
	import Bohr from '#lib/Bohr.svelte';
	import Crystal from '#lib/Crystal.svelte';
	import OrbitalDiagram from '#lib/OrbitalDiagram.svelte';
	let { data } = $props();
	const e = $derived(data.element);
	let picked = $state(0);
	const crystal = $derived(data.crystals[picked] ?? data.crystals[0]);
</script>

<a href="/">← Table</a>
<h1>{e.name} ({e.symbol}) — Z={e.atomic_number}</h1>
<div style="max-width:360px"><Bohr config={e.electron_configuration} z={e.atomic_number} color="#{e.cpk_hex ?? 'ccc'}" /></div>
<h2>Orbital diagram</h2>
<div style="max-width:260px"><OrbitalDiagram config={e.electron_configuration} /></div>
<dl>
	<dt>Config</dt><dd>{e.electron_configuration}</dd>
	<dt>Mass</dt><dd>{e.atomic_mass}</dd>
	<dt>Category</dt><dd>{e.category}</dd>
	<dt>Melting / boiling (K)</dt><dd>{e.melting_point ?? '—'} / {e.boiling_point ?? '—'}</dd>
</dl>

{#if crystal}
	<h2>Crystal structure</h2>
	{#if data.crystals.length > 1}
		<select bind:value={picked}>
			{#each data.crystals as c, i}<option value={i}>{c.label} ({c.source ?? '?'})</option>{/each}
		</select>
	{:else}
		<p>{crystal.label}{crystal.space_group ? ` · ${crystal.space_group}` : ''}{crystal.source ? ` · ${crystal.source}` : ''}</p>
	{/if}
	<Crystal cif={crystal.cif} />
{/if}
