<script lang="ts">
	import { app } from "../state.svelte";

	const progress = $derived(app.scanning ? app.progress : null);
	const done = $derived(progress ? app.queue.indexOf(progress.frame) : 0);
</script>

<section aria-live="polite">
	{#if app.previewing}
		<h2>Preview</h2>
		<p>Finding frames…</p>
		<progress></progress>
	{/if}
	{#if progress}
		<h2>Scan {done + 1} of {app.queue.length}</h2>
		<p>
			Frame {progress.frame + 1}: {progress.step}
			{progress.step === "scanning" ? `${progress.percent}%` : "…"}
		</p>
		<progress max={app.queue.length} value={done + progress.percent / 100}></progress>
	{/if}
	{#if app.scanned.length && !app.unsaved.length}
		<p>All scans saved in klatka in your pictures folder.</p>
	{/if}
	{#if app.saveError}
		<p class="error">{app.saveError}</p>
	{/if}
	{#if app.error}
		<p class="error">{app.error}</p>
	{/if}
</section>

<style>
	section {
		display: flex;
		flex-direction: column;
		gap: 0.4rem;
		margin-top: auto;
	}

	h2,
	p {
		margin: 0;
	}

	h2 {
		font-size: 1.4rem;
	}

	progress {
		width: 100%;
		accent-color: var(--accent);
	}

	.error {
		white-space: pre-line;
		color: var(--bad);
	}
</style>
