<script lang="ts">
	import { app } from "../state.svelte";
</script>

{#if app.question}
	{@const { text, action, answer } = app.question}
	<dialog {@attach (dialog) => dialog.showModal()} oncancel={() => answer(false)}>
		<p>{text}</p>
		<div>
			<button onclick={() => answer(false)}>Cancel</button>
			<button class="primary" onclick={() => answer(true)}>{action}</button>
		</div>
	</dialog>
{/if}

<style>
	dialog {
		padding: 1.25rem;
		border: 1px solid var(--border);
		border-radius: 8px;
		background: var(--panel);
		color: var(--text);
	}

	p {
		margin: 0 0 1rem;
		white-space: pre-line;
	}

	div {
		display: flex;
		justify-content: flex-end;
		gap: 0.5rem;
	}
</style>
