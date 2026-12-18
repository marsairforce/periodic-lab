<script lang="ts">
	type Collection = {
		name: string; db_rows: number; dirty: boolean;
		last_export: string | null; last_reload: string | null;
		overlay_file: string | null; overlay_exists: boolean;
	};
	type Report = {
		name: string; file_rows: number; db_rows: number; inserted: number;
		updated: number; unchanged: number; would_prune: number; pending: boolean; notes: string[];
	};
	let collections = $state<Collection[]>([]);
	let preview = $state<Report[] | null>(null);
	let message = $state('');
	let busy = $state(false);
	let term = $state(''); let category = $state(''); let definition = $state('');

	async function load() {
		const r = await fetch('/api/settings/collections');
		if (r.ok) collections = await r.json();
	}
	$effect(() => { load(); });

	async function post(path: string, body: unknown) {
		busy = true; message = '';
		try {
			const r = await fetch(path, {
				method: 'POST', headers: { 'content-type': 'application/json' },
				body: JSON.stringify(body)
			});
			const data = await r.json().catch(() => null);
			if (!r.ok) throw new Error(typeof data === 'string' ? data : r.statusText);
			return data;
		} catch (e) {
			message = `Error: ${e instanceof Error ? e.message : e}`;
			return null;
		} finally { busy = false; }
	}
	async function doPreview() {
		preview = await post('/api/settings/reload/preview', {});
	}
	async function doReload() {
		const r = await post('/api/settings/reload', {});
		if (r) { preview = r; message = 'Seed data reloaded (merged).'; await load(); }
	}
	async function doReset() {
		if (!confirm('Reset to seed data? This wipes the database tables and reseeds from files + overlays. Unexported edits are lost.')) return;
		const r = await post('/api/settings/reset', { confirm: true });
		if (r) { preview = r; message = 'Database reset to seed data.'; await load(); }
	}
	async function doExport(mode: 'overlay' | 'seed') {
		const r = await post('/api/settings/export', { mode });
		if (r) { message = `Exported (${mode}): ${(r as string[]).join('; ')}`; await load(); }
	}
	async function addTerm() {
		const r = await post('/api/settings/glossary', { term, category, definition });
		if (r) { message = `Glossary term added: ${term}. Export to persist it to files.`; term = category = definition = ''; await load(); }
	}
</script>

<svelte:head><title>Settings · Periodic Lab</title></svelte:head>

<h1>Settings — data import / export</h1>
<p class="lede">
	The database is the working store; files under <code>data/</code> are import/export
	artifacts moved deliberately. Boot seeds only on first run. Reload pulls files in
	(with a preview), Export writes your edits back out — as a private
	<code>*-user.csv</code> overlay, or into the seed files themselves.
</p>

{#if message}<p class="msg" role="status">{message}</p>{/if}

<div class="actions">
	<button disabled={busy} onclick={doPreview}>Preview reload diff</button>
	<button disabled={busy} onclick={doReload}>Reload seed data</button>
	<button disabled={busy} onclick={() => doExport('overlay')}>Export to overlay (-user.csv)</button>
	<button disabled={busy} onclick={() => doExport('seed')}>Export to seed files</button>
	<button class="danger" disabled={busy} onclick={doReset}>Reset to seed data…</button>
</div>

<table>
	<thead><tr><th>Collection</th><th>Rows</th><th>State</th><th>Overlay</th><th>Last reload</th><th>Last export</th></tr></thead>
	<tbody>
		{#each collections as c (c.name)}
			<tr>
				<td>{c.name}</td><td>{c.db_rows}</td>
				<td>{#if c.dirty}<span class="dirty">● unexported edits</span>{:else}<span class="clean">clean</span>{/if}</td>
				<td>{c.overlay_file ? (c.overlay_exists ? c.overlay_file : `${c.overlay_file} (none yet)`) : '—'}</td>
				<td>{c.last_reload ?? '—'}</td><td>{c.last_export ?? '—'}</td>
			</tr>
		{/each}
	</tbody>
</table>

{#if preview}
	<h2>Reload preview / result</h2>
	<table>
		<thead><tr><th>Unit</th><th>File rows</th><th>DB rows</th><th>Insert</th><th>Update</th><th>Unchanged</th><th>Would prune</th><th>Pending</th></tr></thead>
		<tbody>
			{#each preview as r (r.name)}
				<tr><td>{r.name}</td><td>{r.file_rows}</td><td>{r.db_rows}</td><td>{r.inserted}</td>
				<td>{r.updated}</td><td>{r.unchanged}</td><td>{r.would_prune}</td><td>{r.pending ? 'yes' : 'no'}</td></tr>
			{/each}
		</tbody>
	</table>
{/if}

<h2>Add a glossary term</h2>
<p class="lede">Edits land in the database and mark the collection dirty until you export.
	Export to overlay keeps it private; export to seed files makes it shareable.</p>
<div class="form">
	<input bind:value={term} placeholder="Term" aria-label="Term" />
	<input bind:value={category} placeholder="Category" aria-label="Category" />
	<textarea bind:value={definition} placeholder="Definition" aria-label="Definition" rows="5"></textarea>
	<button disabled={busy || !term || !definition} onclick={addTerm}>Add term</button>
</div>

<style>
	.lede { color: var(--muted); max-width: 70ch; }
	.msg { border: 1px solid var(--border); background: var(--surface); padding: 0.6rem 0.9rem; border-radius: 8px; }
	.actions { display: flex; flex-wrap: wrap; gap: 0.5rem; margin: 1rem 0; }
	button { background: var(--surface-2); color: var(--text); border: 1px solid var(--border);
		border-radius: 6px; padding: 0.45rem 0.8rem; cursor: pointer; }
	button:hover:not(:disabled) { border-color: var(--accent); }
	button.danger { border-color: var(--electron); }
	table { border-collapse: collapse; width: 100%; margin: 0.5rem 0 1.5rem; }
	th, td { text-align: left; padding: 0.4rem 0.6rem; border-bottom: 1px solid var(--border); }
	th { color: var(--muted); font-weight: 600; }
	.dirty { color: var(--electron); }
	.clean { color: var(--tag); }
	.form { display: flex; flex-wrap: wrap; gap: 0.5rem; }
	input, textarea { background: var(--surface); color: var(--text); border: 1px solid var(--border);
		border-radius: 6px; padding: 0.45rem 0.6rem; font: inherit; }
	textarea { flex-basis: 100%; resize: vertical; line-height: 1.45; }
</style>
