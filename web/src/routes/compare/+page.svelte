<script lang="ts">
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import Bohr from '#lib/Bohr.svelte';
	import type { Element } from '#lib/types.ts';
	let { data } = $props();

	const find = (s: string | null) => data.elements.find((e: Element) => e.symbol.toLowerCase() === (s ?? '').toLowerCase() || String(e.atomic_number) === s) ?? null;
	const a = $derived(find(page.url.searchParams.get('a')) ?? find('Na')!);
	const b = $derived(find(page.url.searchParams.get('b')) ?? find('Cl')!);
	function pick(which: 'a' | 'b', sym: string) {
		const p = new URLSearchParams(page.url.search);
		p.set('a', a.symbol);
		p.set('b', b.symbol);
		p.set(which, sym);
		goto(`/compare?${p}`, { replace: true, reset: false });
	}
	const swap = () => goto(`/compare?a=${b.symbol}&b=${a.symbol}`, { replace: true, reset: false });
	const color = (e: Element) => `#${e.cpk_hex ?? '8b98a9'}`;

	type NumKey = 'atomic_mass' | 'density' | 'melting_point' | 'boiling_point' | 'electronegativity' | 'atomic_radius' | 'ionization_energy' | 'electron_affinity';
	const nums: [NumKey, string, string, string?][] = [
		['atomic_mass', 'Atomic mass', 'u', 'atomic-mass'],
		['density', 'Density', 'g/cm³'],
		['melting_point', 'Melting point', 'K'],
		['boiling_point', 'Boiling point', 'K'],
		['electronegativity', 'Electronegativity', '', 'electronegativity'],
		['atomic_radius', 'Atomic radius', 'pm', 'atomic-radius'],
		['ionization_energy', 'Ionization energy', 'eV', 'ionization-energy'],
		['electron_affinity', 'Electron affinity', 'eV', 'electron-affinity']
	];
	const fmt = (v: number | null) => (v == null ? '—' : Number(v.toPrecision(4)).toString());
	const text: [string, (e: Element) => string][] = [
		['Family', (e) => e.category ?? '—'],
		['Group', (e) => (e.group_num != null ? String(e.group_num) : 'f-block')],
		['Period', (e) => String(e.period)],
		['Block', (e) => (e.block ?? '?') + '-block'],
		['State at room temp.', (e) => e.standard_state ?? '—'],
		['Oxidation states', (e) => e.oxidation_states ?? '—'],
		['Discovered', (e) => e.year_discovered ?? 'ancient / unknown']
	];

	// plain-language takeaways, only for pairs where both values exist
	const notes = $derived.by(() => {
		const out: string[] = [];
		const cmp = (k: NumKey, more: string, unit: string) => {
			const x = a[k], y = b[k];
			if (x == null || y == null || x === y) return;
			const hi = x > y ? a : b, lo = x > y ? b : a;
			out.push(`${hi.name} has the ${more} (${fmt(hi[k])} ${unit} vs ${fmt(lo[k])}).`.replace(' )', ')'));
		};
		cmp('electronegativity', 'stronger pull on shared electrons', '');
		cmp('atomic_radius', 'larger atoms', 'pm');
		cmp('ionization_energy', 'tighter grip on its outer electron', 'eV');
		cmp('density', 'higher density', 'g/cm³');
		cmp('melting_point', 'higher melting point', 'K');
		if (a.group_num != null && a.group_num === b.group_num) out.push(`Both are in group ${a.group_num}, so they have the same number of valence electrons and react alike.`);
		else if (a.period === b.period) out.push(`Both are in period ${a.period}: their outer electrons are in the same shell.`);
		return out;
	});
</script>

<svelte:head><title>Compare {a.name} and {b.name} · Periodic Lab</title></svelte:head>

<h1>Compare elements</h1>
<p class="lede">Pick any two elements to see their properties side by side. Bars are scaled so the larger value fills the row.</p>

