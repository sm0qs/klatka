<script lang="ts">
	import { dragged } from "../drag";
	import { app, type Thumbnail } from "../state.svelte";

	let { thumbnail }: { thumbnail: Thumbnail } = $props();

	const gap = $derived(thumbnail.gap);

	/** The middle of the part on show, which stays put while the marker is dragged. */
	// svelte-ignore state_referenced_locally
	let middle = $state(thumbnail.gap ?? thumbnail.starts[0]);

	/** The gaps beside photos: every window starts and ends in the middle of one. */
	const gaps = $derived(
		thumbnail.starts
			.flatMap((start) => [start, start + thumbnail.length])
			.filter((column) => column < thumbnail.width)
			.sort((a, b) => a - b),
	);
	/** How far another gap is at least, as one window ends where the next one starts. */
	const apart = $derived(thumbnail.length / 20);
	const previous = $derived(gaps.findLast((start) => start < (gap ?? middle) - apart));
	const next = $derived(gaps.find((start) => start > (gap ?? middle) + apart));

	/** The width of the film measured, as GAP_LENGTH in scan.rs. */
	const measured = $derived(thumbnail.length / 50);
	/** The part of the strip on show: as high as what is measured, clear of the white edges. */
	const width = $derived(thumbnail.length / 2);
	const height = $derived(thumbnail.height / 2);
	const left = $derived(Math.max(0, Math.min(middle - width / 2, thumbnail.width - width)));

	let grab: { x: number; y: number; gap: number } | null = null;

	function move(to: number) {
		app.moveGap(Math.max(left, Math.min(to, left + width)));
	}

	function show(start: number | undefined) {
		if (start === undefined) return;
		app.edit("gap", app.selected, () => app.moveGap(start));
		middle = start;
	}

	function start(e: PointerEvent & { currentTarget: SVGElement }) {
		if (e.button) return;
		e.currentTarget.setPointerCapture(e.pointerId);
		// The marker jumps to the pointer, wherever the picture is pressed
		const box = e.currentTarget.getBoundingClientRect();
		const centre = { x: box.left + box.width / 2, y: e.clientY };
		// Columns are counted from their left edges
		const at = left + width / 2 - 0.5 + dragged(e, centre, { width, height }, 0)[0];
		app.beginEdit("gap", app.selected);
		move(at);
		grab = { x: e.clientX, y: e.clientY, gap: at };
	}

	function drag(e: PointerEvent & { currentTarget: SVGElement }) {
		if (grab) move(grab.gap + dragged(e, grab, { width, height }, 0)[0]);
	}

	function stop() {
		if (!grab) return;
		grab = null;
		app.endEdit();
	}

	function nudge(e: KeyboardEvent) {
		const by = e.key === "ArrowLeft" ? -1 : e.key === "ArrowRight" ? 1 : 0;
		if (!by || app.question) return;
		e.preventDefault();
		app.edit("gap", app.selected, () => move((gap ?? middle) + by));
	}
</script>

<svelte:window onkeydown={nudge} />

<dialog
	{@attach (dialog) => {
		dialog.showModal();
		// Not on a button, which a key meant for another field would press
		dialog.querySelector("h2")?.focus();
	}}
	onclose={() => {
		stop();
		app.adjusting = false;
	}}
	aria-labelledby="film-base"
>
	<h2 id="film-base" tabindex="-1">Film base</h2>
	{#if gap === undefined}
		<p class="missing">
			No clear gap was found on this strip. Look for one below and click it to place the
			marker.
		</p>
	{/if}
	<p>
		Put the marker on the black or brown gap beside a photo, not on a photo or a white area. The
		colours of the whole strip are counted from it.
	</p>
	<svg
		viewBox="{left} {thumbnail.height / 4} {width} {height}"
		style:aspect-ratio="{width} / {height}"
		role="presentation"
		onpointerdown={start}
		onpointermove={drag}
		onpointerup={stop}
		onpointercancel={stop}
	>
		<image href={app.stripUrl} width={thumbnail.width} height={thumbnail.height} />
		{#if gap !== undefined}
			<rect x={gap + 0.5 - measured / 2} y={thumbnail.height / 4} width={measured} {height} />
		{/if}
	</svg>
	<div>
		<button onclick={() => show(previous)} disabled={previous === undefined}>
			← Previous gap
		</button>
		<button onclick={() => show(next)} disabled={next === undefined}>Next gap →</button>
		<form method="dialog">
			<button class="primary" disabled={gap === undefined}>Use this gap</button>
		</form>
	</div>
</dialog>

<style>
	dialog {
		width: min(44rem, 85vw);
		padding: 1.25rem;
		border: 1px solid var(--border);
		border-radius: 8px;
		background: var(--panel);
		color: var(--text);
	}

	h2 {
		margin: 0 0 0.5rem;
		font-size: 1.1rem;
		outline: none;
	}

	p {
		margin: 0 0 1rem;
		color: var(--muted);
	}

	.missing {
		color: var(--warning);
	}

	svg {
		display: block;
		width: 100%;
		max-height: 60vh;
		cursor: ew-resize;
		touch-action: none;
	}

	image {
		image-rendering: pixelated;
	}

	rect {
		fill: rgb(0 255 255 / 0.15);
		stroke: #0ff;
		stroke-width: 2;
		vector-effect: non-scaling-stroke;
	}

	div {
		display: flex;
		gap: 0.5rem;
		margin-top: 1rem;
	}

	form {
		margin-left: auto;
	}
</style>
