<script lang="ts">
	// Janus mode: Settings is admin-only (backend enforces it;
	// this only avoids firing admin fetches that would 401/403
	// and shows a plain wall instead of broken panels).
	// Standalone: the local user is admin, page as before.
	import { auth, csrfHeader, ensureAuth, isAdmin, isJanus } from '#lib/auth.svelte.ts';
	let authReady = $state(false);
	$effect(() => {
		ensureAuth().then(() => (authReady = true));
	});
	const allowed = $derived(authReady && isAdmin());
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
	$effect(() => { if (allowed) load(); });

	async function post(path: string, body: unknown) {
		busy = true; message = '';
		try {
			const r = await fetch(path, {
				method: 'POST', headers: { 'content-type': 'application/json', ...csrfHeader() },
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

	// ---- backend migration wizard ----
	// Move Periodic Lab's data to a different database (typically
	// SQLite -> your own PostgreSQL). The wizard tests and
	// migrates, then shows the DATABASE_URL to put in the
	// environment; Periodic Lab never writes .env itself (in
	// Kubernetes that value is a Helm secret). Seed and
	// *-user.csv overlay files are untouched, and Reload seed
	// data keeps working after the switch.
	type BackendStatus = { current: { backend: string; display: string }; maintenance: boolean };
	type BackendResult = {
		ok: boolean; counts: { table: string; rows: number }[]; target: string;
		env_assignment: string; env_assignment_masked: string; warnings: string[];
	};
	let backendStatus = $state<BackendStatus | null>(null);
	let backendBusy = $state('');
	let backendError = $state('');
	let backendTestResult = $state('');
	let backendResult = $state<BackendResult | null>(null);
	let backendReveal = $state(false);
	let backendCopied = $state(false);
	let backendForm = $state({
		kind: 'postgres' as 'postgres' | 'sqlite',
		host: 'host.docker.internal',
		port: 5432,
		database: 'app_dev',
		// Dedicated schema inside the database, for shared-database
		// deployments (one schema per app, owned by its app user).
		schema: 'periodic_lab',
		username: 'periodic_lab',
		password: '',
		sqlite_path: '/app/db/periodic-lab.db'
	});
	let backendWipe = $state(false);
	let backendConfirm = $state('');

	async function refreshBackendStatus() {
		try {
			const r = await fetch('/api/settings/backend');
			backendStatus = r.ok ? await r.json() : null;
		} catch {
			backendStatus = null;
		}
	}
	$effect(() => { if (allowed) refreshBackendStatus(); });

	// Wizard errors come back as { error: "categorized message" }.
	async function backendPost(path: string, body: unknown) {
		const r = await fetch(path, {
			method: 'POST', headers: { 'content-type': 'application/json', ...csrfHeader() },
			body: JSON.stringify(body)
		});
		const data = await r.json().catch(() => null);
		if (!r.ok) throw new Error(data?.error ?? r.statusText);
		return data;
	}

	async function backendTestConnect() {
		backendError = ''; backendTestResult = ''; backendResult = null;
		backendBusy = 'test';
		try {
			const r = await backendPost('/api/settings/backend/test', {
				target: { ...backendForm, port: Number(backendForm.port) }
			});
			backendTestResult = `Connection OK: ${r.target}`;
		} catch (e) {
			backendError = e instanceof Error ? e.message : String(e);
		} finally {
			backendBusy = '';
		}
	}

	async function backendRunMigrate() {
		backendError = ''; backendTestResult = ''; backendResult = null;
		backendReveal = false; backendCopied = false;
		backendBusy = 'migrate';
		try {
			backendResult = await backendPost('/api/settings/backend/migrate', {
				target: { ...backendForm, port: Number(backendForm.port) },
				wipe: backendWipe,
				confirm: backendConfirm
			});
			// Target credentials have done their job; don't keep
			// them sitting in the form.
			backendForm.password = '';
			backendConfirm = '';
			await refreshBackendStatus();
			await load();
		} catch (e) {
			backendError = e instanceof Error ? e.message : String(e);
		} finally {
			backendBusy = '';
		}
	}

	async function backendCopyEnv() {
		if (!backendResult) return;
		await navigator.clipboard.writeText(backendResult.env_assignment);
		backendCopied = true;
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

{#if authReady && isJanus() && !isAdmin()}
	<p class="msg" role="status">
		Admin role required: Settings (reload, reset, export, glossary edits, database
		backend) is admin-only in Janus mode.
		{#if !auth.me?.user}<a href="/auth/login">Log in</a> with an admin account to continue.{/if}
	</p>
{/if}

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

<h2>Database backend</h2>
<p class="lede">
	Move Periodic Lab's data to a different database — typically from the SQLite starting point to
	your own PostgreSQL. The wizard tests and migrates, then tells you what to update; Periodic Lab
	never writes <code>.env</code> (in Kubernetes that value is a Helm secret). Seed and
	<code>*-user.csv</code> overlay files are untouched, and Reload seed data keeps
	working after the switch. CLI twin: <code>periodic-lab test-db / migrate-db</code>.
</p>
{#if backendStatus}
	<p>
		<strong>Current backend:</strong> <code>{backendStatus.current.display}</code>
		{#if backendStatus.maintenance}<span class="dirty">maintenance mode</span>{/if}
	</p>
{/if}
{#if backendError}<p class="msg" role="alert">Error: {backendError}</p>{/if}
{#if backendTestResult}<p class="msg" role="status">{backendTestResult}</p>{/if}
<form
	class="form"
	onsubmit={(e) => {
		e.preventDefault();
		backendRunMigrate();
	}}
>
	<label>
		Database type
		<select bind:value={backendForm.kind}>
			<option value="postgres">PostgreSQL (your own server)</option>
			<option value="sqlite">SQLite file</option>
		</select>
	</label>
	{#if backendForm.kind === 'postgres'}
		<label>Host <input bind:value={backendForm.host} autocomplete="off" /></label>
		<label>Port <input type="number" bind:value={backendForm.port} /></label>
		<label>Database name <input bind:value={backendForm.database} autocomplete="off" /></label>
		<label>
			Schema (inside the database; blank = public)
			<input bind:value={backendForm.schema} autocomplete="off" />
		</label>
		<label>Username <input bind:value={backendForm.username} autocomplete="off" /></label>
		<label>
			Password
			<input type="password" bind:value={backendForm.password} autocomplete="new-password" />
		</label>
		<p class="lede wide">
			From inside Docker, <code>host.docker.internal</code> reaches PostgreSQL
			running on the host. The database and user must already exist. Least privilege: have a
			Postgres admin pre-create the schema owned by the app user
			(<code>CREATE SCHEMA periodic_lab AUTHORIZATION periodic_lab;</code>) — then the app
			user needs only CONNECT on the database plus ownership of its schema, nothing more,
			and Periodic Lab only ever touches tables inside it, safe in a shared database. (If
			the schema is missing, Migrate can create it only when the app user also has CREATE
			on the database.)
		</p>
	{:else}
		<label class="wide">
			SQLite file path (inside the container / on the server)
			<input bind:value={backendForm.sqlite_path} autocomplete="off" />
		</label>
	{/if}
	<label class="wide">
		<span>
			<input type="checkbox" bind:checked={backendWipe} style="width:auto" />
			Wipe the target first if it is non-empty (destroys its data)
		</span>
	</label>
	{#if backendWipe}
		<label>
			Type WIPE to confirm
			<input bind:value={backendConfirm} autocomplete="off" placeholder="WIPE" />
		</label>
	{/if}
	<div class="wide actions">
		<button type="button" disabled={backendBusy !== ''} onclick={backendTestConnect}>
			{backendBusy === 'test' ? 'Testing…' : 'Test connect'}
		</button>
		<button
			class="danger"
			type="submit"
			disabled={backendBusy !== '' || (backendWipe && backendConfirm.trim() !== 'WIPE')}
		>
			{backendBusy === 'migrate' ? 'Migrating… (writes paused)' : 'Migrate'}
		</button>
	</div>
	<p class="lede wide">
		Migration pauses writes (maintenance mode, 503) while it copies, verifies row counts, and
		leaves the old database untouched as a fallback. A non-empty target is refused unless you
		confirm the wipe above.
	</p>
</form>
{#if backendResult}
	<h3>Database migration complete</h3>
	<p>Copied to <code>{backendResult.target}</code>:</p>
	<table>
		<thead><tr><th>Table</th><th>Rows</th></tr></thead>
		<tbody>
			{#each backendResult.counts as c (c.table)}
				<tr><td><code>{c.table}</code></td><td>{c.rows}</td></tr>
			{/each}
		</tbody>
	</table>
	<p>Please update your environment to:</p>
	<pre class="secret">{backendReveal
			? backendResult.env_assignment
			: backendResult.env_assignment_masked}</pre>
	<div class="actions">
		<button type="button" onclick={() => (backendReveal = !backendReveal)}>
			{backendReveal ? 'Hide' : 'Reveal'}
		</button>
		<button type="button" onclick={backendCopyEnv}>
			{backendCopied ? 'Copied ✓' : 'Copy'}
		</button>
	</div>
	<ul class="lede">
		{#each backendResult.warnings as w (w)}
			<li>{w}</li>
		{/each}
	</ul>
{/if}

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
	.form { display: flex; flex-wrap: wrap; gap: 0.5rem; align-items: end; }
	.form label { display: flex; flex-direction: column; gap: 0.25rem; }
	.form .wide { flex-basis: 100%; }
	input, textarea, select { background: var(--surface); color: var(--text); border: 1px solid var(--border);
		border-radius: 6px; padding: 0.45rem 0.6rem; font: inherit; }
	.secret { border: 1px solid var(--border); background: var(--surface); padding: 0.6rem 0.9rem;
		border-radius: 8px; overflow-x: auto; }
	textarea { flex-basis: 100%; resize: vertical; line-height: 1.45; }
</style>
