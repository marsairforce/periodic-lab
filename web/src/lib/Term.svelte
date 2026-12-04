<script lang="ts">
	import type { Snippet } from 'svelte';
	let { id, children }: { id: string; children: Snippet } = $props();
</script>

<a class="term" href="/glossary#{id}" title="What's this? See the glossary">{@render children()}</a>

<style>
	.term { color: inherit; text-decoration: underline dotted var(--muted); text-underline-offset: 3px; cursor: help; }
	.term:hover { color: var(--accent); text-decoration-color: var(--accent); }
</style>
