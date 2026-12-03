<script lang="ts">
	import '../app.css';
	import favicon from '#lib/assets/favicon.svg';
	import type { LayoutProps } from './$types';

	let { children }: LayoutProps = $props();
	let theme = $state<'dark' | 'light'>('dark');

	$effect(() => {
		theme = (document.documentElement.dataset.theme as 'dark' | 'light') || 'dark';
	});
	function toggle() {
		theme = theme === 'dark' ? 'light' : 'dark';
		document.documentElement.dataset.theme = theme;
		localStorage.setItem('theme', theme);
	}
</script>

<svelte:head>
	<link rel="icon" href={favicon} />
</svelte:head>

<header>
	<a class="brand" href="/">⚛ Periodic Lab</a>
	<button onclick={toggle} aria-label="Toggle light/dark theme">{theme === 'dark' ? '☀ Light' : '☾ Dark'}</button>
</header>
<main>{@render children()}</main>

<style>
	header { display: flex; justify-content: space-between; align-items: center; padding: 0.75rem 1.25rem;
		border-bottom: 1px solid var(--border); background: var(--surface); }
	.brand { color: var(--text); font-weight: 700; text-decoration: none; font-size: 1.1rem; }
	button { background: var(--surface-2); color: var(--text); border: 1px solid var(--border);
		border-radius: 6px; padding: 0.3rem 0.7rem; cursor: pointer; }
	button:hover { border-color: var(--accent); }
	main { padding: 1.25rem; max-width: 1240px; margin: 0 auto; }
</style>
