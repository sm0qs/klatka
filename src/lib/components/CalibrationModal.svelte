<script lang="ts">
	import { app } from "../state.svelte";
	import Thumbnail from "./Thumbnail.svelte";

	let dialog = $state<HTMLDialogElement>();
	let title = $state<HTMLHeadingElement>();

	$effect(() => {
		const shouldOpen = app.calibrationOpen && !!app.thumbnail && !!app.calibration;
		if (shouldOpen && !dialog?.open) {
			dialog?.showModal();
			title?.focus();
		} else if (!shouldOpen && dialog?.open) dialog.close();
		if (app.calibrationOpen && !shouldOpen) app.calibrationOpen = false;
	});
</script>

{#if app.calibrationOpen && app.thumbnail && app.calibration}
	<div class="backdrop">
		<dialog bind:this={dialog} aria-modal="true" aria-labelledby="title" onclose={() => (app.calibrationOpen = false)}>
			<header>
				<div>
					<h2 id="title" bind:this={title} tabindex="-1">Calibrate exposure</h2>
					<p>Adjust the selection only around the dark vertical gap between frames. White top/bottom film-edge bands are cropped out and are not calibration targets.</p>
				</div>
			</header>
			<div class="preview">
				<Thumbnail thumbnail={app.thumbnail} calibrationMode />
			</div>
			<footer>
				<span>Drag inside the selection to move; drag an edge or corner to resize. Tab to a control, then use arrow keys for fine adjustments.</span>
				<button class="primary" onclick={() => dialog?.close()}>Use calibration</button>
			</footer>
		</dialog>
	</div>
{/if}

<style>
	.backdrop {
		position: fixed;
		z-index: 10;
		inset: 0;
		display: grid;
		place-items: center;
		padding: 1rem;
		background: rgb(0 0 0 / 0.65);
	}

	dialog {
		display: grid;
		grid-template-rows: auto minmax(0, 1fr) auto;
		gap: 1rem;
		width: min(110rem, 96vw);
		height: min(64rem, 92vh);
		padding: 1rem;
		border: 1px solid var(--border);
		border-radius: 8px;
		background: var(--panel);
		box-shadow: 0 1rem 4rem rgb(0 0 0 / 0.3);
	}

	dialog::backdrop {
		background: transparent;
	}

	header,
	footer {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 1rem;
	}

	h2,
	p {
		margin: 0;
	}

	h2 {
		font-size: 1.1rem;
	}

	p,
	footer span {
		color: var(--muted);
	}

	.preview {
		min-width: 0;
		min-height: 0;
		padding: 0.75rem;
		border: 1px solid var(--border);
		border-radius: 4px;
		background: var(--canvas);
	}

	@media (max-width: 36rem) {
		dialog {
			gap: 0.65rem;
			padding: 0.65rem;
		}

		footer {
			align-items: flex-end;
		}
	}
</style>
