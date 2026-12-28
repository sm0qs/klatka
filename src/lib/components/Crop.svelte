<script lang="ts">
	import { dragged } from "../drag";
	import type { Picture } from "../film";
	import { app, WHOLE } from "../state.svelte";

	let { scan, turns, zoom }: { scan: Picture; turns: number; zoom: number } = $props();

	/** The smallest crop, as a share of the scan. */
	const MIN = 0.05;
	/** The sides each handle pulls: -1 is left or top, 1 is right or bottom. Corners lie on top. */
	const HANDLES = [
		[-1, 0],
		[1, 0],
		[0, -1],
		[0, 1],
		[-1, -1],
		[1, -1],
		[-1, 1],
		[1, 1],
	];

	const crop = $derived(app.crops[app.selected] ?? WHOLE);
	const left = $derived(crop.left * scan.width);
	const top = $derived(crop.top * scan.height);
	const right = $derived(crop.right * scan.width);
	const bottom = $derived(crop.bottom * scan.height);
	const size = $derived(scan.width / 40 / zoom);

	/** Where the running drag started, and the frame and its crop then. */
	let grab = { x: 0, y: 0, frame: 0, crop: WHOLE };

	const clamp = (v: number, min: number, max: number) => Math.max(min, Math.min(v, max));

	function press(e: PointerEvent & { currentTarget: SVGElement }) {
		e.currentTarget.setPointerCapture(e.pointerId);
		app.beginEdit("crop", app.selected);
		grab = { x: e.clientX, y: e.clientY, frame: app.selected, crop: { ...crop } };
	}

	/** Pulls the given sides, or moves the whole crop when there are none. */
	function drag(e: PointerEvent & { currentTarget: SVGElement }, h: number, v: number) {
		if (!e.currentTarget.hasPointerCapture(e.pointerId)) return;
		const [x, y] = dragged(e, grab, scan, turns);
		let [dx, dy] = [x / scan.width, y / scan.height];
		const { left, top, right, bottom } = grab.crop;
		const to = { ...grab.crop };
		if (!h && !v) {
			dx = clamp(dx, -left, 1 - right);
			dy = clamp(dy, -top, 1 - bottom);
			to.left += dx;
			to.right += dx;
			to.top += dy;
			to.bottom += dy;
		}
		if (h < 0) to.left = clamp(left + dx, 0, right - MIN);
		if (h > 0) to.right = clamp(right + dx, left + MIN, 1);
		if (v < 0) to.top = clamp(top + dy, 0, bottom - MIN);
		if (v > 0) to.bottom = clamp(bottom + dy, top + MIN, 1);
		app.crops[grab.frame] = to;
	}

	/** The resize cursor as seen on the turned screen. */
	function cursor(h: number, v: number) {
		const turned = turns % 2 !== 0;
		if (h && v) return (h === v) !== turned ? "nwse-resize" : "nesw-resize";
		return (h !== 0) !== turned ? "ew-resize" : "ns-resize";
	}
</script>

<svg viewBox="0 0 {scan.width} {scan.height}" role="img" aria-label="Crop">
	<path
		class="shade"
		fill-rule="evenodd"
		d="M0 0H{scan.width}V{scan.height}H0z M{left} {top}H{right}V{bottom}H{left}z"
	/>
	<rect
		class="frame"
		x={left}
		y={top}
		width={right - left}
		height={bottom - top}
		role="presentation"
		onpointerdown={press}
		onpointermove={(e) => drag(e, 0, 0)}
		onlostpointercapture={() => {
			app.endEdit();
			app.measure(grab.frame);
		}}
	/>
	{#each HANDLES as [h, v] (`${h} ${v}`)}
		<rect
			class={{ corner: h && v }}
			x={(h > 0 ? right : left) - (h ? size / 2 : 0)}
			y={(v > 0 ? bottom : top) - (v ? size / 2 : 0)}
			width={h ? size : right - left}
			height={v ? size : bottom - top}
			style:cursor={cursor(h, v)}
			role="presentation"
			onpointerdown={press}
			onpointermove={(e) => drag(e, h, v)}
			onlostpointercapture={() => {
				app.endEdit();
				app.measure(grab.frame);
			}}
		/>
	{/each}
</svg>

<style>
	svg {
		position: absolute;
		inset: 0;
		width: 100%;
		height: 100%;
		touch-action: none;
	}

	.shade {
		fill: rgb(0 0 0 / 0.6);
		pointer-events: none;
	}

	rect {
		fill: transparent;
	}

	.frame {
		stroke: var(--accent);
		stroke-width: 1.5px;
		vector-effect: non-scaling-stroke;
		cursor: move;
	}

	.corner {
		fill: var(--accent);
	}
</style>
