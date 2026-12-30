<script lang="ts">
	import { app } from "../state.svelte";
	import FrameList from "./FrameList.svelte";
	import ProgressPanel from "./ProgressPanel.svelte";
</script>

<aside>
	<section class="status">
		<p>
			<span class={["dot", { on: app.status?.connected }]}></span>
			{#if !app.status}
				Checking scanner…
			{:else if app.status.connected}
				Coolscan V ED connected
			{:else}
				Scanner not connected
			{/if}
		</p>
		{#if app.status?.connected}
			<p>
				<span class={["dot", { on: app.status.loaded }]}></span>
				{app.status.loaded ? "Film loaded" : "No film loaded"}
			</p>
		{/if}
	</section>

	<section class="settings">
		<label>
			Film type
			<select bind:value={app.film} title="C">
				<option value="negative">Colour negative</option>
				<option value="mono">B&amp;W negative</option>
				<option value="positive">Positive</option>
			</select>
		</label>
		<label>
			Resolution
			<select bind:value={app.resolution} disabled={app.scanning}>
				{#each [4000, 2000, 1333, 1000] as dpi (dpi)}
					<option value={dpi}>{dpi} dpi</option>
				{/each}
			</select>
		</label>
		<label class="check">
			<input
				type="checkbox"
				bind:checked={app.clean}
				disabled={app.scanning || app.film === "mono"}
			/>
			Remove dust
		</label>
	</section>

	<section class="actions">
		<button
			class={["scan", { wide: !app.changed.length || !app.scans.some(Boolean) }]}
			title="S"
			onclick={app.scan}
			disabled={!app.status?.loaded || !app.enabled.length || app.scanning || app.ejecting}
		>
			Scan
		</button>
		{#if app.changed.length && app.scans.some(Boolean)}
			<button
				class="rescan"
				onclick={app.rescan}
				disabled={!app.status?.loaded || app.scanning || app.ejecting}
			>
				Rescan changed
			</button>
		{/if}
		<button title="Esc" onclick={app.cancel} disabled={!app.scanning || app.cancelling}>
			{app.cancelling ? "Cancelling…" : "Cancel"}
		</button>
		<button
			title="E"
			onclick={app.eject}
			disabled={!app.status?.loaded || app.scanning || app.ejecting}
		>
			Eject
		</button>
		<button
			class="wide"
			onclick={() => (app.adjusting = true)}
			disabled={!app.adjustable || app.scanning || app.ejecting}
		>
			Adjust film base
		</button>
		<button class="wide" title="Ctrl+Z / ⌘Z" onclick={() => app.undo()} disabled={!app.canUndo}>
			Undo
		</button>
	</section>

	<section class="actions">
		<label>
			Page prefix
			<input bind:value={app.name} placeholder="NR" />
		</label>
		<label>
			Page number
			<input
				type="number"
				min="0"
				max="999"
				bind:value={app.page}
				oninput={() => (app.row = 1)}
			/>
		</label>
		<label class="wide">
			Film stock
			<input bind:value={app.filmStock} placeholder="AGFA XRG 100" />
		</label>
		<label class="wide">
			Row
			<input type="number" min="1" bind:value={app.row} />
		</label>
		<button
			class="primary wide"
			onclick={app.save}
			disabled={!app.cropped.length ||
				!app.name.trim() ||
				app.page === null ||
				!app.row ||
				app.saving ||
				app.ejecting}
		>
			{app.saving ? "Saving…" : "Save"}
		</button>
	</section>

	<FrameList />
	<ProgressPanel />
</aside>

<style>
	aside {
		display: flex;
		flex-direction: column;
		gap: 1rem;
		padding: 1rem;
		overflow-y: auto;
		border-right: 1px solid var(--border);
		background: var(--panel);
	}

	section {
		display: flex;
		flex-direction: column;
		gap: 0.5rem;
	}

	p {
		margin: 0;
	}

	.dot {
		display: inline-block;
		width: 0.6rem;
		height: 0.6rem;
		margin-right: 0.4rem;
		border-radius: 50%;
		background: var(--bad);
	}

	.dot.on {
		background: var(--good);
	}

	label {
		display: grid;
		gap: 0.25rem;
	}

	.check {
		grid-template-columns: auto 1fr;
		align-items: center;
	}

	.actions {
		display: grid;
		grid-template-columns: 1fr 1fr;
	}

	input {
		min-width: 0;
	}

	.wide {
		grid-column: span 2;
	}

	.scan,
	.rescan {
		font-weight: 600;
	}

	.scan {
		border-color: var(--scan-bg);
		background: var(--scan-bg);
		color: var(--scan-text);
	}

	.rescan {
		border-color: var(--rescan-bg);
		background: var(--rescan-bg);
		color: var(--rescan-text);
	}
</style>
