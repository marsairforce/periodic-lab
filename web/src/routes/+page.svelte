<script lang="ts">
	let { data } = $props();
	// f-block rows rendered below the main table (rows 9 & 10)
	function pos(e: (typeof data.elements)[number]) {
		if (e.group_num) return { row: e.period, col: e.group_num };
		const first = e.atomic_number < 90 ? 57 : 89;
		return { row: e.atomic_number < 90 ? 9 : 10, col: 3 + (e.atomic_number - first) };
	}
</script>

<h1>Periodic Lab</h1>
<div class="table">
	{#each data.elements as e}
		{@const p = pos(e)}
		<a class="cell" href="/element/{e.symbol}" style="grid-row:{p.row};grid-column:{p.col};--c:#{e.cpk_hex ?? 'ccc'}">
			<small>{e.atomic_number}</small>
			<strong>{e.symbol}</strong>
			<small>{e.name}</small>
		</a>
	{/each}
</div>

<style>
	.table { display: grid; grid-template-columns: repeat(18, 1fr); gap: 3px; max-width: 1200px; }
	.cell { display: flex; flex-direction: column; align-items: center; padding: 4px 2px; text-decoration: none;
		color: #111; background: color-mix(in srgb, var(--c) 55%, white); border: 1px solid #0003; border-radius: 4px; }
	.cell:hover { outline: 2px solid #333; }
	small { font-size: 0.6rem; overflow: hidden; max-width: 100%; }
</style>
