import { Channel, invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { type Film, type Picture, render } from "./film";

interface Status {
	connected: boolean;
	loaded: boolean;
}

/** What the scanner is doing with a window, and how much of its scan was read. */
interface Progress {
	frame: number;
	step: string;
	percent: number;
}

const POLL_MS = 4000;

/** The loaded strip's thumbnail and the scan windows on it, in thumbnail columns. */
export interface Thumbnail extends Picture {
	/** The length every window has. */
	length: number;
	/** Where each window starts. */
	starts: number[];
	/** Whether each window is to be scanned. */
	enabled: boolean[];
	/** The automatically detected exposure calibration area, if any. */
	calibration?: Calibration;
}

/** The part of a scan to keep, as shares of its width and height, before turning. */
export interface Crop {
	left: number;
	top: number;
	right: number;
	bottom: number;
}

/** A calibration area in the strip preview, as shares of its width and height. */
export type Calibration = Crop;

/** A point of a picture before turning, as shares of its width and height. */
export type Point = [number, number];

/** A window's scan, downscaled. */
interface Scan extends Picture {
	/** Where it was focused; the middle if missing. */
	focus?: Point;
}

type EditKind = "calibration" | "crop" | "focus" | "move" | "rotate" | "toggle";

type ManualEdit =
	| { kind: "calibration"; frame: number; key: string; calibration: Calibration | undefined }
	| { kind: "crop"; frame: number; crop: Crop | undefined }
	| { kind: "focus"; frame: number; focus: Point | undefined }
	| {
			kind: "move";
			frame: number;
			thumbnail: Thumbnail;
			start: number;
			scan: Scan | null;
			crop: Crop | undefined;
			focus: Point | undefined;
	  }
	| { kind: "rotate"; frame: number; turns: number | undefined }
	| { kind: "toggle"; frame: number; thumbnail: Thumbnail; enabled: boolean };

export const MIDDLE: Point = [0.5, 0.5];

export const WHOLE: Crop = { left: 0, top: 0, right: 1, bottom: 1 };

/**
 * The `preview` answer: u32 width, height, window length and count; starts (u32); a calibration
 * presence flag and four preview shares; then 16-bit RGB pixels.
 */
function thumbnail(buffer: ArrayBuffer): Thumbnail {
	const view = new DataView(buffer);
	const u32 = (i: number) => view.getUint32(4 * i, true);
	const [width, height, length, count] = [u32(0), u32(1), u32(2), u32(3)];
	const starts = Array.from({ length: count }, (_, i) => u32(4 + i));
	const calibrationAt = 4 * (4 + count);
	const calibration = view.getUint32(calibrationAt, true)
		? (Array.from({ length: 4 }, (_, i) => view.getFloat32(calibrationAt + 4 + 4 * i, true)) as [number, number, number, number])
		: undefined;
	const pixels = new Uint16Array(buffer, calibrationAt + 20);
	return {
		width,
		height,
		pixels,
		length,
		starts,
		enabled: starts.map(() => true),
		calibration:
			calibration &&
				({ left: calibration[0], top: calibration[1], right: calibration[2], bottom: calibration[3] } satisfies Calibration),
	};
}

class App {
	status = $state<Status | null>(null);
	thumbnail = $state<Thumbnail | null>(null);
	previewing = $state(false);
	scanning = $state(false);
	cancelling = $state(false);
	/** The windows of the running scan. */
	queue = $state<number[]>([]);
	progress = $state<Progress | null>(null);
	resolution = $state(4000);
	/** Whether to remove dust by infrared, which the silver of B&W film blocks like dust does. */
	clean = $state(true);
	/** Sets how scans are metered, and how all pictures are shown, also those already taken. */
	film = $state<Film>("negative");
	/** Each window's scan; `null` once the window has moved since. */
	scans = $state<(Scan | null)[]>([]);
	/** How far each window's picture is turned on screen, in clockwise quarter turns. */
	turns = $state<number[]>([]);
	/** Each window's crop; without one a scan can't be saved. */
	crops = $state<(Crop | undefined)[]>([]);
	/** Where to focus each window; the middle if missing. */
	focus = $state<(Point | undefined)[]>([]);
	/** Manual calibration areas, kept apart for each page and scan setup. */
	calibrations = $state<Record<string, Calibration>>({});
	/** The look each window's scan was last saved with. */
	saved = $state<(string | undefined)[]>([]);
	/** The strip's place in the albums, which names its files. */
	name = $state("");
	filmStock = $state("");
	page = $state<number | null>(1);
	row = $state<number | null>(1);
	saving = $state(false);
	ejecting = $state(false);
	/** What the user is being asked, and where the answer goes. */
	question = $state<{ text: string; action: string; answer: (yes: boolean) => void } | null>(null);
	/** The window on show. */
	selected = $state(0);
	error = $state("");
	/** Why the last save failed; kept until the next one, as the scans may be gone by then. */
	saveError = $state("");
	canUndo = $state(false);
	calibrationOpen = $state(false);

	/** The strip as an image URL. */
	stripUrl = $derived(this.thumbnail && render(this.thumbnail, this.film));
	calibrationKey = $derived(
		JSON.stringify([
			this.name.trim(),
			this.page,
			this.filmStock.trim(),
			this.film,
			this.resolution,
			this.clean && this.film !== "mono",
		]),
	);
	manualCalibration = $derived.by(() => {
		const automatic = this.thumbnail?.calibration;
		const manual = this.calibrations[this.calibrationKey];
		return automatic &&
			manual &&
			[manual.left, manual.top, manual.right, manual.bottom].every(Number.isFinite) &&
			manual.left < manual.right &&
			manual.top < manual.bottom &&
			manual.left >= automatic.left &&
			manual.top >= automatic.top &&
			manual.right <= automatic.right &&
			manual.bottom <= automatic.bottom
			? manual
			: undefined;
	});
	calibration = $derived(this.manualCalibration ?? this.thumbnail?.calibration);

	count = $derived(this.thumbnail?.starts.length ?? 0);

	/** The looks of the windows being saved. */
	#pending: string[] = [];
	/**
	 * Where the loaded strip's files were saved or are being saved, and where its leaving moved
	 * the next one.
	 */
	#strip: { places: string[]; next?: string } = { places: [] };
	/** Whether a poll is running, so polls don't overlap. */
	#polling = false;
	/** Whether the loaded strip was previewed, so each insertion is previewed once. */
	#previewed = false;
	/** Whether a successful batch scan should open calibration for this strip. */
	#calibrationPending = false;
	#calibrationGeneration = 0;
	/** Whether the app is ejecting the strip before it closes. */
	#closing = false;
	#editBefore: ManualEdit | null = null;
	#undo: ManualEdit | null = null;

	#snapshot(kind: EditKind, frame: number): ManualEdit | null {
		const thumbnail = this.thumbnail;
		switch (kind) {
			case "calibration": {
				const key = this.calibrationKey;
				return {
					kind,
					frame,
					key,
					calibration: this.calibrations[key] && { ...this.calibrations[key] },
				};
			}
			case "crop":
				return { kind, frame, crop: this.crops[frame] && { ...this.crops[frame] } };
			case "focus":
				return {
					kind,
					frame,
					focus: this.focus[frame] ? ([...this.focus[frame]!] as Point) : undefined,
				};
			case "move":
				if (!thumbnail) return null;
				return {
					kind,
					frame,
					thumbnail,
					start: thumbnail.starts[frame],
					scan: this.scans[frame],
					crop: this.crops[frame] && { ...this.crops[frame] },
					focus: this.focus[frame] ? ([...this.focus[frame]!] as Point) : undefined,
				};
			case "rotate":
				return { kind, frame, turns: this.turns[frame] };
			case "toggle":
				if (!thumbnail) return null;
				return { kind, frame, thumbnail, enabled: thumbnail.enabled[frame] };
		}
	}

	#setCalibration(key: string, calibration: Calibration | undefined) {
		const calibrations = { ...this.calibrations };
		if (calibration) calibrations[key] = { ...calibration };
		else delete calibrations[key];
		this.calibrations = calibrations;
	}

	setCalibration(key: string, calibration: Calibration) {
		this.#setCalibration(key, calibration);
	}

	openCalibration = () => {
		this.#calibrationPending = false;
		const automatic = this.thumbnail?.calibration;
		if (!automatic) return;
		if (!this.manualCalibration) {
			const insetX = (automatic.right - automatic.left) * 0.4;
			const insetY = (automatic.bottom - automatic.top) * 0.4;
			this.beginEdit("calibration", this.selected);
			this.#setCalibration(this.calibrationKey, {
				left: automatic.left + insetX,
				top: automatic.top + insetY,
				right: automatic.right - insetX,
				bottom: automatic.bottom - insetY,
			});
			this.endEdit();
		}
		this.calibrationOpen = true;
	};

	beginEdit(kind: EditKind, frame: number) {
		if (!this.#editBefore) this.#editBefore = this.#snapshot(kind, frame);
	}

	endEdit() {
		const before = this.#editBefore;
		this.#editBefore = null;
		if (!before) return;
		const frame = before.frame;
		const sameCrop = (a: Crop | undefined, b: Crop | undefined) =>
			(!a && !b) ||
			(!!a &&
				!!b &&
				a.left === b.left &&
				a.top === b.top &&
				a.right === b.right &&
				a.bottom === b.bottom);
		const samePoint = (a: Point | undefined, b: Point | undefined) =>
			(!a && !b) || (!!a && !!b && a[0] === b[0] && a[1] === b[1]);
		let changed = false;
		switch (before.kind) {
			case "calibration":
				changed = !sameCrop(before.calibration, this.calibrations[before.key]);
				break;
			case "crop":
				changed = !sameCrop(before.crop, this.crops[frame]);
				break;
			case "focus":
				changed = !samePoint(before.focus, this.focus[frame]);
				break;
			case "move":
				changed =
					this.thumbnail === before.thumbnail && before.start !== before.thumbnail.starts[frame];
				break;
			case "rotate":
				changed = (before.turns ?? 0) !== (this.turns[frame] ?? 0);
				break;
			case "toggle":
				changed =
					this.thumbnail === before.thumbnail && before.enabled !== before.thumbnail.enabled[frame];
				break;
		}
		if (!changed) return;
		this.#undo = before;
		this.canUndo = true;
	}

	edit(kind: EditKind, frame: number, action: () => void) {
		this.beginEdit(kind, frame);
		try {
			action();
		} finally {
			this.endEdit();
		}
	}

	clearUndo() {
		this.#editBefore = null;
		this.#undo = null;
		this.canUndo = false;
	}

	undo() {
		const previous = this.#undo;
		if (!previous) return;
		const { frame } = previous;
		switch (previous.kind) {
			case "calibration":
				this.#setCalibration(previous.key, previous.calibration);
				break;
			case "crop":
				this.crops[frame] = previous.crop;
				this.measure(frame);
				break;
			case "focus":
				this.focus[frame] = previous.focus;
				break;
			case "move":
				if (this.thumbnail === previous.thumbnail) {
					if (this.scans[frame] !== null && this.scans[frame] !== previous.scan) {
						this.clearUndo();
					return;
					}
					previous.thumbnail.starts[frame] = previous.start;
					this.scans[frame] = previous.scan;
					this.crops[frame] = previous.crop;
					this.focus[frame] = previous.focus;
					this.measure(frame);
				}
				break;
			case "rotate":
				this.turns[frame] = previous.turns ?? 0;
				break;
			case "toggle":
				if (this.thumbnail === previous.thumbnail) previous.thumbnail.enabled[frame] = previous.enabled;
				break;
		}
		this.#undo = null;
		this.canUndo = false;
	}

	/**
	 * Polls the scanner, previewing a newly inserted strip, and ejects the strip when the window
	 * closes, asking first about unfinished work; returns the stop function.
	 */
	watch() {
		this.#poll();
		const timer = setInterval(() => this.#poll(), POLL_MS);
		const closing = getCurrentWindow().onCloseRequested(async (e) => {
			// Closing again doesn't wait for a scanner that got stuck
			if (this.#closing) return;
			if (!(await this.#mayClose())) return e.preventDefault();
			if (!this.status?.loaded) return;
			this.#closing = true;
			this.ejecting = true;
			await this.cancel();
			// The app closes even if this fails
			await invoke("eject").catch(() => {});
		});
		return () => {
			clearInterval(timer);
			closing.then((stop) => stop());
		};
	}

	async #poll() {
		if (this.#polling) return;
		this.#polling = true;
		try {
			this.status = await invoke<Status>("scanner_status");
			// The strip may still be in a scanner that lost its connection
			if (!this.status.connected) return;
			if (!this.status.loaded) {
				// The next strip lies in the next row, unless this one wasn't saved in this one
				if (this.#strip.places.includes(this.#place())) {
					this.row!++;
					this.#strip.next = this.#place();
				}
				this.#strip = { places: [] };
				this.#previewed = false;
				this.#calibrationGeneration++;
				this.#calibrationPending = false;
			} else if (!this.#previewed) {
				this.#calibrationGeneration++;
				this.#calibrationPending = false;
				this.clearUndo();
				this.calibrationOpen = false;
				this.thumbnail = null;
				this.scans = [];
				this.turns = [];
				this.crops = [];
				this.focus = [];
				this.saved = [];
				this.selected = 0;
				this.previewing = true;
				this.error = "";
				this.thumbnail = thumbnail(await invoke<ArrayBuffer>("preview", { film: this.film }));
				this.#previewed = true;
				this.#calibrationPending = true;
			}
		} catch (e) {
			this.error = String(e);
		} finally {
			this.#polling = false;
			this.previewing = false;
		}
	}

	/** Where the next save puts its files. */
	#place() {
		return JSON.stringify([this.name.trim(), this.page, this.row]);
	}

	/** Shows the window `by` places further. */
	step(by: number) {
		this.selected = Math.max(0, Math.min(this.selected + by, this.count - 1));
	}

	/** Fits the colours of window `i`'s scan to its crop. */
	async measure(i: number) {
		const [scan, crop] = [this.scans[i], this.crops[i]];
		if (!scan || !crop) return;
		try {
			const levels = await invoke<[number, number][]>("measure", { index: i, crop: { ...crop } });
			if (this.scans[i] === scan && this.crops[i] === crop) scan.levels = levels;
		} catch (e) {
			this.error = String(e);
		}
	}

	/** The levels window `i`'s scan is shown and saved with, once it is cropped. */
	levels(i: number) {
		return this.scans[i]?.levels;
	}

	/** Whether window `i`'s focus point was changed since its scan. */
	refocused(i: number) {
		const scan = this.scans[i];
		return !!scan && scan.focus !== this.focus[i];
	}

	/** Turns the shown picture by clockwise quarter turns. */
	rotate(by: number) {
		if (this.count) {
			const frame = this.selected;
			this.edit("rotate", frame, () => (this.turns[frame] = (this.turns[frame] ?? 0) + by));
		}
	}

	/**
	 * The first and last place window `i` can start at: clear of the enabled windows around it,
	 * but free to cover disabled ones, each of which keeps one column for its table entry.
	 */
	#room(i: number): [number, number] {
		const { width, length, starts, enabled } = this.thumbnail!;
		const previous = enabled.slice(0, i).lastIndexOf(true);
		const next = enabled.indexOf(true, i + 1);
		const min = previous < 0 ? i : starts[previous] + length + (i - previous - 1);
		const last = next < 0 ? width - (starts.length - 1 - i) : starts[next] - (next - i - 1);
		return [min, last - length];
	}

	/** Whether window `i` is switched off and can't go back on, as an enabled one covers its place. */
	covered(i: number) {
		if (!this.thumbnail || this.thumbnail.enabled[i]) return false;
		const [min, max] = this.#room(i);
		return this.thumbnail.starts[i] < min || this.thumbnail.starts[i] > max;
	}

	/** Switches a window on or off; a covered one has to be moved clear first. */
	toggle(i = this.selected) {
		if (!this.thumbnail?.starts.length || this.scanning) return;
		if (this.covered(i)) {
			this.error = `Frame ${i + 1} is covered by another frame. Move it clear first.`;
			return;
		}
		this.edit("toggle", i, () => (this.thumbnail!.enabled[i] = !this.thumbnail!.enabled[i]));
	}

	/**
	 * Where each window's table entry goes. Disabled windows need one too, but an entry inside an
	 * enabled window would spoil its scan, so those are put in the gaps.
	 */
	#entries() {
		const { width, length, starts, enabled } = this.thumbnail!;
		const entries: number[] = [];
		for (const [i, start] of starts.entries()) {
			const next = enabled.indexOf(true, i + 1);
			const min = i > 0 ? entries[i - 1] + (enabled[i - 1] ? length : 1) : 0;
			const max = next < 0 ? width - (starts.length - i) : starts[next] - (next - i);
			entries.push(enabled[i] ? start : Math.max(min, Math.min(start, max)));
		}
		return entries;
	}

	/** Moves the shown window to the whole column nearest `start`, stopping at the enabled ones. */
	moveTo(start: number, i = this.selected) {
		if (!this.thumbnail || this.scanning) return;
		const { starts } = this.thumbnail;
		const [min, max] = this.#room(i);
		if (min > max) return;
		const to = Math.max(min, Math.min(Math.round(start), max));
		if (to === starts[i]) return;
		starts[i] = to;
		this.scans[i] = null;
		this.crops[i] = undefined;
		this.focus[i] = undefined;
	}

	/** Moves the shown window by whole columns. */
	move(by: number) {
		if (this.thumbnail) {
			const frame = this.selected;
			this.edit("move", frame, () => this.moveTo(this.thumbnail!.starts[frame] + by, frame));
		}
	}

	/** The enabled windows. */
	enabled = $derived(
		this.thumbnail?.enabled.flatMap((enabled, i) => (enabled ? [i] : [])) ?? [],
	);

	/** The enabled windows that lack a scan, or have moved or got another focus point since. */
	changed = $derived(this.enabled.filter((i) => !this.scans[i] || this.refocused(i)));

	/** The enabled windows with a scan. */
	scanned = $derived(this.enabled.filter((i) => this.scans[i]));

	/** Those ready to save. */
	cropped = $derived(this.scanned.filter((i) => this.crops[i]));

	/** The scanned windows not saved as they look now. */
	unsaved = $derived(this.scanned.filter((i) => this.saved[i] !== this.#look(i)));

	/** What changes the saved file of a scan. */
	#look(i: number) {
		return JSON.stringify([
			this.film,
			this.filmStock.trim(),
			this.turns[i] ?? 0,
			this.crops[i],
			this.levels(i),
		]);
	}

	scan = () => this.#scan(this.enabled);

	/** Scans the changed windows. */
	rescan = () => this.#scan(this.changed);

	async #scan(frames: number[]) {
		if (!this.status?.loaded || !this.thumbnail || !frames.length || this.scanning || this.ejecting)
			return;
		if (
			(this.#editBefore?.kind === "move" && frames.includes(this.#editBefore.frame)) ||
			(this.#undo?.kind === "move" && frames.includes(this.#undo.frame))
		)
			this.clearUndo();
		const calibrationGeneration = this.#calibrationGeneration;
		this.scanning = true;
		this.error = "";
		this.queue = frames;
		this.progress = null;
		const focus = [...this.focus];
		let scanned = false;
		let finished = false;
		const onScanned = new Channel<ArrayBuffer>();
		onScanned.onmessage = (buffer) => {
			const view = new DataView(buffer);
			const u32 = (i: number) => view.getUint32(4 * i, true);
			const [frame, width, height] = [0, 1, 2].map(u32);
			const [left, top, right, bottom] = [3, 4, 5, 6].map((i) => view.getFloat32(4 * i, true));
			if (
				(this.#editBefore?.kind === "move" && this.#editBefore.frame === frame) ||
				(this.#undo?.kind === "move" && this.#undo.frame === frame)
			)
				this.clearUndo();
			this.saved[frame] = undefined;
			this.scans[frame] = {
				width,
				height,
				pixels: new Uint16Array(buffer, 28),
				focus: focus[frame],
			};
			if (frames.includes(frame)) scanned = true;
			// A crop the user has corrected stays
			this.crops[frame] ??= { left, top, right, bottom };
			this.measure(frame);
		};
		const onProgress = new Channel<Progress>((progress) => (this.progress = progress));
		try {
			const warnings = await invoke<string[]>("scan", {
				starts: this.#entries(),
				frames,
				focus: frames.map((i) => focus[i] ?? MIDDLE),
				calibration: this.manualCalibration ?? null,
				film: this.film,
				resolution: this.resolution,
				clean: this.clean && this.film !== "mono",
				albumPrefix: this.name.trim(),
				page:
					Number.isInteger(this.page) && this.page! >= 0 && this.page! <= 999
						? this.page
						: null,
				filmStock: this.filmStock.trim(),
				onScanned,
				onProgress,
			});
			finished = true;
			if (warnings.length) this.error = warnings.join("\n");
		} catch (e) {
			this.error = String(e);
		} finally {
			this.scanning = false;
			this.cancelling = false;
			if (
				finished &&
				scanned &&
				calibrationGeneration === this.#calibrationGeneration &&
				this.#calibrationPending
			) {
				this.#calibrationPending = false;
				this.openCalibration();
			}
		}
	}

	/** Stops the scan at the scanner's next safe point; finished scans stay. */
	cancel = async () => {
		if (!this.scanning || this.cancelling) return;
		this.cancelling = true;
		await invoke("cancel");
	};

	/** Asks the user before going on with `action`. */
	#ask(text: string, action: string) {
		// There is room for one question
		this.question?.answer(false);
		return new Promise<boolean>((resolve) => {
			const answer = (yes: boolean) => {
				this.question = null;
				resolve(yes);
			};
			this.question = { text, action, answer };
		});
	}

	/** How many scans are neither saved nor being saved as they look now. */
	#lost() {
		return this.unsaved.filter((i) => this.#pending[i] !== this.#look(i)).length;
	}

	async #mayClose() {
		const lost = this.#lost();
		const reasons = [
			this.scanning && "A scan is running.",
			this.saving && "Files are still being saved.",
			lost && `Scans not saved: ${lost}.`,
		].filter(Boolean);
		if (!reasons.length) return true;
		return this.#ask(`${reasons.join("\n")}\nClosing the app now loses this work.`, "Close");
	}

	/** Saves the cropped scans as they look on screen, also while others are being scanned. */
	save = async () => {
		this.saving = true;
		this.saveError = "";
		const [strip, place] = [this.#strip, this.#place()];
		const where = { name: this.name.trim(), page: this.page, row: this.row };
		strip.places.push(place);
		let written = false;
		try {
			// The last crop may not be measured yet
			await Promise.all(this.cropped.map((i) => this.measure(i)));
			const looks = this.cropped.map((i) => [i, this.scans[i], this.#look(i)] as const);
			for (const [i, , look] of looks) this.#pending[i] = look;
			const request = {
				...where,
				filmStock: this.filmStock.trim(),
				film: this.film,
				frames: this.cropped.map((i) => ({
					index: i,
					turns: this.turns[i] ?? 0,
					crop: { ...this.crops[i] },
					levels: this.levels(i),
				})),
			};
			const existing = await invoke<string[]>("save", { ...request, replace: false });
			if (existing.length) {
				const text = `These files already exist:\n${existing.join("\n")}`;
				if (!(await this.#ask(text, "Replace"))) return;
				await invoke("save", { ...request, replace: true });
			}
			for (const [i, scan, look] of looks) {
				// It may have been rescanned meanwhile
				if (this.scans[i] === scan) this.saved[i] = look;
			}
			written = looks.length > 0;
		} catch (e) {
			this.saveError = `Saving failed: ${e}`;
		} finally {
			if (!written) {
				strip.places.splice(strip.places.indexOf(place), 1);
				// The strip may have left while this was running
				if (!strip.places.includes(place) && strip.next === this.#place()) this.row!--;
			}
			this.saving = false;
			this.#pending = [];
		}
	};

	eject = async () => {
		if (!this.status?.loaded || this.scanning || this.ejecting) return;
		this.ejecting = true;
		try {
			const lost = this.#lost();
			const text = `Scans not saved: ${lost}. Ejecting the strip discards them.`;
			if (lost && !(await this.#ask(text, "Eject"))) return;
			await invoke("eject");
		} catch (e) {
			this.error = String(e);
		} finally {
			this.ejecting = false;
		}
		await this.#poll();
	};
}

export const app = new App();
