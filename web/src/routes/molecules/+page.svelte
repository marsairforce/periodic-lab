<script lang="ts">
	import { goto } from '$app/navigation';
	import Smiles2D from '#lib/Smiles2D.svelte';
	import Formula from '#lib/Formula.svelte';
	let { data } = $props();
	let q = $state('');
	// keep the box in sync with the URL (back/forward, direct links)
	$effect(() => { if (document.activeElement?.tagName !== 'INPUT') q = data.q; });
	let timer: ReturnType<typeof setTimeout>;
	function search() {
		clearTimeout(timer);
		timer = setTimeout(() => goto(q ? `?q=${encodeURIComponent(q)}` : '?', { replace: true, reset: false }), 250);
	}
</script>

<h1>Molecules</h1>
<input class="search" type="search" placeholder="Search by name, formula or SMILES…" bind:value={q} oninput={search} aria-label="Search molecules" />

{#if data.molecules.length}
	<div class="grid">
		{#each data.molecules as m (m.cid)}
			<a class="card" href="/molecules/{m.cid}">
				<div class="thumb"><Smiles2D smiles={m.smiles} width={240} height={160} /></div>
				<strong>{m.name}</strong>
				<span class="f"><Formula formula={m.formula} /></span>
				<small>{m.molecular_weight ?? '—'} g/mol</small>
			</a>
		{/each}
	</div>
{:else}
	<p class="empty">No molecules match “{data.q}”. Import more with <code>cargo run -- import-molecules "name"</code>.</p>
{/if}

<style>
	.search { width: 100%; max-width: 480px; margin: 0.5rem 0 1.25rem; padding: 0.55rem 0.8rem; font-size: 1rem;
		background: var(--surface); color: var(--text); border: 1px solid var(--border); border-radius: 8px; }
	.search:focus { outline: none; border-color: var(--accent); }
	.grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(210px, 1fr)); gap: 0.9rem; }
	.card { display: flex; flex-direction: column; gap: 0.15rem; padding: 0.75rem; text-decoration: none; color: var(--text);
		background: var(--surface); border: 1px solid var(--border); border-radius: 10px; }
	.card:hover { border-color: var(--accent); background: var(--surface-2); }
	.thumb { background: var(--surface-2); border-radius: 6px; margin-bottom: 0.4rem; }
	.f { color: var(--accent); }
	small, .empty { color: var(--muted); }
	strong { text-transform: capitalize; }
</style>
