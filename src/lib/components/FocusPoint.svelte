<script lang="ts">
	import { app, MIDDLE, type Point } from "../state.svelte";

	let { width, height, turns }: { width: number; height: number; turns: number } = $props();

	const point = $derived(app.focus[app.selected] ?? MIDDLE);
	const radius = $derived(width / 50);
	const arm = $derived(radius * 0.45);

	let picture: SVGRectElement;
	let frame = 0;

	function press(e: PointerEvent & { currentTarget: SVGElement }) {
		// Keeps the strip from being dragged along
		e.stopPropagation();
		e.currentTarget.setPointerCapture(e.pointerId);
		frame = app.selected;
		app.beginEdit("focus", frame);
	}

	function drag(e: PointerEvent & { currentTarget: SVGElement }) {
		if (!e.currentTarget.hasPointerCapture(e.pointerId)) return;
		const box = picture.getBoundingClientRect();
		const x = Math.max(0, Math.min((e.clientX - box.left) / box.width, 1));
		const y = Math.max(0, Math.min((e.clientY - box.top) / box.height, 1));
		// From the turned screen back to the picture
		const points: Point[] = [
			[x, y],
			[y, 1 - x],
			[1 - x, 1 - y],
			[1 - y, x],
		];
		app.focus[frame] = points[((turns % 4) + 4) % 4];
	}
</script>

<svg viewBox="0 0 {width} {height}" role="img" aria-label="Focus point">
	<rect bind:this={picture} {width} {height} />
	<circle
		cx={point[0] * width}
		cy={point[1] * height}
		r={radius}
		role="presentation"
		onpointerdown={press}
		onpointermove={drag}
		onlostpointercapture={() => app.endEdit()}
	/>
	<path
		class="marker"
		d="M{point[0] * width - arm} {point[1] * height}H{point[0] * width + arm} M{point[0] *
			width} {point[1] * height - arm}V{point[1] * height + arm}"
	/>
</svg>

<style>
	svg {
		position: absolute;
		inset: 0;
		width: 100%;
		height: 100%;
		pointer-events: none;
	}

	rect {
		fill: none;
	}

	circle {
		fill: transparent;
		stroke: var(--accent);
		stroke-width: 2px;
		vector-effect: non-scaling-stroke;
		cursor: move;
		pointer-events: all;
		touch-action: none;
	}

	.marker {
		fill: none;
		stroke: var(--text);
		stroke-width: 2px;
		stroke-linecap: round;
		vector-effect: non-scaling-stroke;
		pointer-events: none;
	}
</style>
