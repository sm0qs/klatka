<script lang="ts">
	import { app } from "../state.svelte";

	function state(i: number) {
		if (app.scanning && app.progress?.frame === i) return `${app.progress.percent}%`;
		if (app.covered(i)) return "Covered";
		if (!app.scans[i]) return "";
		if (app.refocused(i)) return "Rescan to refocus";
		if (app.outdated(i)) return "Rescan with the new film base";
		if (!app.crops[i]) return "Crop to save";
		return app.enabled.includes(i) && !app.unsaved.includes(i) ? "Saved" : "Cropped";
	}
</script>

{#if app.thumbnail}
	<section>
		<h2>Frames</h2>
		<ol>
			{#each app.thumbnail.enabled, i (i)}
				<li class={{ selected: i === app.selected }}>
					<input
						type="checkbox"
						title="X"
						aria-label="Scan frame {i + 1}"
						bind:checked={() => app.thumbnail!.enabled[i], () => app.toggle(i)}
						disabled={app.scanning || app.covered(i)}
					/>
					<button onclick={() => (app.selected = i)}>Frame {i + 1}</button>
					<span>{state(i)}</span>
				</li>
			{/each}
		</ol>
	</section>
{/if}

<style>
	section {
		display: flex;
		flex-direction: column;
		gap: 0.5rem;
	}

	h2 {
		margin: 0;
		font-size: 1rem;
	}

	ol {
		margin: 0;
		padding: 0;
		list-style: none;
	}

	li {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		padding: 0.25rem 0.5rem;
		border-radius: 4px;
	}

	li.selected {
		background: var(--accent-soft);
	}

	span {
		color: var(--muted);
	}

	button {
		flex: 1;
		border: none;
		background: none;
		text-align: left;
	}
</style>
