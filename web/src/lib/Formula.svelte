<script lang="ts">
	let { formula }: { formula: string } = $props();
	// "C2H6O" -> [["C",""],["H","6"],...]; digits become subscripts
	const parts = $derived([...formula.matchAll(/([A-Z][a-z]?|[()+\-]|\d+)/g)].map((m) => m[0]));
</script>

{#each parts as p}{#if /^\d+$/.test(p)}<sub>{p}</sub>{:else}{p}{/if}{/each}
