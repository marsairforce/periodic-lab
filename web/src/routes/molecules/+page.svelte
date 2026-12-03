<script lang="ts">
	import { goto } from '$app/navigation';
	import Smiles2D from '#lib/Smiles2D.svelte';
	import Formula from '#lib/Formula.svelte';
	let { data } = $props();
	let q = $state('');
	let grouped = $state(true);
	// keep the box in sync with the URL (back/forward, direct links)
	$effect(() => { if (document.activeElement?.tagName !== 'INPUT') q = data.q; });

	let timer: ReturnType<typeof setTimeout>;
	const href = (over: Record<string, string>) => {
		const p = new URLSearchParams();
		const cur: Record<string, string> = { q: data.q, family: data.family, tag: data.tag, ...over };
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
	const active = $derived(!!(data.q || data.family || data.tag));
</script>

<h1>Molecules</h1>
<input class="search" type="search" placeholder="Search by name, formula or SMILES…" bind:value={q} oninput={search} aria-label="Search molecules" />

<div class="facets">
	<section class="panel fam" aria-labelledby="fam-h">
		<header><h3 id="fam-h">Family</h3><span class="hint">chemical class · pick one</span></header>
		<div class="chips">
			{#each data.facets.families as [f, n]}
				<a class="chip fam" class:on={data.family === f} aria-current={data.family === f ? "true" : undefined} href={href({ family: data.family === f ? '' : f })}>{f} <small>{n}</small></a>
			{/each}
		</div>
	</section>
	<section class="panel tg" aria-labelledby="tag-h">
		<header><h3 id="tag-h">Tags</h3><span class="hint">uses &amp; roles · pick one</span></header>
		<div class="chips">
			{#each data.facets.tags as [t, n]}
				<a class="chip tag" class:on={data.tag === t} aria-current={data.tag === t ? "true" : undefined} href={href({ tag: data.tag === t ? '' : t })}>{t} <small>{n}</small></a>
			{/each}
		</div>
	</section>
</div>

<div class="bar">
	<span class="count">{data.molecules.length} molecule{data.molecules.length === 1 ? '' : 's'}</span>
	{#if active}
		<span class="sel">
			{#if data.q}<a class="chip q" href={href({ q: '' })} title="Remove search">“{data.q}” ✕</a>{/if}
			{#if data.family}<a class="chip fam on" href={href({ family: '' })} title="Remove family filter">Family: {data.family} ✕</a>{/if}
			{#if data.tag}<a class="chip tag on" href={href({ tag: '' })} title="Remove tag filter">Tag: {data.tag} ✕</a>{/if}
		</span>
		<a href="/molecules">Clear all</a>
	{/if}
	<label><input type="checkbox" bind:checked={grouped} /> Group by family</label>
</div>

{#snippet card(m: (typeof data.molecules)[number])}
	<a class="card" href="/molecules/{m.cid}">
		<div class="thumb"><Smiles2D smiles={m.smiles} width={240} height={160} /></div>
		<strong>{m.name}</strong>
		<span class="f"><Formula formula={m.formula} /></span>
		<small>{m.molecular_weight ?? '—'} g/mol{#if m.family && !grouped} · {m.family}{/if}</small>
	</a>
{/snippet}

{#if !data.molecules.length}
	<p class="empty">No molecules match these filters. Import more with <code>cargo run -- import-molecules "name"</code>.</p>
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
	.facets { display: grid; grid-template-columns: repeat(auto-fit, minmax(380px, 1fr)); gap: 0.75rem; margin-bottom: 0.75rem; }
	.panel { background: var(--surface); border: 1px solid var(--border); border-radius: 10px; padding: 0.6rem 0.8rem 0.75rem;
		border-top: 3px solid var(--accent); margin: 0; }
	.panel.tg { border-top-color: var(--tag); }
	.panel header { display: flex; align-items: baseline; gap: 0.6rem; margin-bottom: 0.5rem; }
	h3 { margin: 0; font-size: 0.8rem; text-transform: uppercase; letter-spacing: 0.06em; color: var(--accent); }
	.tg h3 { color: var(--tag); }
	.hint { color: var(--muted); font-size: 0.78rem; }
	.chips { display: flex; flex-wrap: wrap; gap: 0.35rem; }
	.chip { text-decoration: none; color: var(--text); background: var(--surface-2); border: 1px solid var(--border);
		padding: 0.12rem 0.65rem; font-size: 0.85rem; text-transform: capitalize; }
	/* family = rounded rectangles in blue; tags = pills in teal with a # marker (shape differs, not just color) */
	.chip.fam { border-radius: 6px; border-left: 3px solid var(--accent); }
	.chip.tag { border-radius: 999px; border-color: color-mix(in srgb, var(--tag) 45%, var(--border)); }
	.chip.tag::before { content: '#'; color: var(--tag); margin-right: 0.15rem; }
	.chip.q { border-radius: 999px; text-transform: none; }
	.chip small { color: var(--muted); }
	.chip.fam:hover { border-color: var(--accent); }
	.chip.tag:hover { border-color: var(--tag); }
	.chip.fam.on { background: var(--accent); border-color: var(--accent); color: #fff; }
	.chip.tag.on { background: var(--tag); border-color: var(--tag); color: #fff; }
	.chip.tag.on::before { color: #fff; }
	.chip.on small { color: #ffffffcc; }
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
	.f { color: var(--accent); }
	small, .empty { color: var(--muted); }
	strong { text-transform: capitalize; }
</style>
