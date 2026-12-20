<svelte:head><title>Material · Periodic Lab</title></svelte:head>

<script lang="ts">
	import Crystal from '#lib/Crystal.svelte';
	import Formula from '#lib/Formula.svelte';
	import Term from '#lib/Term.svelte';
	import Composition from '#lib/Composition.svelte';
	import { elementsIn } from '#lib/formula.ts';
	let { data } = $props();
	const m = $derived(data.material);
	const elements = $derived(elementsIn(m.formula));
	// one distinct color per element: oxygen is always red, the rest cycle through a categorical palette
	const PALETTE = ['#4ea1ff', '#ffa94d', '#3ecf8e', '#c084fc', '#f5d90a', '#22d3ee', '#f472b6', '#a3e635'];
	const colors = $derived.by(() => {
		let i = 0;
		return Object.fromEntries(elements.map((e) => [e, e === 'O' ? '#ff5a52' : PALETTE[i++ % PALETTE.length]]));
	});
	const tags = $derived((m.tags ?? '').split(',').filter(Boolean));

	type Tab = 'structure' | 'mass' | 'properties';
	let tab = $state<Tab>('structure');
	let spacefill = $state(false);
	let supercell = $state<1 | 2>(1);

	const fmt = (v: number | null, d = 2, unit = '') => (v == null ? '—' : `${v.toFixed(d)}${unit ? ' ' + unit : ''}`);
	const stable = $derived(m.energy_above_hull != null && m.energy_above_hull < 0.001);
</script>

<a href="/materials">← Materials</a>

