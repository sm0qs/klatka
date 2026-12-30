<script lang="ts">
	import Controls from "../lib/components/Controls.svelte";
	import FilmBase from "../lib/components/FilmBase.svelte";
	import Question from "../lib/components/Question.svelte";
	import Shortcuts from "../lib/components/Shortcuts.svelte";
	import StripBand from "../lib/components/StripBand.svelte";
	import Workspace from "../lib/components/Workspace.svelte";
	import { app } from "../lib/state.svelte";

	$effect(() => app.watch());
</script>

<main>
	<Controls />
	<Workspace />
	<StripBand />
</main>

<Shortcuts />
{#if app.adjusting && app.thumbnail}
	<FilmBase thumbnail={app.thumbnail} />
{/if}
<Question />

<style>
	:global(:root) {
		color-scheme: light dark;
		--bg: #f4f4f2;
		--panel: #ffffff;
		--canvas: #d9d9d6;
		--text: #1d1d1f;
		--muted: #6e6e73;
		--border: #d2d2d0;
		--accent: #0a66d8;
		--accent-soft: rgb(10 102 216 / 0.15);
		--good: #1e8e3e;
		--bad: #d0312d;
		--warning: #c77b00;
		--scan-bg: #18733a;
		--scan-text: #fff;
		--rescan-bg: #f0ad3d;
		--rescan-text: #271900;
	}

	@media (prefers-color-scheme: dark) {
		:global(:root) {
			--bg: #1b1b1d;
			--panel: #232326;
			--canvas: #111113;
			--text: #e8e8ea;
			--muted: #9a9aa0;
			--border: #3a3a3e;
			--accent: #4c9bff;
			--accent-soft: rgb(76 155 255 / 0.2);
			--good: #4cc16b;
			--bad: #ff6b63;
			--warning: #f2b84b;
			--scan-bg: #4cc16b;
			--scan-text: #102b18;
			--rescan-bg: #f2b84b;
			--rescan-text: #2a1b00;
		}
	}

	:global(html, body) {
		margin: 0;
		height: 100%;
		background: var(--bg);
		color: var(--text);
		font-family: system-ui, sans-serif;
		font-size: 14px;
	}

	:global(*) {
		user-select: none;
		-webkit-user-select: none;
	}

	:global(button, select, input) {
		font: inherit;
	}

	:global(button) {
		padding: 0.35rem 0.7rem;
		border: 1px solid var(--border);
		border-radius: 4px;
		background: var(--panel);
		color: var(--text);
		cursor: pointer;
	}

	:global(button:disabled) {
		opacity: 0.45;
		cursor: default;
	}

	:global(button.primary:not(:disabled)) {
		border-color: var(--accent);
		background: var(--accent);
		color: #fff;
	}

	main {
		display: grid;
		grid-template-columns: minmax(16rem, 20rem) 1fr;
		grid-template-rows: 1fr auto;
		height: 100vh;
	}

	main > :global(:first-child) {
		grid-row: 1 / span 2;
	}
</style>
