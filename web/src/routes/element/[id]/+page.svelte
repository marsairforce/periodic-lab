<svelte:head><title>Element · Periodic Lab</title></svelte:head>

<script lang="ts">
	import { goto } from '$app/navigation';
	import Bohr from '#lib/Bohr.svelte';
	import Crystal from '#lib/Crystal.svelte';
	import OrbitalDiagram from '#lib/OrbitalDiagram.svelte';
	import Orbital3D from '#lib/Orbital3D.svelte';
	import Spectrum from '#lib/Spectrum.svelte';
	import SpectrumPlot from '#lib/SpectrumPlot.svelte';
	import Formula from '#lib/Formula.svelte';
	import Term from '#lib/Term.svelte';
	import { fmtAbundance } from '#lib/abundance.ts';
	import MoleConverter from '#lib/MoleConverter.svelte';
	let { data } = $props();
	const e = $derived(data.element);
	const color = $derived(`#${e.cpk_hex ?? '8b98a9'}`);

	type Tab = 'overview' | 'orbitals' | 'spectrum' | 'isotopes' | 'crystal' | 'compounds';
	let tab = $state<Tab>('overview');
	let picked = $state(0);
	let specAxis = $state<'wavelength' | 'frequency'>('wavelength');
	let showAllMaterials = $state(false);
	let showAllMolecules = $state(false);
	const LIMIT = 12;
	// show decay modes above 0.1%; rarer branches (e.g. cluster decay) stay in the tooltip
	function mainModes(decay: string | null) {
		if (!decay) return '';
		const parts = decay.split('; ');
		const main = parts.filter((p) => {
			const m = p.match(/([\d.]+(?:e-?\d+)?)%$/);
			return !m || parseFloat(m[1]) >= 0.1;
		});
		return main.join('; ') + (main.length < parts.length ? ` (+${parts.length - main.length} rare)` : '');
	}
	const paragraphs = $derived((e.summary ?? '').split(/\n{2,}/).filter(Boolean));
	// a different element may have fewer polymorphs; reset the selection when navigating
	$effect(() => { e.atomic_number; picked = 0; showAllMaterials = false; showAllMolecules = false; });

	function onkey(ev: KeyboardEvent) {
		const t = ev.target as HTMLElement;
		if (ev.altKey || ev.ctrlKey || ev.metaKey || /^(INPUT|SELECT|TEXTAREA)$/.test(t.tagName)) return;
		if (ev.key === 'ArrowLeft' && data.prev) goto(`/element/${data.prev.symbol}`);
		if (ev.key === 'ArrowRight' && data.next) goto(`/element/${data.next.symbol}`);
	}
	const crystal = $derived(data.crystals[picked] ?? data.crystals[0]);

	const n = (v: number | null, unit = '') => (v == null ? '—' : `${v}${unit ? ' ' + unit : ''}`);
	const glossed: Record<string, string> = { 'Atomic mass': 'atomic-mass', Electronegativity: 'electronegativity', 'Atomic radius': 'atomic-radius', 'Ionization energy': 'ionization-energy', 'Electron affinity': 'electron-affinity' };
	const stats = $derived([
		['Atomic mass', n(e.atomic_mass, 'u')],
		['Density', n(e.density, 'g/cm³')],
		['Melting point', n(e.melting_point, 'K')],
		['Boiling point', n(e.boiling_point, 'K')],
		['Electronegativity', n(e.electronegativity)],
		['Atomic radius', n(e.atomic_radius, 'pm')],
		['Ionization energy', n(e.ionization_energy, 'eV')],
		['Electron affinity', n(e.electron_affinity, 'eV')]
	]);
	const tabs: [Tab, string][] = [['overview', 'Overview'], ['orbitals', 'Orbitals'], ['spectrum', 'Spectrum'], ['isotopes', 'Isotopes'], ['crystal', 'Crystal'], ['compounds', 'Compounds']];
