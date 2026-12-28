/** A film type, by the name nkscan parses. */
export type Film = "negative" | "mono" | "positive";

/** Linear 16-bit RGB pixels, row by row. */
export interface Picture {
	width: number;
	height: number;
	pixels: Uint16Array;
	/** A cropped scan's lowest and highest sample of red, green, blue and luminance in the crop. */
	levels?: [number, number][];
}

/** The share of samples left to clip at each end of the levels, as in mod.rs. */
const CLIP = 0.001;

/** How many times beyond the strip's median a frame's level may reach and still be shared. */
const SPREAD = 2;

/**
 * The levels of a frame with `own` ones on a strip whose frames have `all`: the widest range of
 * its own and of the typical frames. A frame reaching far beyond the others, such as a badly
 * overexposed one or one with the film's edge in its crop, doesn't change their look.
 */
export function pool(own: [number, number][], all: [number, number][][]): [number, number][] {
	const median = (c: number, end: number) => {
		const values = all.map((levels) => levels[c][end]).sort((a, b) => a - b);
		const middle = (values.length - 1) / 2;
		return (values[Math.floor(middle)] + values[Math.ceil(middle)]) / 2;
	};
	const medians = own.map((_, c) => [median(c, 0), median(c, 1)]);
	const typical = all.filter((levels) =>
		levels.every(
			([low, high], c) => low * SPREAD >= medians[c][0] && high <= medians[c][1] * SPREAD,
		),
	);
	const shared = [own, ...typical];
	return own.map((_, c) => [
		Math.min(...shared.map((levels) => levels[c][0])),
		Math.max(...shared.map((levels) => levels[c][1])),
	]);
}

/** The samples at the CLIP percentiles of channel `c`, at least 1. */
function levels(samples: Uint16Array, c: number, channels: number): [number, number] {
	const histogram = new Uint32Array(65536);
	for (let i = c; i < samples.length; i += channels) histogram[samples[i]]++;
	const clip = (samples.length / channels) * CLIP;
	let low = 0;
	for (let sum = histogram[0]; sum <= clip && low < 65535; ) sum += histogram[++low];
	let high = 65535;
	for (let sum = histogram[65535]; sum <= clip && high > 0; ) sum += histogram[--high];
	return [Math.max(low, 1), Math.max(high, 1)];
}

/**
 * The displayed value of every sample, as `table` in save.rs. A negative's density above the film
 * base, its clearest part, is spread from black to white; density is already close to perceptual.
 * A positive only gets its brightest part made white and the sRGB curve.
 */
function table([low, high]: [number, number], film: Film): Uint8ClampedArray {
	const range = Math.log(high / low) || 1;
	return Uint8ClampedArray.from({ length: 65536 }, (_, v) => {
		if (film !== "positive") return (255 * Math.log(high / Math.max(v, 1))) / range;
		const linear = v / high;
		return 255 * (linear <= 0.0031308 ? 12.92 * linear : 1.055 * linear ** (1 / 2.4) - 0.055);
	});
}

function luminance(pixels: Uint16Array): Uint16Array {
	return Uint16Array.from(
		{ length: pixels.length / 3 },
		(_, i) => 0.299 * pixels[3 * i] + 0.587 * pixels[3 * i + 1] + 0.114 * pixels[3 * i + 2],
	);
}

/** The samples to convert and their channels: just the luminance for B&W film. */
function split({ pixels }: Picture, film: Film): [Uint16Array, number] {
	return film === "mono" ? [luminance(pixels), 1] : [pixels, 3];
}

/** The levels of each channel to convert. A cropped scan brings its own. */
function measure(picture: Picture, film: Film): [number, number][] {
	if (picture.levels) {
		const levels = film === "mono" ? picture.levels.slice(3) : picture.levels.slice(0, 3);
		return levels.map(([low, high]) => [Math.max(low, 1), Math.max(high, 1)]);
	}
	const [samples, channels] = split(picture, film);
	return Array.from({ length: channels }, (_, c) => levels(samples, c, channels));
}

/**
 * Draws the picture as a positive. Each channel gets its own levels, which removes the
 * orange mask; B&W film comes out gray.
 */
export function paint(canvas: HTMLCanvasElement, picture: Picture, film: Film) {
	const { width, height } = picture;
	const [samples, channels] = split(picture, film);
	const tables = measure(picture, film).map((levels) => table(levels, film));
	canvas.width = width;
	canvas.height = height;
	const ctx = canvas.getContext("2d")!;
	const image = ctx.createImageData(width, height);
	for (let i = 0; i < width * height; i++) {
		for (let c = 0; c < 3; c++) {
			const channel = c % channels;
			image.data[4 * i + c] = tables[channel][samples[channels * i + channel]];
		}
		image.data[4 * i + 3] = 255;
	}
	ctx.putImageData(image, 0, 0);
}

/** A data URL of the picture as a positive. */
export function render(picture: Picture, film: Film): string {
	const canvas = document.createElement("canvas");
	paint(canvas, picture, film);
	return canvas.toDataURL();
}
