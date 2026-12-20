<script lang="ts">
	import '../app.css';
	import favicon from '#lib/assets/favicon.svg';
	import { page } from '$app/state';
	import { theme, initTheme, toggleTheme, applyServerTheme } from '#lib/theme.svelte.ts';
	import { auth, currentUser, isAdmin, isJanus, isNoAccess, loadMe, refreshMe } from '#lib/auth.svelte.ts';
	import UserChip from '#lib/UserChip.svelte';
	import { onMount } from 'svelte';
	import type { LayoutProps } from './$types';

	let { children }: LayoutProps = $props();
	$effect(initTheme);
	// Server theme: when /api/me answers with a signed-in Janus
	// user, apply their stored theme so the choice follows them
	// across devices (applyServerTheme is once-per-load and
	// caches to localStorage). Standalone/anonymous keep the
	// localStorage theme app.html already painted.
	$effect(() => {
		if (auth.me?.mode === 'janus' && auth.me.user) applyServerTheme(auth.me.theme);
	});
	onMount(() => {
		loadMe();
		// Back-channel logout deletes the local session when the
		// central Janus session ends, but this tab would keep
		// showing the signed-in chip until it asks again. Ask
		// when the tab regains focus / becomes visible
		// (refreshMe throttles and no-ops outside Janus mode).
		const onFocus = () => void refreshMe();
		const onVisibility = () => {
			if (document.visibilityState === 'visible') void refreshMe();
		};
		window.addEventListener('focus', onFocus);
		document.addEventListener('visibilitychange', onVisibility);
		return () => {
			window.removeEventListener('focus', onFocus);
			document.removeEventListener('visibilitychange', onVisibility);
		};
	});

	const links = [
		{ href: '/', label: 'Periodic Table', match: (p: string) => p === '/' || p.startsWith('/element') },
		{ href: '/molecules', label: 'Molecules', match: (p: string) => p.startsWith('/molecules') && !p.startsWith('/molecules/draw') },
		{ href: '/materials', label: 'Materials', match: (p: string) => p.startsWith('/materials') },
		{ href: '/calculator', label: 'Molar Mass', match: (p: string) => p.startsWith('/calculator') },
		{ href: '/glossary', label: 'Glossary', match: (p: string) => p.startsWith('/glossary') },
		{ href: '/molecules/draw', label: 'SMILES Sketch', match: (p: string) => p.startsWith('/molecules/draw') },
		{ href: '/settings', label: 'Settings', match: (p: string) => p.startsWith('/settings') }
	];
	// Janus mode: Settings is admin-only, so the nav link hides
	// for anonymous/read/edit users (the API rule is the real
	// gate, not the hidden link). Standalone: always shown.
	// Until /api/me answers the mode is unknown, so Settings
	// stays hidden rather than flashing for anonymous visitors.
	const visibleLinks = $derived(
		links.filter(
			(l) => l.href !== '/settings' || (auth.loaded && (!isJanus() || isAdmin()))
		)
	);
</script>

<svelte:head>
	<link rel="icon" href={favicon} type="image/svg+xml" />
	<link rel="alternate icon" href="/favicon.ico" sizes="64x64" />
</svelte:head>

<header>
	<a class="brand" href="/">⚛ Periodic Lab</a>
	<nav aria-label="Main">
		{#each visibleLinks as l}
			<a href={l.href} class:active={l.match(page.url.pathname)} aria-current={l.match(page.url.pathname) ? 'page' : undefined}>{l.label}</a>
		{/each}
	</nav>
	<button onclick={toggleTheme} aria-label="Toggle light/dark theme">{theme.value === 'dark' ? '☀ Light' : '☾ Dark'}</button>
	<UserChip />
</header>
<main>
	{#if isNoAccess() && page.url.pathname !== '/settings'}
		<!-- Signed in but not granted Periodic Lab: say so on the
		     public pages too (they keep working), instead of the
		     user silently looking like a granted reader. Settings
		     shows the full NoAccess panel, so no banner there. -->
		<p class="no-access-banner" role="status">
			Signed in as <strong>{currentUser()?.username}</strong> — you have not been
			granted access to {auth.me?.app_name || 'Periodic Lab'} yet. The public
			reference pages work; Settings opens once an administrator grants your account
			the <code>login</code> role (and <code>admin</code> for Settings) in
			{#if auth.me?.issuer_url}<a href={auth.me.issuer_url}>Janus</a>{:else}Janus{/if}.
		</p>
	{/if}
	{@render children()}
</main>

<style>
	header { display: flex; align-items: center; gap: 1.5rem; padding: 0.6rem 1.25rem;
		border-bottom: 1px solid var(--border); background: var(--surface); position: sticky; top: 0; z-index: 10; }
	.brand { color: var(--text); font-weight: 700; text-decoration: none; font-size: 1.1rem; }
	nav { display: flex; gap: 0.25rem; flex: 1; }
	nav a { color: var(--muted); text-decoration: none; padding: 0.4rem 0.8rem; border-radius: 6px; font-size: 0.95rem; }
	nav a:hover { color: var(--text); background: var(--surface-2); }
	nav a.active { color: var(--text); background: var(--surface-2); box-shadow: inset 0 -2px 0 var(--accent); }
	button { background: var(--surface-2); color: var(--text); border: 1px solid var(--border);
		border-radius: 6px; padding: 0.3rem 0.7rem; cursor: pointer; }
	button:hover { border-color: var(--accent); }
	main { padding: 1.25rem; max-width: 1240px; margin: 0 auto; }
	.no-access-banner { border: 1px solid var(--accent); background: var(--surface);
		border-radius: 10px; padding: 0.7rem 1rem; margin: 0 0 1.25rem; }
	@media (max-width: 640px) { header { flex-wrap: wrap; gap: 0.5rem; } nav { order: 3; flex-basis: 100%; } }
</style>