</script>

<svelte:window onkeydown={onkey} />

<div class="nav">
	{#if data.prev}
		<a class="step" href="/element/{data.prev.symbol}" rel="prev" title="Previous (←)">← {data.prev.symbol} <small>{data.prev.name}</small></a>
	{:else}<span class="step off">←</span>{/if}
	<span class="mid"><a class="back" href="/">Periodic table</a> · <a href="/compare?a={e.symbol}&b={data.next?.symbol ?? data.prev?.symbol ?? 'H'}">Compare {e.symbol} with…</a></span>
	{#if data.next}
		<a class="step" href="/element/{data.next.symbol}" rel="next" title="Next (→)"><small>{data.next.name}</small> {data.next.symbol} →</a>
	{:else}<span class="step off">→</span>{/if}
</div>

<section class="card" style="--c:{color}">
	<div class="tile">
		<span class="z">{e.atomic_number}</span>
		<span class="sym">{e.symbol}</span>
		<span class="mass">{n(e.atomic_mass)}</span>
	</div>
	<div class="head">
		<h1>{e.name}</h1>
		<p class="sub">{e.category ?? 'Unclassified'}</p>
		<div class="chips">
			<span>Period {e.period}</span>
			<span>Group {e.group_num ?? 'f-block'}</span>
			<span>{e.block ?? '?'}-block</span>
			<span>{e.standard_state ?? 'State n/a'}</span>
			{#if e.year_discovered}<span>Discovered {e.year_discovered}</span>{/if}
		</div>
		<code class="config">{e.electron_configuration ?? ''}</code>
	</div>
</section>

<div class="tabs" role="tablist">
	{#each tabs as [id, label]}
		<button role="tab" aria-selected={tab === id} class:active={tab === id} onclick={() => (tab = id)}>
			{label}{#if id === 'crystal' && data.crystals.length}<sup>{data.crystals.length}</sup>{/if}{#if id === 'spectrum' && data.spectrum.length}<sup>{data.spectrum.length}</sup>{/if}{#if id === 'isotopes' && data.isotopes.length}<sup>{data.isotopes.length}</sup>{/if}{#if id === 'compounds' && data.materials.length + data.molecules.length}<sup>{data.materials.length + data.molecules.length}</sup>{/if}
		</button>
	{/each}
</div>

<section class="panel">
	{#if tab === 'overview'}
		<div class="stats">
			{#each stats as [label, value]}
				<div class="stat"><span class="v">{value}</span><span class="l">{#if glossed[label]}<Term id={glossed[label]}>{label}</Term>{:else}{label}{/if}</span></div>
			{/each}
			<div class="stat wide"><span class="v">{e.oxidation_states ?? '—'}</span><span class="l"><Term id="oxidation-state">Oxidation states</Term></span></div>
		</div>
		{#if e.atomic_mass}
			<section class="mole">
				<h2><Term id="molar-mass">Molar mass</Term>: {Number(e.atomic_mass.toPrecision(7))} g/mol</h2>
				<p class="meta">The atomic mass in u is the same number as the mass of one mole of atoms in grams. Type in any box to convert.</p>
				<MoleConverter molarMass={e.atomic_mass} particle="atoms" density={e.density} />
			</section>
		{/if}
		{#if data.abundance.length}
			<section class="abund">
				<h2><Term id="abundance">Abundance</Term></h2>
				<p class="meta">How much of {e.name.toLowerCase()} there is. Bars use a log scale: each step right is ten times more. Rank is out of the elements with data.</p>
				{#each data.abundance as a}
					<div class="arow">
						<span class="al">{a.label}<small>{a.where}</small></span>
						<span class="ab"><span style="width:{a.t * 100}%;background:{color}"></span></span>
						<span class="av"><b>{fmtAbundance(a.value, a.unit)}</b><small>#{a.rank} of {a.of}</small></span>
					</div>
				{/each}
			</section>
		{:else if e.atomic_number > 0}
			<p class="meta abund-none">No abundance data for {e.name}: it has no stable isotopes or is too rare to measure.</p>
		{/if}
		{#if paragraphs.length}
			<section class="about">
				<div class="text">
					<h2>About {e.name}</h2>
					{#each paragraphs as para}<p>{para}</p>{/each}
					<p class="attr">
						Text from <a href={e.summary_source} target="_blank" rel="noreferrer">Wikipedia</a>{#if e.summary_license}{', ' + e.summary_license}{/if}.
					</p>
				</div>
				{#if e.image_url}
					<figure class="photo">
						<img src={e.image_url} alt="Photo of {e.name}" loading="lazy" referrerpolicy="no-referrer" />
						<figcaption>
							{#if e.image_page}<a href={e.image_page} target="_blank" rel="noreferrer">{e.image_credit}</a>{:else}{e.image_credit}{/if}
						</figcaption>
					</figure>
				{/if}
			</section>
		{/if}
	{:else if tab === 'orbitals'}
		<div class="two">
			<figure><Bohr config={e.electron_configuration} z={e.atomic_number} color={color} /><figcaption>Bohr model</figcaption></figure>
			<figure><OrbitalDiagram config={e.electron_configuration} /><figcaption>Orbital filling (Hund's rule)</figcaption></figure>
		</div>
		<h3 class="sub">Orbital shapes in 3D</h3>
		<Orbital3D config={e.electron_configuration} symbol={e.symbol} />
	{:else if tab === 'spectrum'}
		{#if data.spectrum.length}
			<Spectrum lines={data.spectrum} axis={specAxis} />
			<SpectrumPlot lines={data.spectrum} bind:axis={specAxis} />
			<p class="meta">Neutral-atom emission lines, 380–780 nm, strongest {data.spectrum.length}. Source: NIST ASD. Brightness is relative within this element.</p>
		{:else}
			<p class="empty">No visible emission lines on file for {e.name}.</p>
		{/if}
	{:else if tab === 'isotopes'}
		{#if data.isotopes.length}
			{@const max = Math.max(...data.isotopes.map((i) => i.abundance))}
			<table class="iso">
				<thead><tr><th>Isotope</th><th><Term id="mass-number">Mass number</Term></th><th>Atomic mass (u)</th><th>Stability</th><th><Term id="half-life">Half-life</Term></th><th>Decay</th><th colspan="2"><Term id="natural-abundance">Natural abundance</Term></th></tr></thead>
				<tbody>
					{#each data.isotopes as i}
						<tr>
							<td class="nm"><sup>{i.mass_number}</sup>{i.label}{#if i.label !== e.symbol}<small> ({i.label === 'D' ? 'deuterium' : 'tritium'})</small>{/if}</td>
							<td>{i.mass_number}</td>
							<td>{i.atomic_mass.toFixed(6)}</td>
							<td>{#if i.stable === 1}<span class="badge stable">stable</span>{:else if i.stable === 0}<span class="badge radio">radioactive</span>{:else}<span class="muted">–</span>{/if}</td>
							<td class="hl">{i.half_life ?? '–'}</td>
							<td class="dec" title={i.decay ?? ''}>{mainModes(i.decay) || '–'}</td>
							<td class="pct">{i.abundance >= 0.0001 ? (i.abundance * 100).toFixed(i.abundance >= 0.1 ? 2 : 3) : (i.abundance * 100).toPrecision(2)}%</td>
							<td class="bar"><span style="width:{Math.max(1, (i.abundance / max) * 100)}%;background:{color}"></span></td>
						</tr>
					{/each}
				</tbody>
			</table>
			{#if e.atomic_mass}
				{@const tot = data.isotopes.reduce((s, i) => s + i.abundance, 0)}
				{@const avg = data.isotopes.reduce((s, i) => s + i.abundance * i.atomic_mass, 0) / tot}
				<section class="avg">
					<h2>Where {Number(e.atomic_mass.toPrecision(6))} u comes from</h2>
					<p class="meta">The atomic mass on the periodic table is a weighted average: each isotope's mass times its share of natural {e.name.toLowerCase()}, added up.</p>
					<p class="sum">
						{#each data.isotopes as i, k}{k ? ' + ' : ''}<span class="term"><sup>{i.mass_number}</sup>{i.label}: {(i.abundance * 100).toPrecision(i.abundance >= 0.1 ? 4 : 2)}% × {i.atomic_mass.toFixed(4)}</span>{/each}
						<br /><b>= {avg.toFixed(4)} u</b> <span class="muted">(table value {e.atomic_mass})</span>
					</p>
				</section>
			{/if}
			<p class="meta">Naturally occurring isotopes only. Masses and abundances: NIST. Stability, half-life and decay modes: PubChem (NNDC). Bars are scaled to the most abundant isotope.</p>
		{:else}
			<p class="empty">{e.name} has no naturally occurring isotopes (all of its isotopes are synthetic or too short-lived to persist).</p>
		{/if}
	{:else if tab === 'compounds'}
		{#snippet more(total: number, shown: boolean, toggle: () => void)}
			{#if total > LIMIT}<button class="more" onclick={toggle}>{shown ? 'Show fewer' : `Show all ${total}`}</button>{/if}
		{/snippet}
		<h2>Materials containing {e.name} <small>{data.materials.length}</small></h2>
		{#if data.materials.length}
			<div class="cmps">
				{#each showAllMaterials ? data.materials : data.materials.slice(0, LIMIT) as m (m.id)}
					<a class="cmp" href="/materials/{m.id}"><span class="f"><Formula formula={m.formula} /></span><small>{m.name}</small></a>
				{/each}
			</div>
			{@render more(data.materials.length, showAllMaterials, () => (showAllMaterials = !showAllMaterials))}
			<p class="browse"><a href="/materials?element={e.symbol}">Browse these in Materials →</a></p>
		{:else if data.molecules.length === 0 && (e.atomic_number >= 98 || e.symbol === "Fr")}
			<p class="empty">No compounds of {e.name} in the library. {e.name} is made only a few atoms at a time and lasts seconds to days, so almost nothing is known about its chemistry.</p>
		{:else}
			<p class="empty">No materials containing {e.name} in the library yet.</p>
		{/if}
		<h2>Molecules containing {e.name} <small>{data.molecules.length}</small></h2>
		{#if data.molecules.length}
			<div class="cmps">
				{#each showAllMolecules ? data.molecules : data.molecules.slice(0, LIMIT) as m (m.cid)}
					<a class="cmp" href="/molecules/{m.cid}"><span class="f"><Formula formula={m.formula} /></span><small>{m.name}</small></a>
				{/each}
			</div>
			{@render more(data.molecules.length, showAllMolecules, () => (showAllMolecules = !showAllMolecules))}
			<p class="browse"><a href="/molecules?element={e.symbol}">Browse these in Molecules →</a></p>
		{:else if !(data.materials.length === 0 && (e.atomic_number >= 98 || e.symbol === "Fr"))}
			<p class="empty">No molecules containing {e.name} in the library yet.</p>
		{/if}
	{:else if tab === 'crystal'}
		{#if crystal}
			{#if data.crystals.length > 1}
				<select bind:value={picked}>
					{#each data.crystals as c, i}<option value={i}>{c.label} ({c.source ?? '?'})</option>{/each}
				</select>
			{/if}
			<p class="meta">{crystal.label}{crystal.space_group ? ` · ${crystal.space_group}` : ''}{crystal.source ? ` · ${crystal.source}` : ''}</p>
			<Crystal cif={crystal.cif} />
		{:else}
			<p class="empty">No crystal structure on file for {e.name}.</p>
		{/if}
	{/if}
</section>

<style>
	.sub { margin: 1.6rem 0 0.7rem; font-size: 1rem; }
	.iso { border-collapse: collapse; width: 100%; max-width: 980px; }
	.iso th { text-align: left; color: var(--muted); font-weight: 500; font-size: 0.8rem; padding: 0.3rem 0.6rem; border-bottom: 1px solid var(--border); }
	.iso td { padding: 0.4rem 0.6rem; border-bottom: 1px solid var(--border); font-variant-numeric: tabular-nums; }
	.iso .nm { font-weight: 600; } .iso .nm small { color: var(--muted); font-weight: 400; }
	.iso .badge { font-size: 0.72rem; padding: 0.1rem 0.45rem; border-radius: 999px; border: 1px solid var(--border); white-space: nowrap; }
	.iso .badge.stable { color: var(--tag); } .iso .badge.radio { color: var(--electron); }
	.iso .hl { white-space: nowrap; } .iso .dec { min-width: 10rem; font-size: 0.85rem; color: var(--muted); } .iso .muted { color: var(--muted); }
	.iso .pct { text-align: right; white-space: nowrap; width: 5.5rem; }
	.iso .bar { width: 40%; } .iso .bar span { display: block; height: 0.55rem; border-radius: 3px; }
	.nav { display: flex; justify-content: space-between; align-items: center; gap: 1rem; }
	.mid { font-size: 0.9rem; color: var(--muted); }
	.step { display: inline-flex; gap: 0.4rem; align-items: baseline; padding: 0.35rem 0.8rem; text-decoration: none;
		color: var(--text); background: var(--surface); border: 1px solid var(--border); border-radius: 6px; font-weight: 600; }
	.step small { color: var(--muted); font-weight: 400; }
	a.step:hover { border-color: var(--accent); }
	.step.off { color: var(--muted); opacity: 0.35; }
	.card { display: flex; gap: 1.5rem; align-items: center; margin: 0.75rem 0 1rem; padding: 1.25rem;
		background: var(--surface); border: 1px solid var(--border); border-left: 6px solid var(--c); border-radius: 10px; }
	.tile { flex: none; width: 140px; height: 160px; display: flex; flex-direction: column; align-items: center;
		justify-content: center; border: 2px solid var(--c); border-radius: 8px; background: var(--surface-2); }
	.z, .mass { color: var(--muted); font-size: 0.85rem; }
	.sym { font-size: 3.5rem; font-weight: 800; color: var(--c); line-height: 1.1; }
	.sub { color: var(--muted); margin: 0 0 0.75rem; }
	.chips { display: flex; flex-wrap: wrap; gap: 0.4rem; margin-bottom: 0.75rem; }
	.chips span { background: var(--surface-2); border: 1px solid var(--border); border-radius: 999px;
		padding: 0.15rem 0.65rem; font-size: 0.8rem; }
	.config { color: var(--accent); }
	.tabs { display: flex; gap: 0.25rem; border-bottom: 1px solid var(--border); }
	.tabs button { background: none; color: var(--muted); border: none; border-bottom: 2px solid transparent;
		padding: 0.6rem 1rem; cursor: pointer; font-size: 0.95rem; }
	.tabs button:hover { color: var(--text); }
	.tabs button.active { color: var(--text); border-bottom-color: var(--c); }
	.panel { background: var(--surface); border: 1px solid var(--border); border-top: none; border-radius: 0 0 10px 10px; padding: 1.25rem; }
	.abund { margin-top: 1.25rem; }
	.abund h2 { font-size: 1.05rem; margin: 0 0 0.2rem; }
	.arow { display: grid; grid-template-columns: 15rem 1fr 11rem; gap: 0.8rem; align-items: center; padding: 0.3rem 0; border-bottom: 1px solid var(--border); }
	.al small, .av small { display: block; color: var(--muted); font-size: 0.75rem; }
	.ab { height: 0.7rem; background: var(--surface-2); border-radius: 4px; overflow: hidden; }
	.ab span { display: block; height: 100%; border-radius: 4px; }
	.av { text-align: right; font-variant-numeric: tabular-nums; }
	.abund-none { margin-top: 1rem; }
	@media (max-width: 700px) { .arow { grid-template-columns: 1fr; gap: 0.2rem; } .av { text-align: left; } }
	.mole, .avg { margin-top: 1.25rem; padding-top: 0.5rem; }
	.mole h2, .avg h2 { font-size: 1.05rem; margin: 0 0 0.2rem; }
	.sum { line-height: 1.9; font-variant-numeric: tabular-nums; }
	.term { white-space: nowrap; background: var(--surface-2); border-radius: 6px; padding: 0.1rem 0.4rem; }
	.stats { display: grid; grid-template-columns: repeat(auto-fill, minmax(170px, 1fr)); gap: 0.75rem; }
	.stat { display: flex; flex-direction: column; gap: 0.15rem; padding: 0.8rem 1rem; background: var(--surface-2);
		border: 1px solid var(--border); border-radius: 8px; }
	.stat.wide { grid-column: span 2; }
	.stat .v { font-size: 1.35rem; font-weight: 700; }
	.stat .l { color: var(--muted); font-size: 0.75rem; text-transform: uppercase; letter-spacing: 0.04em; }
	.two { display: grid; grid-template-columns: repeat(auto-fit, minmax(260px, 1fr)); gap: 1.5rem; }
	figure { margin: 0; } figcaption { color: var(--muted); font-size: 0.85rem; text-align: center; margin-top: 0.4rem; }
	figure :global(svg) { max-height: 420px; }
	select { background: var(--surface-2); color: var(--text); border: 1px solid var(--border); border-radius: 6px; padding: 0.3rem; }
	.meta, .empty { color: var(--muted); }
	@media (max-width: 640px) { .card { flex-direction: column; align-items: flex-start; } .stat.wide { grid-column: auto; } }
	.about { display: flex; gap: 1.75rem; align-items: flex-start; margin-top: 1.5rem; padding-top: 1.25rem; border-top: 1px solid var(--border); }
	.about .text { flex: 1; min-width: 0; max-width: 75ch; }
	.about p { line-height: 1.6; margin: 0 0 0.8rem; }
	.about .attr { color: var(--muted); font-size: 0.8rem; }
	.photo { flex: none; width: 300px; margin: 0; }
	.photo img { width: 100%; border-radius: 8px; border: 1px solid var(--border); background: var(--surface-2); display: block; }
	.photo figcaption { color: var(--muted); font-size: 0.75rem; margin-top: 0.35rem; line-height: 1.35; }
	.photo figcaption a { color: var(--muted); }
	h2 { font-size: 1.1rem; margin: 1.25rem 0 0.6rem; }
	h2:first-child { margin-top: 0; }
	h2 small { color: var(--muted); font-weight: 400; }
	.cmps { display: flex; flex-wrap: wrap; gap: 0.5rem; }
	.cmp { display: flex; flex-direction: column; gap: 0.1rem; text-decoration: none; color: var(--text); background: var(--surface-2);
		border: 1px solid var(--border); border-radius: 8px; padding: 0.4rem 0.75rem; min-width: 7rem; }
	.cmp:hover { border-color: var(--accent); }
	.cmp .f { color: var(--accent); font-weight: 700; }
	.cmp small { color: var(--muted); }
	.cmp small::first-letter { text-transform: uppercase; }
	.more { margin-top: 0.6rem; background: none; color: var(--accent); border: 1px solid var(--border); border-radius: 6px; padding: 0.2rem 0.7rem; cursor: pointer; }
	.browse { margin: 0.5rem 0 0; font-size: 0.9rem; }
	@media (max-width: 800px) { .about { flex-direction: column; } .photo { width: 100%; max-width: 360px; } }
</style>