<div class="heads">
	{#each [[a, 'a'], [b, 'b']] as [e, w] (w)}
		{@const el = e as Element}
		<section class="card" style="--c:{color(el)}">
			<select value={el.symbol} onchange={(ev) => pick(w as 'a' | 'b', ev.currentTarget.value)} aria-label="Element {w === 'a' ? 'one' : 'two'}">
				{#each data.elements as o}<option value={o.symbol}>{o.atomic_number} · {o.symbol} · {o.name}</option>{/each}
			</select>
			<a class="tile" href="/element/{el.symbol}" title="Open {el.name}">
				<span class="z">{el.atomic_number}</span><span class="sym">{el.symbol}</span><span class="nm">{el.name}</span>
			</a>
			<div class="bohr"><Bohr config={el.electron_configuration} z={el.atomic_number} color={color(el)} /></div>
			<code>{el.electron_configuration ?? ''}</code>
		</section>
	{/each}
	<button class="swap" onclick={swap} aria-label="Swap the two elements" title="Swap">⇄</button>
</div>

{#if notes.length}
	<ul class="notes">{#each notes as n}<li>{n}</li>{/each}</ul>
{/if}

<table>
	<tbody>
		{#each nums as [k, label, unit]}
			{@const x = a[k]}
			{@const y = b[k]}
			{@const max = Math.max(x ?? 0, y ?? 0)}
			<tr>
				<td class="v l" class:win={x != null && y != null && x > y}>{fmt(x)} <small>{x != null ? unit : ''}</small></td>
				<td class="bar l"><span style="width:{x && max ? (x / max) * 100 : 0}%;background:{color(a)}"></span></td>
				<th scope="row">{label}</th>
				<td class="bar r"><span style="width:{y && max ? (y / max) * 100 : 0}%;background:{color(b)}"></span></td>
				<td class="v r" class:win={x != null && y != null && y > x}>{fmt(y)} <small>{y != null ? unit : ''}</small></td>
			</tr>
		{/each}
		{#each text as [label, f]}
			<tr class="t">
				<td class="v l" colspan="2">{f(a)}</td>
				<th scope="row">{label}</th>
				<td class="v r" colspan="2">{f(b)}</td>
			</tr>
		{/each}
	</tbody>
</table>

<style>
	.lede { color: var(--muted); }
	.heads { display: grid; grid-template-columns: 1fr 1fr; gap: 1rem; position: relative; margin: 1rem 0; }
	.card { background: var(--surface); border: 1px solid var(--border); border-top: 5px solid var(--c); border-radius: 10px;
		padding: 0.9rem; display: flex; flex-direction: column; align-items: center; gap: 0.5rem; }
	select { width: 100%; background: var(--surface-2); color: var(--text); border: 1px solid var(--border); border-radius: 6px; padding: 0.4rem 0.5rem; font-size: 0.95rem; }
	.tile { display: flex; flex-direction: column; align-items: center; text-decoration: none; color: var(--text);
		border: 2px solid var(--c); border-radius: 8px; padding: 0.4rem 1.4rem; min-width: 8rem; }
	.z { font-size: 0.8rem; color: var(--muted); }
	.sym { font-size: 2.6rem; font-weight: 700; color: var(--c); line-height: 1; }
	.nm { font-size: 0.95rem; }
	.bohr { width: 150px; }
	code { color: var(--accent); font-size: 0.8rem; text-align: center; }
	.swap { position: absolute; left: 50%; top: 1.2rem; transform: translateX(-50%); background: var(--surface-2); color: var(--text);
		border: 1px solid var(--border); border-radius: 50%; width: 2.2rem; height: 2.2rem; cursor: pointer; font-size: 1.1rem; }
	.swap:hover { border-color: var(--accent); color: var(--accent); }
	.notes { max-width: 70ch; line-height: 1.6; color: var(--text); }
	table { width: 100%; border-collapse: collapse; margin-top: 0.5rem; table-layout: fixed; }
	tr { border-bottom: 1px solid var(--border); }
	th { width: 20%; text-align: center; color: var(--muted); font-weight: 500; font-size: 0.82rem; text-transform: uppercase; letter-spacing: 0.05em; padding: 0.55rem 0.4rem; }
	td { padding: 0.45rem 0.5rem; font-variant-numeric: tabular-nums; }
	.v { width: 14%; font-size: 1rem; }
	.v.l { text-align: right; } .v.r { text-align: left; }
	.v small { color: var(--muted); }
	.win { font-weight: 700; color: var(--accent); }
	.bar { width: 26%; }
	.bar span { display: block; height: 0.65rem; border-radius: 3px; min-width: 2px; }
	.bar.l span { margin-left: auto; }
	.t td { text-transform: capitalize; }
	.t .v { width: 40%; }
	@media (max-width: 640px) { .heads { grid-template-columns: 1fr; } .swap { display: none; } }
</style>
