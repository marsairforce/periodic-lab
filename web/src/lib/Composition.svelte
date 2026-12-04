<script lang="ts">
	import type { Element } from './types.ts';
	import MoleConverter from './MoleConverter.svelte';
	import { parseFormula, parseLenient, breakdown, hill, fmt } from './molarMass.ts';

	let { formula, elements, particle = 'molecules' }: { formula: string; elements: Element[]; particle?: string } = $props();
	const cpk = $derived(new Map(elements.map((e) => [e.symbol, `#${e.cpk_hex ?? '8b98a9'}`])));

	const symbols = $derived(new Set(elements.map((e) => e.symbol)));
	const masses = $derived(new Map(elements.filter((e) => e.atomic_mass != null).map((e) => [e.symbol, e.atomic_mass!])));
	const strict = $derived(parseFormula(formula, symbols));
	const counts = $derived(strict ?? parseLenient(formula, symbols));
	const lenient = $derived(!strict && counts != null);
	const calc = $derived(counts ? breakdown(counts, masses) : null);
	const names = $derived(new Map(elements.map((e) => [e.symbol, e.name])));
</script>

{#if calc && counts}
	<p class="big">{Number(calc.total.toFixed(3))} <span>g/mol</span></p>
	{#if lenient}<p class="note">Read as {hill(counts)}.</p>{/if}
	<table>
		<thead><tr><th>Element</th><th>Atoms</th><th>Atomic mass</th><th>Mass in 1 mol</th><th colspan="2">Share of the mass</th></tr></thead>
		<tbody>
			{#each calc.rows as r}
				<tr>
					<td><a href="/element/{r.symbol}"><b>{r.symbol}</b> <small>{names.get(r.symbol)}</small></a></td>
					<td>{r.count}</td>
					<td>{Number(r.mass.toFixed(3))}</td>
					<td>{Number(r.subtotal.toFixed(3))} g</td>
					<td class="pct">{(r.fraction * 100).toFixed(r.fraction < 0.1 ? 2 : 1)}%</td>
					<td class="bar"><span style="width:{r.fraction * 100}%;background:{cpk.get(r.symbol) ?? 'var(--accent)'}"></span></td>
				</tr>
			{/each}
		</tbody>
	</table>
	<h3>Moles, grams and {particle}</h3>
	<MoleConverter molarMass={calc.total} {particle} />
	<p class="src">Atomic masses are the standard values from PubChem. {fmt(calc.total, 6)} g/mol is also the molecular weight in u.</p>
{:else}
	<p class="empty">Couldn't read “{formula}” as a formula. Use element symbols with counts, like H2SO4, Ca(OH)2 or CuSO4·5H2O.</p>
{/if}

<style>
	.big { font-size: 2.2rem; font-weight: 700; margin: 0.2rem 0 0.6rem; }
	.big span { font-size: 1rem; color: var(--muted); font-weight: 400; }
	.note, .src { color: var(--muted); font-size: 0.85rem; }
	table { border-collapse: collapse; width: 100%; max-width: 760px; margin: 0.5rem 0 1rem; }
	th { text-align: left; color: var(--muted); font-weight: 500; font-size: 0.8rem; padding: 0.3rem 0.6rem; border-bottom: 1px solid var(--border); }
	td { padding: 0.4rem 0.6rem; border-bottom: 1px solid var(--border); font-variant-numeric: tabular-nums; }
	td a { text-decoration: none; color: var(--text); }
	td a small { color: var(--muted); }
	.pct { text-align: right; white-space: nowrap; width: 4.5rem; }
	.bar { width: 28%; }
	.bar span { display: block; height: 0.55rem; border-radius: 3px; min-width: 2px; }
	h3 { margin: 1.2rem 0 0.2rem; font-size: 0.95rem; }
	.empty { color: var(--muted); }
</style>
