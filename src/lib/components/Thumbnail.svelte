<script lang="ts">
	import { app, type Thumbnail } from "../state.svelte";

	let { thumbnail }: { thumbnail: Thumbnail } = $props();

	/** The width of the film measured at the marker, as GAP_LENGTH in scan.rs. */
	const measured = $derived(thumbnail.length / 50);
</script>

<svg viewBox="0 0 {thumbnail.width} {thumbnail.height}" role="img" aria-label="Film strip">
	<image href={app.stripUrl} width={thumbnail.width} height={thumbnail.height} />
	{#each thumbnail.starts as start, i (i)}
		<rect
			class={{
				selected: i === app.selected,
				unchanged: thumbnail.enabled[i] && app.scans[i] && !app.outdated(i),
				changed: thumbnail.enabled[i] && (!app.scans[i] || app.outdated(i)),
				off: !thumbnail.enabled[i],
			}}
			x={start}
			y="0"
			width={thumbnail.length}
			height={thumbnail.height}
			role="presentation"
			onpointerdown={() => (app.selected = i)}
		/>
		<text x={start + thumbnail.length / 2} y={thumbnail.height / 2}>{i + 1}</text>
	{/each}
	{#if app.adjustable && thumbnail.gap !== undefined}
		<rect
			class="gap"
			x={thumbnail.gap + 0.5 - measured / 2}
			y={thumbnail.height / 4}
			width={measured}
			height={thumbnail.height / 2}
		/>
	{/if}
</svg>

<style>
	svg {
		min-width: 0;
		width: 100%;
		height: 100%;
	}

	rect {
		vector-effect: non-scaling-stroke;
		fill: transparent;
		stroke: var(--accent);
		stroke-width: 2;
		cursor: pointer;
	}

	rect.changed {
		stroke: var(--warning);
	}

	rect.unchanged {
		stroke: var(--good);
	}

	rect:hover,
	rect.selected {
		fill: var(--accent-soft);
		stroke: var(--accent);
	}

	rect.off {
		fill: rgb(0 0 0 / 0.6);
		stroke: var(--muted);
	}

	rect.gap {
		stroke: #0ff;
		pointer-events: none;
	}

	text {
		fill: #fff;
		stroke: #000;
		stroke-width: 3;
		paint-order: stroke;
		font-size: 28px;
		font-weight: 600;
		text-anchor: middle;
		dominant-baseline: central;
		pointer-events: none;
		user-select: none;
	}
</style>
