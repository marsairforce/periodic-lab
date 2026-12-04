<script lang="ts">
	import { page } from '$app/state';
	import { tick } from 'svelte';
	let { data } = $props();

	const cats = $derived([...new Set(data.entries.map((e) => e.category))]);
	let cat = $state<string | null>(null);
	let q = $state('');
	const byslug = $derived(new Map(data.entries.map((e) => [e.slug, e])));
	const shown = $derived(
		data.entries.filter((e) => (!cat || e.category === cat) && (!q.trim() || (e.term + ' ' + e.definition).toLowerCase().includes(q.trim().toLowerCase())))
	);
	const letters = $derived([...new Set(shown.map((e) => e.term[0].toUpperCase()))]);
	const alphabet = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ'.split('');

	// scroll to and highlight #anchor on load and whenever the hash changes
	const target = $derived(page.url.hash.slice(1));
	$effect(() => {
		const t = target;
		if (!t || !data.entries.length) return;
		tick().then(() => document.getElementById(t)?.scrollIntoView({ block: 'start' }));
	});
</script>

<svelte:head><title>Glossary · Periodic Lab</title></svelte:head>

<h1>Glossary</h1>
<p class="lede">Plain-language definitions for the terms used around the site. Dotted-underlined words elsewhere link here.</p>

<input class="q" type="search" bind:value={q} placeholder="Search {data.entries.length} terms…" aria-label="Search the glossary" />
<div class="chips">
	<button class:on={cat === null} onclick={() => (cat = null)}>All</button>
	{#each cats as c}<button class:on={cat === c} onclick={() => (cat = cat === c ? null : c)}>{c}</button>{/each}
</div>
<nav class="az" aria-label="Jump to letter">
	{#each alphabet as l}
		{#if letters.includes(l)}<a href="#letter-{l}" onclick={(e) => { e.preventDefault(); document.getElementById('letter-' + l)?.scrollIntoView({ block: 'start' }); }}>{l}</a>{:else}<span>{l}</span>{/if}
	{/each}
</nav>

{#if shown.length === 0}
	<p class="empty">No terms match.</p>
{/if}
<dl>
	{#each shown as e, i (e.slug)}
		{#if i === 0 || e.term[0].toUpperCase() !== shown[i - 1].term[0].toUpperCase()}
			<div class="letter" id="letter-{e.term[0].toUpperCase()}">{e.term[0].toUpperCase()}</div>
		{/if}
		<div class="entry" class:hit={target === e.slug} id={e.slug}>
			<dt><a href="#{e.slug}">{e.term}</a> <span class="cat">{e.category}</span></dt>
			<dd>
				{e.definition}
				{#if e.see_also.length}
					<span class="see">See also: {#each e.see_also as s, k}{k ? ', ' : ''}<a href="#{s}">{byslug.get(s)?.term ?? s}</a>{/each}</span>
				{/if}
			</dd>
		</div>
	{/each}
</dl>

<style>
	.lede { color: var(--muted); }
	.q { width: 100%; max-width: 480px; padding: 0.6rem 0.8rem; font-size: 1rem; background: var(--surface); color: var(--text); border: 1px solid var(--border); border-radius: 8px; }
	.q:focus { outline: none; border-color: var(--accent); }
	.chips { display: flex; flex-wrap: wrap; gap: 0.4rem; margin: 0.8rem 0; }
	.chips button { background: var(--surface-2); color: var(--text); border: 1px solid var(--border); border-radius: 999px; padding: 0.2rem 0.8rem; cursor: pointer; }
	.chips button.on { border-color: var(--accent); color: var(--accent); }
	.az { display: flex; flex-wrap: wrap; gap: 0.15rem; margin-bottom: 1rem; }
	.az a, .az span { width: 1.7rem; text-align: center; padding: 0.15rem 0; border-radius: 4px; font-size: 0.9rem; }
	.az a { color: var(--text); text-decoration: none; background: var(--surface-2); }
	.az a:hover { color: var(--accent); }
	.az span { color: var(--border); }
	dl { max-width: 760px; margin: 0; }
	.letter { font-size: 1.4rem; font-weight: 700; color: var(--accent); margin: 1.4rem 0 0.3rem; border-bottom: 1px solid var(--border); scroll-margin-top: 4rem; }
	.entry { padding: 0.6rem 0.7rem; margin: 0 -0.7rem; border-radius: 8px; scroll-margin-top: 4rem; }
	.entry.hit { background: color-mix(in srgb, var(--accent) 14%, transparent); }
	dt { font-weight: 700; font-size: 1.05rem; }
	dt a { color: var(--text); text-decoration: none; }
	dt a:hover { color: var(--accent); }
	.cat { font-weight: 400; font-size: 0.72rem; color: var(--muted); text-transform: uppercase; letter-spacing: 0.06em; margin-left: 0.5rem; }
	dd { margin: 0.2rem 0 0; line-height: 1.55; }
	.see { display: block; margin-top: 0.3rem; color: var(--muted); font-size: 0.88rem; }
	.empty { color: var(--muted); }
</style>
