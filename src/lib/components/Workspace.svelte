<script lang="ts">
	import { flushSync } from "svelte";
	import { dragged } from "../drag";
	import { paint } from "../film";
	import { app } from "../state.svelte";
	import Crop from "./Crop.svelte";
	import FocusPoint from "./FocusPoint.svelte";

	const strip = $derived(app.thumbnail);
	const scan = $derived(app.scans[app.selected]);
	const turns = $derived(app.turns[app.selected] ?? 0);
	const turned = $derived(turns % 2 !== 0);

	const MAX_ZOOM = 8;
	let view: HTMLDivElement;
	let zoom = $state(1);

	// Every frame and strip starts out fitted to the view
	$effect(() => {
		void [app.selected, app.thumbnail];
		zoom = 1;
	});

	/** Zooms on Ctrl+scroll, keeping the point under the pointer in place. */
	function wheel(e: WheelEvent) {
		if (!e.ctrlKey) return;
		e.preventDefault();
		if (!app.count) return;
		const to = Math.max(1, Math.min(zoom * Math.exp(-e.deltaY / 500), MAX_ZOOM));
		const box = view.getBoundingClientRect();
		const [x, y] = [e.clientX - box.left, e.clientY - box.top];
		const left = ((view.scrollLeft + x) * to) / zoom - x;
		const top = ((view.scrollTop + y) * to) / zoom - y;
		// The picture must have its new size before it can be scrolled there
		flushSync(() => (zoom = to));
		view.scrollTo(left, top);
	}

	/** Where the running drag started, and where the window started then. */
	let grab = { x: 0, y: 0, start: 0, frame: 0 };

	function press(e: PointerEvent & { currentTarget: SVGSVGElement }) {
		if (!strip) return;
		e.currentTarget.setPointerCapture(e.pointerId);
		grab = {
			x: e.clientX,
			y: e.clientY,
			start: strip.starts[app.selected],
			frame: app.selected,
		};
		app.beginEdit("move", grab.frame);
	}

	/** Pulls the strip along under the window. */
	function drag(e: PointerEvent & { currentTarget: SVGSVGElement }) {
		if (!strip || !e.currentTarget.hasPointerCapture(e.pointerId)) return;
		const [pulled] = dragged(e, grab, { width: strip.length, height: strip.height }, turns);
		app.moveTo(grab.start - pulled, grab.frame);
	}
</script>

<section>
	<nav>
		<button title="Previous (←)" disabled={app.selected === 0} onclick={() => app.step(-1)}>
			‹
		</button>
		<span class="name">{app.count ? `Frame ${app.selected + 1}` : "No frame"}</span>
		<button
			title="Next (→)"
			disabled={app.selected + 1 >= app.count}
			onclick={() => app.step(1)}
		>
			›
		</button>
		<span class="gap"></span>
		<button disabled={!app.count} title="Rotate left (Shift+R)" onclick={() => app.rotate(-1)}>
			⟲
		</button>
		<button disabled={!app.count} title="Rotate right (R)" onclick={() => app.rotate(1)}>
			⟳
		</button>
	</nav>

	<div class="view" bind:this={view} onwheel={wheel}>
		<div class="zoomed" style:width="{zoom * 100}%" style:height="{zoom * 100}%">
			{#if scan}
				<div class={["picture", { turned }]} style:rotate="{turns * 90}deg">
					<canvas
						aria-label="Frame {app.selected + 1}"
						{@attach (canvas) =>
							paint(canvas, { ...scan, levels: app.levels(app.selected) }, app.film)}
					></canvas>
					<Crop {scan} {turns} {zoom} />
					<FocusPoint width={scan.width} height={scan.height} {turns} />
				</div>
			{:else if strip?.starts.length}
				<svg
					class={{ turned }}
					style:rotate="{turns * 90}deg"
					viewBox="0 0 {strip.length} {strip.height}"
					role="img"
					aria-label="Frame {app.selected + 1} preview"
					onpointerdown={press}
					onpointermove={drag}
					onlostpointercapture={() => app.endEdit()}
				>
					<!-- The nested svg clips the strip to the window -->
					<svg
						width={strip.length}
						height={strip.height}
						viewBox="{strip.starts[app.selected]} 0 {strip.length} {strip.height}"
					>
						<image href={app.stripUrl} width={strip.width} height={strip.height} />
					</svg>
					<FocusPoint width={strip.length} height={strip.height} {turns} />
				</svg>
			{:else if app.status?.connected && !app.status.loaded}
				<p>Insert the strip into the SA-21, shiny side up, and push it in slightly.</p>
			{:else}
				<p>The frames appear here after the preview.</p>
			{/if}
		</div>
	</div>
</section>

<style>
	section {
		display: flex;
		flex-direction: column;
		min-width: 0;
		min-height: 0;
	}

	nav {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.4rem;
		padding: 0.5rem;
		border-bottom: 1px solid var(--border);
	}

	.name {
		min-width: 8rem;
		text-align: center;
		font-weight: 600;
	}

	.gap {
		width: 0.75rem;
	}

	.view {
		flex: 1;
		min-height: 0;
		overflow: auto;
		scrollbar-width: none;
		background: var(--canvas);
	}

	.view::-webkit-scrollbar {
		display: none;
	}

	.zoomed {
		container-type: size;
		display: flex;
		align-items: center;
		justify-content: center;
		overflow: hidden;
	}

	.picture {
		position: relative;
	}

	.zoomed > svg,
	.picture,
	canvas {
		width: 100%;
		height: 100%;
		object-fit: contain;
	}

	.zoomed > svg {
		cursor: grab;
		touch-action: none;
	}

	.zoomed > svg:active {
		cursor: grabbing;
	}

	/* Lying on its side, the picture takes its width from the container's height */
	.zoomed > .turned {
		flex-shrink: 0;
		width: 100cqh;
		height: 100cqw;
	}

	p {
		color: var(--muted);
	}
</style>
