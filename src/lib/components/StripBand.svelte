<script lang="ts">
	import { app } from "../state.svelte";
	import Thumbnail from "./Thumbnail.svelte";
</script>

<section>
	{#if app.thumbnail}
		<Thumbnail thumbnail={app.thumbnail} />
	{:else}
		<p>Insert a film strip; its preview appears here.</p>
	{/if}
</section>

<style>
	section {
		display: flex;
		align-items: center;
		justify-content: center;
		min-width: 0;
		height: 9rem;
		padding: 0.5rem;
		border-top: 1px solid var(--border);
		background: var(--panel);
	}

	p {
		color: var(--muted);
	}
</style>
