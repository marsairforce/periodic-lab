<svelte:head><title>Molecules · Periodic Lab</title></svelte:head>

<script lang="ts">
	import { goto } from '$app/navigation';
	import Smiles2D from '#lib/Smiles2D.svelte';
	import Formula from '#lib/Formula.svelte';
	import FilterPanels from '#lib/FilterPanels.svelte';
	let { data } = $props();
	let q = $state('');
	let grouped = $state(true);
	// keep the box in sync with the URL (back/forward, direct links)
	$effect(() => { if (document.activeElement?.tagName !== 'INPUT') q = data.q; });

	let timer: ReturnType<typeof setTimeout>;
	const href = (over: Record<string, string>) => {
		const p = new URLSearchParams();
		const cur: Record<string, string> = { q: data.q, family: data.family, tag: data.tag, element: data.element, ...over };
		for (const [k, v] of Object.entries(cur)) if (v) p.set(k, v);
		return `/molecules${p.size ? `?${p}` : ''}`;
	};
	function search() {
		clearTimeout(timer);
		timer = setTimeout(() => goto(href({ q }), { replace: true, reset: false }), 250);
	}

	const groups = $derived.by(() => {
		const m = new Map<string, typeof data.molecules>();
		for (const mol of data.molecules) {
			const k = mol.family ?? 'unclassified';
			(m.get(k) ?? m.set(k, []).get(k)!).push(mol);
		}
		return [...m].sort((a, b) => b[1].length - a[1].length || a[0].localeCompare(b[0]));
	});
	const active = $derived(!!(data.q || data.family || data.tag || data.element));
</script>

<h1>Molecules</h1>
<input class="search" type="search" placeholder="Search by name, formula or SMILES…" bind:value={q} oninput={search} aria-label="Search molecules" />

<FilterPanels facets={data.facets} family={data.family} tag={data.tag} {href} />

<div class="bar">
	<span class="count">{data.molecules.length} molecule{data.molecules.length === 1 ? '' : 's'}</span>
	{#if active}
		<span class="sel">
			{#if data.q}<a class="chip q" href={href({ q: '' })} title="Remove search">“{data.q}” ✕</a>{/if}
			{#if data.element}<a class="chip q" href={href({ element: '' })} title="Remove element filter">Contains {data.element} ✕</a>{/if}
			{#if data.family}<a class="chip fam on" href={href({ family: '' })} title="Remove family filter">Family: {data.family} ✕</a>{/if}
			{#if data.tag}<a class="chip tag on" href={href({ tag: '' })} title="Remove tag filter">Tag: {data.tag} ✕</a>{/if}
		</span>
		<a href="/molecules">Clear all</a>
	{/if}
	<label><input type="checkbox" bind:checked={grouped} /> Group by family</label>
</div>

{#snippet card(m: (typeof data.molecules)[number])}
	<a class="card" href="/molecules/{m.cid}">
		{#if m.seed_only}
			<div class="thumb seed">structure not imported yet</div>
		{:else}
			<div class="thumb"><Smiles2D smiles={m.smiles} width={240} height={160} /></div>
		{/if}
		<strong>{m.name}</strong>
		{#if m.formula}<span class="f"><Formula formula={m.formula} /></span>{/if}
		<small>{#if m.seed_only}seed entry — run <code>fetch molecules --seed</code> + <code>seed</code>{:else}{m.molecular_weight ?? '—'} g/mol{/if}{#if m.family && !grouped} · {m.family}{/if}</small>
	</a>
{/snippet}

{#if !data.molecules.length}
	{#if active}
		<p class="empty">No molecules match these filters. Add more with <code>cargo run -- fetch molecules "name"</code> then <code>cargo run -- seed --only molecules</code>.</p>
	{:else}
		<p class="empty">No molecules yet. The bundled seed list (<code>data/molecules.txt</code> + snapshot) normally populates this page on first run; run <code>cargo run -- seed --only molecules</code> to load it, or Settings &gt; Reload seed data.</p>
	{/if}
{:else if grouped}
	{#each groups as [family, mols] (family)}
		<section class="grp">
			<h2><a href={href({ family })}>{family}</a> <small>{mols.length}</small></h2>
			<div class="grid">{#each mols as m (m.cid)}{@render card(m)}{/each}</div>
		</section>
	{/each}
{:else}
	<div class="grid">{#each data.molecules as m (m.cid)}{@render card(m)}{/each}</div>
{/if}

<style>
	.search { width: 100%; max-width: 480px; margin: 0.5rem 0 0.9rem; padding: 0.55rem 0.8rem; font-size: 1rem;
		background: var(--surface); color: var(--text); border: 1px solid var(--border); border-radius: 8px; }
	.search:focus { outline: none; border-color: var(--accent); }
	.sel { display: flex; gap: 0.4rem; flex-wrap: wrap; }
	.bar { display: flex; gap: 1rem; align-items: center; margin: 0.9rem 0; color: var(--muted); font-size: 0.9rem; }
	.bar label { margin-left: auto; cursor: pointer; color: var(--text); }
	section.grp { margin-bottom: 1.5rem; }
	h2 { font-size: 1.1rem; text-transform: capitalize; margin: 1rem 0 0.6rem; padding-bottom: 0.3rem; border-bottom: 1px solid var(--border); }
	h2 a { color: var(--text); text-decoration: none; }
	h2 a:hover { color: var(--accent); }
	h2 small { color: var(--muted); font-weight: 400; }
	.grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(210px, 1fr)); gap: 0.9rem; }
	.card { display: flex; flex-direction: column; gap: 0.15rem; padding: 0.75rem; text-decoration: none; color: var(--text);
		background: var(--surface); border: 1px solid var(--border); border-radius: 10px; }
	.card:hover { border-color: var(--accent); background: var(--surface-2); }
	.thumb { background: var(--surface-2); border-radius: 6px; margin-bottom: 0.4rem; }
	.thumb.seed { display: flex; align-items: center; justify-content: center; min-height: 160px; color: var(--muted); font-size: 0.85rem; border: 1px dashed var(--border); }
	.f { color: var(--accent); }
	small, .empty { color: var(--muted); }
	strong { text-transform: capitalize; }
</style>
