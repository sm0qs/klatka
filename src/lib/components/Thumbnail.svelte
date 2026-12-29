<script lang="ts">
	import { app, type Thumbnail } from "../state.svelte";

	let { thumbnail, calibrationMode = false }: { thumbnail: Thumbnail; calibrationMode?: boolean } = $props();
	const MIN = 0.001;
	const HANDLES: [number, number][] = [
		[-1, 0],
		[1, 0],
		[0, -1],
		[0, 1],
		[-1, -1],
		[1, -1],
		[-1, 1],
		[1, 1],
	];
	const calibration = $derived(app.calibration);
	const gap = $derived(thumbnail.calibration ?? calibration);
	const selection = $derived(app.manualCalibration ?? gap);
	const verticalGap = $derived(
		!!gap && (gap.bottom - gap.top) * thumbnail.height > (gap.right - gap.left) * thumbnail.width,
	);
	const clamp = (value: number, min: number, max: number) => Math.max(min, Math.min(value, max));
	const calibrationView = $derived.by(() => {
		if (!gap) return null;
		const width = (gap.right - gap.left) * thumbnail.width;
		const height = (gap.bottom - gap.top) * thumbnail.height;
		return {
			left: gap.left * thumbnail.width,
			top: gap.top * thumbnail.height,
			width,
			height,
		};
	});
	const handleWidth = $derived(calibrationView ? calibrationView.width / 120 : 0);
	const handleHeight = $derived(calibrationView ? calibrationView.height / 120 : 0);
	let grab = {
		x: 0,
		y: 0,
		key: "",
		gap: { left: 0, top: 0, right: 1, bottom: 1 },
		calibration: { left: 0, top: 0, right: 1, bottom: 1 },
	};
	const cursor = (h: number, v: number) =>
		h && v ? ((h === v) ? "nwse-resize" : "nesw-resize") : h ? "ew-resize" : "ns-resize";

	function imagePoint(e: PointerEvent & { currentTarget: SVGElement }) {
		const svg = e.currentTarget.ownerSVGElement;
		const transform = svg?.getScreenCTM()?.inverse();
		return transform ? new DOMPoint(e.clientX, e.clientY).matrixTransform(transform) : null;
	}

	function press(e: PointerEvent & { currentTarget: SVGElement }) {
		const point = imagePoint(e);
		if (!selection || !gap || !point) return;
		e.stopPropagation();
		e.currentTarget.setPointerCapture(e.pointerId);
		app.beginEdit("calibration", app.selected);
		grab = {
			x: point.x,
			y: point.y,
			key: app.calibrationKey,
			gap: { ...gap },
			calibration: { ...selection },
		};
	}

	function adjust(h: number, v: number, dx: number, dy: number) {
		const { left, top, right, bottom } = grab.calibration;
		const { left: minLeft, top: minTop, right: maxRight, bottom: maxBottom } = grab.gap;
		const minWidth = Math.min(MIN, right - left, maxRight - minLeft);
		const minHeight = Math.min(MIN, bottom - top, maxBottom - minTop);
		const to = { ...grab.calibration };
		if (!h && !v) {
			const moveX = clamp(dx, minLeft - left, maxRight - right);
			const moveY = clamp(dy, minTop - top, maxBottom - bottom);
			to.left += moveX;
			to.right += moveX;
			to.top += moveY;
			to.bottom += moveY;
		}
		if (h < 0) to.left = clamp(left + dx, minLeft, right - minWidth);
		if (h > 0) to.right = clamp(right + dx, left + minWidth, maxRight);
		if (v < 0) to.top = clamp(top + dy, minTop, bottom - minHeight);
		if (v > 0) to.bottom = clamp(bottom + dy, top + minHeight, maxBottom);
		to.left = clamp(to.left, minLeft, maxRight);
		to.right = clamp(to.right, minLeft, maxRight);
		to.top = clamp(to.top, minTop, maxBottom);
		to.bottom = clamp(to.bottom, minTop, maxBottom);
		app.setCalibration(grab.key, to);
	}

	function drag(e: PointerEvent & { currentTarget: SVGElement }, h: number, v: number) {
		if (!e.currentTarget.hasPointerCapture(e.pointerId)) return;
		const point = imagePoint(e);
		if (!point) return;
		adjust(h, v, (point.x - grab.x) / thumbnail.width, (point.y - grab.y) / thumbnail.height);
	}

	function nudge(e: KeyboardEvent, h: number, v: number) {
		if (!gap || !selection) return;
		const dx =
			(e.key === "ArrowLeft" ? -1 : e.key === "ArrowRight" ? 1 : 0) *
			(gap.right - gap.left) *
			0.01;
		const dy =
			(e.key === "ArrowUp" ? -1 : e.key === "ArrowDown" ? 1 : 0) *
			(gap.bottom - gap.top) *
			0.01;
		if ((!dx && !dy) || (!h && v && dx) || (h && !v && dy)) return;
		e.preventDefault();
		e.stopPropagation();
		grab = {
			x: 0,
			y: 0,
			key: app.calibrationKey,
			gap: { ...gap },
			calibration: { ...selection },
		};
		app.beginEdit("calibration", app.selected);
		adjust(h, v, dx, dy);
		app.endEdit();
	}

	function release() {
		app.endEdit();
	}
