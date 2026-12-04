<script lang="ts">
	import { goto } from '$app/navigation';
	import { rank, bestMatch } from '#lib/elementSearch.ts';
	import { onMount, onDestroy } from 'svelte';
	let { data } = $props();

	let labels = $state(true);
	let hov: { group: number | null; period: number } | null = $state(null);
	onMount(() => {
		labels = localStorage.getItem('table-labels') !== 'off';
	});
	function toggleLabels() {
		localStorage.setItem('table-labels', labels ? 'on' : 'off');
	}

	let q = $state('');
	let input: HTMLInputElement;
	const searching = $derived(q.trim().length > 0);
	const hits = $derived(searching ? data.elements.filter((e) => rank(e, q) > 0) : []);
	const best = $derived(bestMatch(data.elements, q));

	// ---- discovery timeline: elements discovered after the slider year are greyed out ----
	const START = 1650; // slider minimum: only the elements known since antiquity
	const known = (e: (typeof data.elements)[number]) =>
		e.year_discovered === 'Ancient' || e.year_discovered == null ? START : parseInt(e.year_discovered) || START;
	const LATEST = $derived(Math.max(...data.elements.map(known)));
	let yearPick = $state<number | null>(null); // null = follow the latest year
	const year = $derived(yearPick ?? LATEST);
	const isKnown = (e: (typeof data.elements)[number]) => known(e) <= year;
	const knownCount = $derived(data.elements.filter(isKnown).length);
	const newThisYear = $derived(year > START ? data.elements.filter((e) => known(e) === year).map((e) => e.name) : []);
	let playing = $state(false);
	let timer: ReturnType<typeof setInterval> | undefined;
	function stop() {
		clearInterval(timer);
		playing = false;
	}
	function play() {
		if (playing) return stop();
		if (year >= LATEST) yearPick = START;
		playing = true;
		timer = setInterval(() => {
			const next = year + 1;
			if (next >= LATEST) {
				yearPick = null;
				stop();
			} else yearPick = next;
		}, 30);
	}
	onDestroy(() => clearInterval(timer));

	// f-block rows rendered below the main table (rows 9 & 10)
	function pos(e: (typeof data.elements)[number]) {
		if (e.group_num) return { row: e.period, col: e.group_num };
		const lanthanide = e.atomic_number <= 71; // La-Lu is 57-71, Ac-Lr is 89-103
		return { row: lanthanide ? 9 : 10, col: 3 + (e.atomic_number - (lanthanide ? 57 : 89)) };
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
	<label class="toggle"><input type="checkbox" bind:checked={labels} onchange={toggleLabels} /> Group / period</label>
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

<div class="timeline">
	<button class="play" onclick={play} aria-label={playing ? 'Pause' : 'Play the timeline'}>{playing ? '❚❚' : '▶'}</button>
	<input
		type="range"
		min={START}
		max={LATEST}
		step="1"
		value={year}
		oninput={(ev) => {
			stop();
			const v = +ev.currentTarget.value;
			yearPick = v >= LATEST ? null : v;
		}}
		aria-label="Show elements discovered by this year"
	/>
	<span class="yr">{year <= START ? 'Antiquity' : year}</span>
	<span class="tl-status">
		{knownCount} of {data.elements.length} known{#if newThisYear.length}{' · new: ' + newThisYear.join(', ')}{/if}
	</span>
</div>

<div class="table" class:labels>
	{#if labels}
		{#each Array(18) as _, i}
			<span class="hdr" class:on={hov?.group === i + 1} style="grid-row:1;grid-column:{i + 2}">{i + 1}</span>
		{/each}
		{#each Array(7) as _, i}
			<span class="hdr side" class:on={hov?.period === i + 1} style="grid-row:{i + 2};grid-column:1">{i + 1}</span>
		{/each}
		<span class="hdr tag" style="grid-row:10;grid-column:1 / 3">La–Lu</span>
		<span class="hdr tag" style="grid-row:11;grid-column:1 / 3">Ac–Lr</span>
	{/if}
	{#each data.elements as e}
		{@const p = pos(e)}
		{@const r = rank(e, q)}
		<a
			class="cell"
			class:dim={searching && r === 0}
			class:hit={searching && r > 0}
			class:best={best?.symbol === e.symbol}
			class:unknown={!isKnown(e)}
			href="/element/{e.symbol}"
			style="grid-row:{p.row + 1};grid-column:{p.col + 1};--c:#{e.cpk_hex ?? 'ccc'}"
			onmouseenter={() => (hov = { group: e.group_num ?? null, period: e.period })}
			onmouseleave={() => (hov = null)}
			onfocus={() => (hov = { group: e.group_num ?? null, period: e.period })}
			onblur={() => (hov = null)}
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

	.timeline { display: flex; align-items: center; gap: 0.8rem; margin: 0 0 0.9rem; flex-wrap: wrap; }
	.timeline input[type='range'] { flex: 1 1 260px; max-width: 560px; accent-color: var(--accent); }
	.play { width: 2rem; height: 2rem; border-radius: 999px; border: 1px solid var(--border); background: var(--surface); color: var(--text); cursor: pointer; font-size: 0.8rem; }
	.play:hover { border-color: var(--accent); }
	.yr { font-weight: 700; min-width: 5.2ch; font-variant-numeric: tabular-nums; }
	.tl-status { color: var(--muted); font-size: 0.9rem; }
	.table { display: grid; grid-template-columns: 0 repeat(18, 1fr); grid-template-rows: 0 repeat(10, auto); gap: 4px; }
	.table.labels { grid-template-columns: 1.4rem repeat(18, 1fr); grid-template-rows: 1rem repeat(10, auto); }
	.hdr { font-size: 0.7rem; color: var(--muted); opacity: 0.6; display: flex; align-items: center; justify-content: center;
		transition: color 0.12s, opacity 0.12s; user-select: none; }
	.hdr.on { color: var(--accent); opacity: 1; font-weight: 600; }
	.hdr.tag { justify-content: flex-end; padding-right: 0.5rem; font-size: 0.65rem; opacity: 0.5; }
	.toggle { color: var(--muted); font-size: 0.85rem; display: inline-flex; align-items: center; gap: 0.35rem; cursor: pointer; }
	.toggle input { width: auto; max-width: none; padding: 0; margin: 0; accent-color: var(--accent); }
	@media (max-width: 760px) {
		.table.labels { grid-template-columns: 0 repeat(18, 1fr); grid-template-rows: 0 repeat(10, auto); }
		.hdr, .toggle { display: none; }
	}
	.cell { display: flex; flex-direction: column; align-items: center; padding: 4px 2px; text-decoration: none;
		color: var(--text); background: var(--surface); border: 1px solid var(--border);
		border-top: 3px solid var(--c); border-radius: 4px; transition: opacity 0.12s, transform 0.12s; }
	.cell:hover { background: var(--surface-2); border-color: var(--c); }
	.cell.unknown { --c: var(--border) !important; background: transparent; color: var(--muted); border-color: var(--border); }
	.cell.unknown strong { color: var(--muted); font-weight: 500; }
	.cell.dim { opacity: 0.18; }
	.cell.hit { border-color: var(--accent); background: var(--surface-2); }
	.cell.best { outline: 2px solid var(--accent); outline-offset: 1px; transform: scale(1.08); position: relative; z-index: 1; }
	small { font-size: 0.6rem; color: var(--muted); overflow: hidden; max-width: 100%; white-space: nowrap; }
</style>
