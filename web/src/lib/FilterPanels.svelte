<script lang="ts">
	import type { Facets } from '../routes/molecules/+page.ts';
	let {
		facets,
		family,
		tag,
		href
	}: { facets: Facets; family: string; tag: string; href: (over: Record<string, string>) => string } = $props();
</script>

<div class="facets">
	<section class="panel fam" aria-labelledby="fam-h">
		<header><h3 id="fam-h">Family</h3><span class="hint">class · pick one</span></header>
		<div class="chips">
			{#each facets.families as [f, n]}
				<a class="chip fam" class:on={family === f} aria-current={family === f ? 'true' : undefined} href={href({ family: family === f ? '' : f })}>{f} <small>{n}</small></a>
			{/each}
		</div>
	</section>
	<section class="panel tg" aria-labelledby="tag-h">
		<header><h3 id="tag-h">Tags</h3><span class="hint">uses &amp; roles · pick one</span></header>
		<div class="chips">
			{#each facets.tags as [t, n]}
				<a class="chip tag" class:on={tag === t} aria-current={tag === t ? 'true' : undefined} href={href({ tag: tag === t ? '' : t })}>{t} <small>{n}</small></a>
			{/each}
		</div>
	</section>
</div>

<style>
	.facets { display: grid; grid-template-columns: repeat(auto-fit, minmax(380px, 1fr)); gap: 0.75rem; margin-bottom: 0.75rem; }
	.panel { background: var(--surface); border: 1px solid var(--border); border-radius: 10px; padding: 0.6rem 0.8rem 0.75rem;
		border-top: 3px solid var(--accent); margin: 0; }
	.panel.tg { border-top-color: var(--tag); }
	.panel header { display: flex; align-items: baseline; gap: 0.6rem; margin-bottom: 0.5rem; }
	h3 { margin: 0; font-size: 0.8rem; text-transform: uppercase; letter-spacing: 0.06em; color: var(--accent); }
	.tg h3 { color: var(--tag); }
	.hint { color: var(--muted); font-size: 0.78rem; }
	.chips { display: flex; flex-wrap: wrap; gap: 0.35rem; }
</style>