</script>

<div class="preview">
	<svg
		class={{ "calibration-view": calibrationMode }}
		viewBox={calibrationMode && calibrationView
			? `${calibrationView.left} ${calibrationView.top} ${calibrationView.width} ${calibrationView.height}`
			: `0 0 ${thumbnail.width} ${thumbnail.height}`}
		role={calibrationMode ? "group" : "img"}
		aria-label={calibrationMode ? "Exposure calibration area" : "Film strip"}
		preserveAspectRatio={calibrationMode ? "none" : "xMidYMid meet"}
	>
		<image href={app.stripUrl} width={thumbnail.width} height={thumbnail.height} />
		{#if calibrationMode}
			{#if selection && calibrationView}
				<rect
					class="calibration"
					x={selection.left * thumbnail.width}
					y={selection.top * thumbnail.height}
					width={(selection.right - selection.left) * thumbnail.width}
					height={(selection.bottom - selection.top) * thumbnail.height}
					role="button"
					tabindex="0"
					aria-label="Move calibration selection"
					onkeydown={(e) => nudge(e, 0, 0)}
					onpointerdown={press}
					onpointermove={(e) => drag(e, 0, 0)}
					onlostpointercapture={release}
				/>
				{#if verticalGap}
					<g class="calibration-guide" aria-hidden="true">
						<line
							x1={(selection.left + selection.right) * thumbnail.width / 2}
							x2={(selection.left + selection.right) * thumbnail.width / 2}
							y1={selection.top * thumbnail.height}
							y2={selection.bottom * thumbnail.height}
						/>
						<line
							x1={(selection.left + selection.right) * thumbnail.width / 2 - handleWidth * 2}
							x2={(selection.left + selection.right) * thumbnail.width / 2 + handleWidth * 2}
							y1={(selection.top + selection.bottom) * thumbnail.height / 2}
							y2={(selection.top + selection.bottom) * thumbnail.height / 2}
						/>
					</g>
				{/if}
				{#each HANDLES as [h, v] (`${h} ${v}`)}
					<rect
						class="calibration-handle"
						x={(h > 0 ? selection.right : selection.left) * thumbnail.width - (h ? handleWidth / 2 : 0)}
						y={(v > 0 ? selection.bottom : selection.top) * thumbnail.height - (v ? handleHeight / 2 : 0)}
						width={h ? handleWidth : (selection.right - selection.left) * thumbnail.width}
						height={v ? handleHeight : (selection.bottom - selection.top) * thumbnail.height}
						style:cursor={cursor(h, v)}
						role="button"
						tabindex="0"
						aria-label={`Resize ${v < 0 ? "top" : v > 0 ? "bottom" : ""}${h && v ? "-" : ""}${h < 0 ? "left" : h > 0 ? "right" : ""} edge`}
						onkeydown={(e) => nudge(e, h, v)}
						onpointerdown={press}
						onpointermove={(e) => drag(e, h, v)}
						onlostpointercapture={release}
					/>
					{#if h && v}
						<rect
							class="calibration-corner-mark"
							x={(h > 0 ? selection.right : selection.left) * thumbnail.width - handleWidth / 4}
							y={(v > 0 ? selection.bottom : selection.top) * thumbnail.height - handleHeight / 4}
							width={handleWidth / 2}
							height={handleHeight / 2}
							aria-hidden="true"
						/>
					{/if}
				{/each}
			{/if}
		{:else}
			{#each thumbnail.starts as start, i (i)}
				<rect
					class={{
						selected: i === app.selected,
						unchanged: thumbnail.enabled[i] && app.scans[i] && !app.refocused(i),
						changed: thumbnail.enabled[i] && (!app.scans[i] || app.refocused(i)),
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
		{/if}
	</svg>
</div>

<style>
	.preview {
		display: flex;
		flex-direction: column;
		align-items: center;
		justify-content: center;
		gap: 0.35rem;
		width: 100%;
		height: 100%;
		min-width: 0;
		min-height: 0;
	}

	svg {
		min-width: 0;
		width: 100%;
		height: 100%;
	}

	.calibration-view {
		touch-action: none;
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

	.calibration:focus-visible,
	.calibration-handle:focus-visible {
		outline: 3px solid var(--warning);
		outline-offset: 3px;
	}

	.calibration {
		fill: var(--accent-soft);
		stroke: var(--accent);
		stroke-width: 2;
		vector-effect: non-scaling-stroke;
		cursor: move;
		touch-action: none;
	}

	.calibration-handle,
	.calibration-handle:hover {
		fill: transparent;
		stroke: transparent;
		stroke-width: 44px;
		vector-effect: non-scaling-stroke;
		pointer-events: all;
		cursor: ew-resize;
		touch-action: none;
	}

	.calibration-corner-mark {
		fill: var(--panel);
		stroke: var(--accent);
		stroke-width: 1.5;
		vector-effect: non-scaling-stroke;
		pointer-events: none;
	}

	.calibration-guide {
		pointer-events: none;
		stroke: var(--accent);
		stroke-dasharray: 3 3;
		stroke-width: 1;
	}

	.calibration-guide line {
		vector-effect: non-scaling-stroke;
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
