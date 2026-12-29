<script lang="ts">
	import { shortcut } from "../shortcuts";
	import { app } from "../state.svelte";

	const keys = [
		["← →", "Previous / next frame"],
		["Shift+← →", "Move the scan area"],
		["X", "Switch the frame off / on"],
		["R", "Rotate right"],
		["Shift+R", "Rotate left"],
		["S", "Scan enabled frames"],
		["C", "Next film type"],
		["Ctrl+scroll", "Zoom; scroll to look around"],
		["Esc", "Cancel the scan"],
		["Ctrl+Z / ⌘Z", "Undo the last frame edit"],
		["E", "Eject"],
		["?", "Show / hide this help"],
	];

	let dialog: HTMLDialogElement;

	function keydown(e: KeyboardEvent) {
		if (app.question || app.calibrationOpen) return;
		if (e.target instanceof HTMLInputElement && e.target.type !== "checkbox") {
			// Typing; these give the keys back to the shortcuts
			if (e.key === "Enter" || e.key === "Escape") e.target.blur();
			return;
		}
		if (e.key === "?") {
			if (dialog.open) dialog.close();
			else dialog.showModal();
		} else if (!dialog.open) {
			// While open, Esc closes the help instead of cancelling the scan
			shortcut(e);
		}
	}
</script>

<svelte:window onkeydown={keydown} />

<dialog bind:this={dialog} aria-label="Keyboard shortcuts">
	<dl>
		{#each keys as [key, action] (key)}
			<dt><kbd>{key}</kbd></dt>
			<dd>{action}</dd>
		{/each}
	</dl>
</dialog>

<style>
	dialog {
		padding: 1.25rem;
		border: 1px solid var(--border);
		border-radius: 8px;
		background: var(--panel);
		color: var(--text);
	}

	dl {
		display: grid;
		grid-template-columns: auto auto;
		gap: 0.5rem 1.25rem;
		margin: 0;
	}

	dd {
		margin: 0;
		color: var(--muted);
	}

	kbd {
		font: inherit;
		font-weight: 600;
	}
</style>
