import type { Film } from "./film";
import { app } from "./state.svelte";

const FILMS: Film[] = ["negative", "mono", "positive"];

const actions: Record<string, () => void> = {
	arrowleft: () => app.step(-1),
	arrowright: () => app.step(1),
	"shift+arrowleft": () => app.move(-1),
	"shift+arrowright": () => app.move(1),
	x: () => app.toggle(),
	r: () => app.rotate(1),
	"shift+r": () => app.rotate(-1),
	s: () => app.scan(),
	e: () => app.eject(),
	escape: () => app.cancel(),
	c: () => (app.film = FILMS[(FILMS.indexOf(app.film) + 1) % FILMS.length]),
};

export function shortcut(e: KeyboardEvent) {
	if ((e.ctrlKey || e.metaKey) && !e.shiftKey && e.key.toLowerCase() === "z") {
		e.preventDefault();
		if (!e.repeat) app.undo();
		return;
	}
	if (e.ctrlKey || e.altKey || e.metaKey) return;
	const action = actions[(e.shiftKey ? "shift+" : "") + e.key.toLowerCase()];
	if (!action) return;
	// Keeps a focused list from changing its value
	e.preventDefault();
	// Only the arrows repeat while held
	if (!e.repeat || e.key.startsWith("Arrow")) action();
}
