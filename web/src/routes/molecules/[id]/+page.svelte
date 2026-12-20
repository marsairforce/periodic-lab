<svelte:head><title>Molecule · Periodic Lab</title></svelte:head>

<script lang="ts">
	import Smiles2D from '#lib/Smiles2D.svelte';
	import Molecule3D from '#lib/Molecule3D.svelte';
	import Formula from '#lib/Formula.svelte';
	import Composition from '#lib/Composition.svelte';
	let { data } = $props();
	const m = $derived(data.molecule);

	type Tab = '2d' | '3d' | 'mass' | 'details';
	let tab = $state<Tab>('2d');
	let err = $state<string | null>(null);
	let copied = $state(false);
	async function copy(text: string) {
		await navigator.clipboard.writeText(text);
		copied = true;
		setTimeout(() => (copied = false), 1200);
	}
	const rows = $derived([
		['IUPAC name', m.iupac_name],
		['Molecular weight', m.molecular_weight != null ? `${m.molecular_weight} g/mol` : null],
		['SMILES', m.smiles],
		['InChIKey', m.inchikey],
		['PubChem CID', m.cid > 0 ? String(m.cid) : null]
	] as [string, string | null][]);
</script>

<a href="/molecules">← Molecules</a>

<section class="card">
	<h1>{m.name}</h1>
	{#if m.formula}<p class="formula"><Formula formula={m.formula} /> <span class="w">{m.molecular_weight ?? '—'} g/mol</span></p>{/if}
	{#if m.seed_only}<p class="seed">Seed entry from the bundled list — structure not in the snapshot yet. Run <code>cargo run -- fetch molecules --seed</code> then <code>cargo run -- seed --only molecules</code>.</p>{/if}
	{#if m.uses}<p class="uses"><b>What it's for</b> {m.uses}</p>{/if}
	{#if m.family || m.tags}
		<div class="badges">
			{#if m.family}<a class="badge fam" title="Family" href="/molecules?family={encodeURIComponent(m.family)}">{m.family}</a>{/if}
			{#each (m.tags ?? '').split(',').filter(Boolean) as t}
				<a class="badge tag" title="Tag" href="/molecules?tag={encodeURIComponent(t)}">{t}</a>
			{/each}
		</div>
	{/if}
	{#if m.smiles}
		<div class="smiles">
			<code>{m.smiles}</code>
			<button onclick={() => copy(m.smiles)}>{copied ? 'Copied ✓' : 'Copy SMILES'}</button>
		</div>
	{/if}
</section>

<div class="tabs" role="tablist">
	<button role="tab" aria-selected={tab === '2d'} class:active={tab === '2d'} onclick={() => (tab = '2d')}>2D structure</button>
	<button role="tab" aria-selected={tab === '3d'} class:active={tab === '3d'} onclick={() => (tab = '3d')}>3D model</button>
	<button role="tab" aria-selected={tab === 'mass'} class:active={tab === 'mass'} onclick={() => (tab = 'mass')}>Molar mass</button>
	<button role="tab" aria-selected={tab === 'details'} class:active={tab === 'details'} onclick={() => (tab = 'details')}>Details</button>
</div>

<section class="panel">
	{#if tab === '2d'}
		{#if m.seed_only || !m.smiles}
			<p class="empty">No structure yet for {m.name}: this is a seed entry. Run <code>cargo run -- fetch molecules --seed</code> then <code>cargo run -- seed --only molecules</code>.</p>
		{:else}
			<div class="draw"><Smiles2D smiles={m.smiles} width={640} height={420} onerror={(e) => (err = e)} /></div>
			{#if err}<p class="empty">Couldn’t draw this SMILES: {err}</p>{/if}
		{/if}
	{:else if tab === '3d'}
		{#if m.sdf_3d}
			<Molecule3D sdf={m.sdf_3d} />
			<p class="meta">Drag to rotate, scroll to zoom. {m.model_source === 'rdkit' ? 'Computed geometry (RDKit, approximate), not an experimental structure.' : '3D conformer from PubChem.'}</p>
		{:else if m.seed_only}
			<p class="empty">No 3D model yet for {m.name}. Run <code>cargo run -- fetch molecules --3d</code> then <code>cargo run -- seed --only models</code> to fetch/load PubChem conformers.</p>
		{:else}
			<p class="empty">No 3D model for {m.name}: PubChem has no conformer and no bundled RDKit geometry. <code>cargo run -- fetch molecules --3d</code> retries PubChem; <code>tools/</code> can generate one for suitable compounds.</p>
		{/if}
	{:else if tab === 'mass'}
		{#if m.formula}
			<Composition formula={m.formula} elements={data.elements} particle="molecules" />
		{:else}
			<p class="empty">No formula yet for {m.name}: this is a seed entry, enriched by <code>cargo run -- fetch molecules --seed</code> + <code>seed --only molecules</code>.</p>
		{/if}
	{:else}
		<dl>
			{#each rows as [k, v]}
				{#if v}<dt>{k}</dt><dd>{v}</dd>{/if}
			{/each}
			<dt>Source</dt><dd>{#if m.cid > 0}<a href="https://pubchem.ncbi.nlm.nih.gov/compound/{m.cid}" target="_blank" rel="noreferrer">PubChem ↗</a>{#if m.source === 'snapshot'} (bundled snapshot, <code>data/molecules_snapshot.json</code>){/if}{:else}Bundled seed list (<code>data/molecules.txt</code>){/if}</dd>
		</dl>
	{/if}
</section>

<style>
	.uses { margin: 0.2rem 0 0.8rem; max-width: 70ch; line-height: 1.5; }
	.uses b { color: var(--muted); font-size: 0.75rem; text-transform: uppercase; letter-spacing: 0.06em; margin-right: 0.5rem; }
	.card { margin: 0.75rem 0 1rem; padding: 1.1rem 1.25rem; background: var(--surface); border: 1px solid var(--border);
		border-left: 6px solid var(--accent); border-radius: 10px; }
	h1 { text-transform: capitalize; }
	.formula { font-size: 1.4rem; color: var(--accent); margin: 0 0 0.6rem; }
	.w { color: var(--muted); font-size: 0.95rem; margin-left: 0.6rem; }
	.badges { display: flex; flex-wrap: wrap; gap: 0.35rem; margin-bottom: 0.7rem; }
	.badge { text-decoration: none; color: var(--text); background: var(--surface-2); border: 1px solid var(--border);
		border-radius: 999px; padding: 0.1rem 0.65rem; font-size: 0.85rem; text-transform: capitalize; }
	.badge.fam { border-radius: 6px; border-left: 3px solid var(--accent); }
	.badge.tag { border-color: color-mix(in srgb, var(--tag) 45%, var(--border)); }
	.badge.tag::before { content: '#'; color: var(--tag); margin-right: 0.15rem; }
	.badge.fam:hover { border-color: var(--accent); }
	.badge.tag:hover { border-color: var(--tag); }
	.smiles { display: flex; gap: 0.6rem; align-items: center; flex-wrap: wrap; }
	code { background: var(--surface-2); padding: 0.25rem 0.5rem; border-radius: 6px; word-break: break-all; }
	.smiles button { background: var(--surface-2); color: var(--text); border: 1px solid var(--border); border-radius: 6px; padding: 0.25rem 0.6rem; cursor: pointer; }
	.tabs { display: flex; gap: 0.25rem; border-bottom: 1px solid var(--border); }
	.tabs button { background: none; color: var(--muted); border: none; border-bottom: 2px solid transparent; padding: 0.6rem 1rem; cursor: pointer; font-size: 0.95rem; }
	.tabs button:hover { color: var(--text); }
	.tabs button.active { color: var(--text); border-bottom-color: var(--accent); }
	.panel { background: var(--surface); border: 1px solid var(--border); border-top: none; border-radius: 0 0 10px 10px; padding: 1.25rem; }
	.draw { max-width: 640px; margin: 0 auto; background: var(--surface-2); border-radius: 8px; }
	dl { display: grid; grid-template-columns: max-content 1fr; gap: 0.5rem 1.25rem; margin: 0; }
	dt { color: var(--muted); } dd { margin: 0; word-break: break-all; }
	.meta, .empty { color: var(--muted); }
	.seed { color: var(--muted); border: 1px dashed var(--border); border-radius: 8px; padding: 0.6rem 0.8rem; }
</style>
