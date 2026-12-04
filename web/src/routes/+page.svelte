<script lang="ts">
	import { goto } from '$app/navigation';
	import { rank, bestMatch } from '#lib/elementSearch.ts';
	let { data } = $props();

	let q = $state('');
	let input: HTMLInputElement;
	const searching = $derived(q.trim().length > 0);
	const hits = $derived(searching ? data.elements.filter((e) => rank(e, q) > 0) : []);
	const best = $derived(bestMatch(data.elements, q));

	// f-block rows rendered below the main table (rows 9 & 10)
	function pos(e: (typeof data.elements)[number]) {
		if (e.group_num) return { row: e.period, col: e.group_num };
		const first = e.atomic_number < 90 ? 57 : 89;
		return { row: e.atomic_number < 90 ? 9 : 10, col: 3 + (e.atomic_number - first) };
	}

	function onkeydown(ev: KeyboardEvent) {
		const t = ev.target as HTMLElement;
		const typing = /^(INPUT|SELECT|TEXTAREA)$/.test(t.tagName);
		if (ev.key === '/' && !typing && !ev.metaKey && !ev.ctrlKey && !ev.altKey) {
			ev.preventDefault();
			input?.focus();
			input?.select();
		}
	}
	function onInputKey(ev: KeyboardEvent) {
		if (ev.key === 'Enter' && best) goto(`/element/${best.symbol}`);
		if (ev.key === 'Escape') {
			q = '';
			input.blur();
		}
	}
</script>

<svelte:window {onkeydown} />

<div class="search">
	<input
		bind:this={input}
		bind:value={q}
		onkeydown={onInputKey}
		type="search"
		placeholder="Search elements by name, symbol, number or group…"
		aria-label="Search elements"
		autocomplete="off"
		spellcheck="false"
	/>
	<kbd title="Press / to search">/</kbd>
	<span class="status" aria-live="polite">
		{#if !searching}
			{data.elements.length} elements
		{:else if hits.length === 0}
			No matches
		{:else if best}
			{hits.length} match{hits.length === 1 ? '' : 'es'} · <b>Enter</b> opens {best.name}
		{:else}
			{hits.length} match{hits.length === 1 ? '' : 'es'}
		{/if}
	</span>
</div>

<div class="table">
	{#each data.elements as e}
		{@const p = pos(e)}
		{@const r = rank(e, q)}
		<a
			class="cell"
			class:dim={searching && r === 0}
			class:hit={searching && r > 0}
			class:best={best?.symbol === e.symbol}
			href="/element/{e.symbol}"
			style="grid-row:{p.row};grid-column:{p.col};--c:#{e.cpk_hex ?? 'ccc'}"
		>
			<small>{e.atomic_number}</small>
			<strong>{e.symbol}</strong>
			<small>{e.name}</small>
		</a>
	{/each}
</div>

<style>
	.search { position: relative; display: flex; align-items: center; gap: 0.9rem; margin: 0 0 1rem; flex-wrap: wrap; }
	input { width: 100%; max-width: 440px; padding: 0.55rem 2.2rem 0.55rem 0.8rem; font-size: 1rem; background: var(--surface);
		color: var(--text); border: 1px solid var(--border); border-radius: 8px; }
	input:focus { outline: none; border-color: var(--accent); }
	kbd { position: absolute; left: min(400px, calc(100% - 2rem)); font: 0.75rem ui-monospace, monospace; color: var(--muted);
		border: 1px solid var(--border); border-radius: 4px; padding: 0 0.35rem; background: var(--surface-2); pointer-events: none; }
	input:focus + kbd, input:not(:placeholder-shown) + kbd { display: none; }
	.status { color: var(--muted); font-size: 0.9rem; }
	.status b { color: var(--text); font-weight: 600; }

	.table { display: grid; grid-template-columns: repeat(18, 1fr); gap: 4px; }
	.cell { display: flex; flex-direction: column; align-items: center; padding: 4px 2px; text-decoration: none;
		color: var(--text); background: var(--surface); border: 1px solid var(--border);
		border-top: 3px solid var(--c); border-radius: 4px; transition: opacity 0.12s, transform 0.12s; }
	.cell:hover { background: var(--surface-2); border-color: var(--c); }
	.cell.dim { opacity: 0.18; }
	.cell.hit { border-color: var(--accent); background: var(--surface-2); }
	.cell.best { outline: 2px solid var(--accent); outline-offset: 1px; transform: scale(1.08); position: relative; z-index: 1; }
	small { font-size: 0.6rem; color: var(--muted); overflow: hidden; max-width: 100%; white-space: nowrap; }
</style>
