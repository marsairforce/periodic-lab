<svelte:head><title>Materials · Periodic Lab</title></svelte:head>

<script lang="ts">
	import { goto } from '$app/navigation';
	import Formula from '#lib/Formula.svelte';
	import FilterPanels from '#lib/FilterPanels.svelte';
	let { data } = $props();
	let q = $state('');
	let grouped = $state(true);
	$effect(() => { if (document.activeElement?.tagName !== 'INPUT') q = data.q; });

	let timer: ReturnType<typeof setTimeout>;
	const href = (over: Record<string, string>) => {
		const p = new URLSearchParams();
		const cur: Record<string, string> = { q: data.q, family: data.family, tag: data.tag, element: data.element, ordering: data.ordering, ...over };
		for (const [k, v] of Object.entries(cur)) if (v) p.set(k, v);
		return `/materials${p.size ? `?${p}` : ''}`;
	};
	function search() {
		clearTimeout(timer);
		timer = setTimeout(() => goto(href({ q }), { replace: true, reset: false }), 250);
	}

	const groups = $derived.by(() => {
		const m = new Map<string, typeof data.materials>();
		for (const mat of data.materials) {
			const k = mat.family ?? 'unclassified';
			(m.get(k) ?? m.set(k, []).get(k)!).push(mat);
		}
		return [...m].sort((a, b) => b[1].length - a[1].length || a[0].localeCompare(b[0]));
	});
	const ORDER_LABEL: Record<string, string> = { FM: 'Ferromagnetic', FiM: 'Ferrimagnetic', AFM: 'Antiferromagnetic', NM: 'Non-magnetic' };
	const orderLabel = (o: string) => ORDER_LABEL[o] ?? o;
	const active = $derived(!!(data.q || data.family || data.tag || data.element || data.ordering));
</script>

<h1>Materials</h1>
<p class="lead">Crystalline compounds with real structures from Materials Project. Open one to rotate its unit cell. Entries marked as seed entries are from the bundled list and get their structure when <code>import-materials --seed</code> runs.</p>
<input class="search" type="search" placeholder="Search by name or formula…" bind:value={q} oninput={search} aria-label="Search materials" />

<FilterPanels facets={data.facets} family={data.family} tag={data.tag} {href} />

{#if data.facets.orderings?.length}
	<div class="order" role="group" aria-label="Magnetic ordering">
		<span class="hint">Magnetic ordering (DFT)</span>
		{#each data.facets.orderings as [o, n]}
			<a class="chip" class:on={data.ordering === o} aria-current={data.ordering === o ? 'true' : undefined} href={href({ ordering: data.ordering === o ? '' : o })}>{orderLabel(o)} <small>{n}</small></a>
		{/each}
	</div>
{/if}

<div class="bar">
	<span class="count">{data.materials.length} material{data.materials.length === 1 ? '' : 's'}</span>
	{#if active}
		<span class="sel">
			{#if data.q}<a class="chip q" href={href({ q: '' })} title="Remove search">“{data.q}” ✕</a>{/if}
			{#if data.element}<a class="chip q" href={href({ element: '' })} title="Remove element filter">Contains {data.element} ✕</a>{/if}
			{#if data.family}<a class="chip fam on" href={href({ family: '' })} title="Remove family filter">Family: {data.family} ✕</a>{/if}
			{#if data.ordering}<a class="chip q" href={href({ ordering: '' })} title="Remove ordering filter">{orderLabel(data.ordering)} ✕</a>{/if}
			{#if data.tag}<a class="chip tag on" href={href({ tag: '' })} title="Remove tag filter">Tag: {data.tag} ✕</a>{/if}
		</span>
		<a href="/materials">Clear all</a>
	{/if}
	<label><input type="checkbox" bind:checked={grouped} /> Group by family</label>
</div>

{#snippet card(m: (typeof data.materials)[number])}
	<a class="card" href="/materials/{m.id}">
		<span class="formula"><Formula formula={m.formula} /></span>
		<strong>{m.name}</strong>
		<span class="sg">{#if m.seed_only}structure not imported yet{:else}{m.space_group ?? '—'}{#if m.crystal_system}{' · ' + m.crystal_system}{/if}{/if}</span>
		<small>{#if m.seed_only}seed entry{:else}{m.nsites ?? '?'} atoms/cell{#if m.band_gap != null}{' · gap ' + m.band_gap.toFixed(2) + ' eV'}{/if}{/if}{#if m.family && !grouped}{' · ' + m.family}{/if}</small>
	</a>
{/snippet}

{#if !data.materials.length}
	{#if active}
		<p class="empty">No materials match these filters. Add formulas to <code>data/materials.txt</code> and run <code>cargo run -- import-materials --seed</code>.</p>
	{:else}
		<p class="empty">No materials yet. The bundled seed list (<code>data/materials.txt</code>) normally populates this page at startup; run <code>cargo run -- import-materials --seed</code> (needs a Materials Project API key) to fetch crystal structures.</p>
	{/if}
{:else if grouped}
	{#each groups as [family, mats] (family)}
		<section class="grp">
			<h2><a href={href({ family })}>{family}</a> <small>{mats.length}</small></h2>
			<div class="grid">{#each mats as m (m.id)}{@render card(m)}{/each}</div>
		</section>
	{/each}
{:else}
	<div class="grid">{#each data.materials as m (m.id)}{@render card(m)}{/each}</div>
{/if}

<style>
	.order { display: flex; flex-wrap: wrap; align-items: center; gap: 0.35rem; margin: 0 0 0.75rem; }
	.order .hint { color: var(--muted); font-size: 0.78rem; margin-right: 0.3rem; }
	.lead { color: var(--muted); margin: 0 0 0.75rem; }
	.search { width: 100%; max-width: 480px; margin: 0.25rem 0 0.9rem; padding: 0.55rem 0.8rem; font-size: 1rem;
		background: var(--surface); color: var(--text); border: 1px solid var(--border); border-radius: 8px; }
	.search:focus { outline: none; border-color: var(--accent); }
	.bar { display: flex; gap: 1rem; align-items: center; margin: 0.9rem 0; color: var(--muted); font-size: 0.9rem; }
	.bar label { margin-left: auto; cursor: pointer; color: var(--text); }
	.sel { display: flex; gap: 0.4rem; flex-wrap: wrap; }
	section.grp { margin-bottom: 1.5rem; }
	h2 { font-size: 1.1rem; text-transform: capitalize; margin: 1rem 0 0.6rem; padding-bottom: 0.3rem; border-bottom: 1px solid var(--border); }
	h2 a { color: var(--text); text-decoration: none; }
	h2 a:hover { color: var(--accent); }
	h2 small { color: var(--muted); font-weight: 400; }
	.grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(220px, 1fr)); gap: 0.9rem; }
	.card { display: flex; flex-direction: column; gap: 0.2rem; padding: 0.9rem 1rem; text-decoration: none; color: var(--text);
		background: var(--surface); border: 1px solid var(--border); border-radius: 10px; }
	.card:hover { border-color: var(--accent); background: var(--surface-2); }
	.formula { font-size: 1.6rem; font-weight: 700; color: var(--accent); }
	.sg { font-family: ui-monospace, monospace; font-size: 0.82rem; color: var(--tag); }
	small, .empty { color: var(--muted); }
</style>
