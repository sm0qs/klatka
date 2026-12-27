/**
 * How far the pointer has gone from `from`, in units of a `width` by `height` picture that fills
 * the dragged element's svg and is turned by clockwise quarter `turns`.
 */
export function dragged(
	e: PointerEvent & { currentTarget: SVGElement },
	from: { x: number; y: number },
	{ width, height }: { width: number; height: number },
	turns: number,
): [number, number] {
	const box = (e.currentTarget.ownerSVGElement ?? e.currentTarget).getBoundingClientRect();
	const [across, down] = turns % 2 ? [box.height, box.width] : [box.width, box.height];
	const scale = Math.min(across / width, down / height);
	const [x, y] = [(e.clientX - from.x) / scale, (e.clientY - from.y) / scale];
	const angle = (turns * Math.PI) / 2;
	const [cos, sin] = [Math.cos(angle), Math.sin(angle)];
	return [x * cos + y * sin, y * cos - x * sin];
}