<section class="card">
	<h1>{m.name}</h1>
	<p class="formula"><Formula formula={m.formula} /></p>
	{#if m.seed_only}<p class="seed">Seed entry from the bundled list — crystal structure not imported yet. Run <code>cargo run -- import-materials --seed</code> (needs a Materials Project API key) to fetch it.</p>{/if}
	{#if m.uses}<p class="uses"><b>What it's for</b> {m.uses}</p>{/if}
	{#if m.family || tags.length}
		<div class="badges">
			{#if m.family}<a class="chip fam" title="Family" href="/materials?family={encodeURIComponent(m.family)}">{m.family}</a>{/if}
			{#each tags as t}<a class="chip tag" title="Tag" href="/materials?tag={encodeURIComponent(t)}">{t}</a>{/each}
		</div>
	{/if}
	<div class="els">
		<span class="lbl">Elements</span>
		{#each elements as s}<a class="el" href="/element/{s}" style="--c:{colors[s]}"><i></i>{s}</a>{/each}
	</div>
</section>

<div class="tabs" role="tablist">
	<button role="tab" aria-selected={tab === 'structure'} class:active={tab === 'structure'} onclick={() => (tab = 'structure')}>Crystal structure</button>
	<button role="tab" aria-selected={tab === 'mass'} class:active={tab === 'mass'} onclick={() => (tab = 'mass')}>Molar mass</button>
	<button role="tab" aria-selected={tab === 'properties'} class:active={tab === 'properties'} onclick={() => (tab = 'properties')}>Properties</button>
</div>

<section class="panel">
	{#if tab === 'structure'}
		{#if m.seed_only || !m.cif}
			<p class="meta">No crystal structure yet for {m.name}: this is a seed entry. Run <code>cargo run -- import-materials --seed</code> (needs a Materials Project API key) to fetch it.</p>
		{:else}
		<div class="controls">
			<label><input type="checkbox" bind:checked={spacefill} /> Space-filling</label>
			<span class="seg" role="group" aria-label="Supercell size">
				<button class:on={supercell === 1} onclick={() => (supercell = 1)}>1×1×1</button>
				<button class:on={supercell === 2} onclick={() => (supercell = 2)}>2×2×2</button>
			</span>
			<span class="meta">{m.space_group ?? '?'}{#if m.space_group_number}{` (#${m.space_group_number})`}{/if}{' · ' + (m.crystal_system ?? '')}</span>
		</div>
		<Crystal cif={m.cif} {spacefill} {supercell} {colors} />
		<p class="meta">Drag to rotate, scroll to zoom. Box = the unit cell. Source: {m.source}.</p>
		{/if}
	{:else if tab === 'mass'}
		<Composition formula={m.formula} elements={data.elements} particle="formula units" />
	{:else}
		<dl>
			<dt><Term id="space-group">Space group</Term></dt><dd>{m.space_group ?? '—'}{#if m.space_group_number}{` (#${m.space_group_number})`}{/if}</dd>
			<dt><Term id="crystal-system">Crystal system</Term></dt><dd>{m.crystal_system ?? '—'}</dd>
			<dt>Atoms per cell</dt><dd>{m.nsites ?? '—'}</dd>
			<dt>Density</dt><dd>{fmt(m.density, 2, 'g/cm³')}</dd>
			<dt><Term id="band-gap">Band gap</Term></dt><dd>{fmt(m.band_gap, 2, 'eV')} <span class="note"><Term id="dft">DFT</Term> value; usually underestimates the measured gap, and often reads 0 for real semiconductors.</span></dd>
			{#if m.magnetic_ordering}
				<dt><Term id="magnetic-ordering">Magnetic ordering</Term></dt><dd>{({ FM: 'Ferromagnetic', FiM: 'Ferrimagnetic', AFM: 'Antiferromagnetic', NM: 'Non-magnetic' } as Record<string, string>)[m.magnetic_ordering] ?? m.magnetic_ordering} <span class="note">DFT result for the ground-state spin arrangement, not a measurement.</span></dd>
			{/if}
			{#if m.total_magnetization != null && Math.abs(m.total_magnetization) > 0.01}
				<dt>Total magnetization</dt><dd>{fmt(m.total_magnetization, 2, 'μB')} <span class="note">Computed for Materials Project's calculation cell, which may differ from the cell drawn here, so it is not a per-formula-unit value. Curie temperature, coercivity and energy product are not included.</span></dd>
			{/if}
			<dt><Term id="energy-above-hull">Energy above hull</Term></dt><dd>{fmt(m.energy_above_hull, 3, 'eV/atom')}{#if m.energy_above_hull != null} <span class="note">{stable ? 'on the hull: thermodynamically stable' : 'metastable or high-pressure/synthesis-dependent'}</span>{/if}</dd>
			<dt>Source</dt><dd>{#if m.seed_only}Bundled seed list (<code>data/materials.txt</code>){:else}<a href="https://next-gen.materialsproject.org/materials/{m.id}" target="_blank" rel="noreferrer">{m.source}: {m.id} ↗</a>{/if}</dd>
		</dl>
	{/if}
</section>

<style>
	.uses { margin: 0.2rem 0 0.8rem; max-width: 70ch; line-height: 1.5; }
	.uses b { color: var(--muted); font-size: 0.75rem; text-transform: uppercase; letter-spacing: 0.06em; margin-right: 0.5rem; }
	.card { margin: 0.75rem 0 1rem; padding: 1.1rem 1.25rem; background: var(--surface); border: 1px solid var(--border);
		border-left: 6px solid var(--tag); border-radius: 10px; }
	.formula { font-size: 1.6rem; color: var(--accent); margin: 0 0 0.6rem; font-weight: 700; }
	.badges { display: flex; flex-wrap: wrap; gap: 0.35rem; margin-bottom: 0.7rem; }
	.els { display: flex; gap: 0.35rem; align-items: center; flex-wrap: wrap; }
	.lbl { color: var(--muted); font-size: 0.8rem; text-transform: uppercase; letter-spacing: 0.05em; margin-right: 0.3rem; }
	.el { text-decoration: none; color: var(--text); background: var(--surface-2); border: 1px solid var(--border);
		border-radius: 6px; padding: 0.1rem 0.5rem; font-weight: 700; min-width: 2rem; text-align: center; }
	.el { display: inline-flex; align-items: center; gap: 0.35rem; }
	.el i { width: 0.7rem; height: 0.7rem; border-radius: 50%; background: var(--c); display: inline-block; }
	.el:hover { border-color: var(--accent); color: var(--accent); }
	.tabs { display: flex; gap: 0.25rem; border-bottom: 1px solid var(--border); }
	.tabs button { background: none; color: var(--muted); border: none; border-bottom: 2px solid transparent; padding: 0.6rem 1rem; cursor: pointer; font-size: 0.95rem; }
	.tabs button:hover { color: var(--text); }
	.tabs button.active { color: var(--text); border-bottom-color: var(--tag); }
	.panel { background: var(--surface); border: 1px solid var(--border); border-top: none; border-radius: 0 0 10px 10px; padding: 1.25rem; }
	.controls { display: flex; gap: 1rem; align-items: center; flex-wrap: wrap; margin-bottom: 0.75rem; }
	.seg { display: inline-flex; border: 1px solid var(--border); border-radius: 6px; overflow: hidden; }
	.seg button { background: var(--surface-2); color: var(--text); border: none; padding: 0.25rem 0.7rem; cursor: pointer; }
	.seg button.on { background: var(--tag); color: #fff; }
	.meta { color: var(--muted); font-size: 0.9rem; }
	.seed { color: var(--muted); border: 1px dashed var(--border); border-radius: 8px; padding: 0.6rem 0.8rem; }
	.controls .meta { margin-left: auto; font-family: ui-monospace, monospace; }
	dl { display: grid; grid-template-columns: max-content 1fr; gap: 0.6rem 1.5rem; margin: 0; }
	dt { color: var(--muted); } dd { margin: 0; }
	.note { display: block; color: var(--muted); font-size: 0.82rem; }
</style>
