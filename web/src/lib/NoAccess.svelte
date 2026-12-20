<script lang="ts">
	// Dedicated no-access state: signed in through Janus, but not
	// granted Periodic Lab yet — no `login` role (backend
	// /api/me has_access=false). This is not a login wall and not
	// an error: the person is authenticated, an administrator
	// simply has not granted them this application in Janus.
	// Public reference pages still work; Settings waits for the
	// grant (and then still needs `admin`). Shown on Settings
	// instead of the generic admin wall; the layout banner
	// carries the same message on public pages.
	import { onMount } from 'svelte';
	import { auth, currentUser, logout } from './auth.svelte';

	let { feature = '' }: { feature?: string } = $props();

	const user = $derived(currentUser());
	const appName = $derived(auth.me?.app_name || 'Periodic Lab');
	const issuer = $derived(auth.me?.issuer_url ?? '');
	const username = $derived(user?.username || user?.display_name || '');

	// "Back to Periodic Lab": when the person arrived here from
	// another Periodic Lab page, browser-back returns them to
	// that page; otherwise (for example straight from the Janus
	// login round-trip) the link falls through to the Periodic
	// Lab home / public reference at `/`.
	let canGoBack = $state(false);
	onMount(() => {
		try {
			const referrer = new URL(document.referrer);
			canGoBack =
				referrer.origin === window.location.origin &&
				referrer.pathname !== window.location.pathname;
		} catch {
			canGoBack = false;
		}
	});
	function goBack(event: MouseEvent) {
		if (canGoBack) {
			event.preventDefault();
			window.history.back();
		}
	}
</script>

<section class="no-access" role="status">
	<p class="back"><a href="/" onclick={goBack}>← Back to {appName}</a></p>
	<h1>You have not been granted access to this application yet</h1>
	<p>
		You're signed in to Janus as <strong>{username}</strong>{#if user?.display_name && user.display_name !== username}
			({user.display_name}){/if}, but your account has not been granted access to
		<strong>{appName}</strong> yet. An administrator must grant you the
		<code>login</code> role for {appName} in Janus before access opens up — there is
		nothing you need to fix, and signing in again won't change it until the grant is
		made (grants take effect at your next login).
	</p>
	{#if feature}
		<p class="muted">
			That includes {feature}: it stays unavailable until an administrator grants your
			account access to {appName} in Janus.
		</p>
	{/if}
	<p class="muted">
		The public reference still works in the meantime — the
		<a href="/">Periodic Table</a>, <a href="/molecules">Molecules</a>,
		<a href="/materials">Materials</a>, <a href="/calculator">Molar Mass</a>,
		<a href="/glossary">Glossary</a> and <a href="/molecules/draw">SMILES Sketch</a>
		need no grant. Settings is the part that waits: it needs the grant first, and the
		<code>admin</code> role on top of it.
	</p>
	<div class="actions">
		{#if issuer}
			<a class="btn primary" href={issuer}>Open Janus</a>
		{/if}
		<button type="button" onclick={logout}>Log out / switch user</button>
	</div>
	<p class="muted small">
		Wrong account? Log out / switch user ends this Janus session and returns you here,
		where you can sign in as someone else.
	</p>
</section>

<style>
	.no-access {
		max-width: 46rem;
		border: 1px solid var(--border);
		background: var(--surface);
		border-radius: 10px;
		padding: 1.25rem 1.5rem;
	}
	.back {
		margin: 0 0 0.75rem;
	}
	.back a {
		color: var(--accent);
	}
	.muted {
		color: var(--muted);
	}
	.actions {
		display: flex;
		gap: 0.6rem;
		flex-wrap: wrap;
		margin: 1rem 0 0.5rem;
	}
	.btn,
	button {
		background: var(--surface-2);
		color: var(--text);
		border: 1px solid var(--border);
		border-radius: 6px;
		padding: 0.45rem 0.8rem;
		cursor: pointer;
		font: inherit;
		text-decoration: none;
	}
	.btn:hover,
	button:hover {
		border-color: var(--accent);
	}
	.btn.primary {
		background: var(--accent);
		border-color: var(--accent);
		color: #fff;
	}
	.small {
		font-size: 0.85rem;
	}
</style>
