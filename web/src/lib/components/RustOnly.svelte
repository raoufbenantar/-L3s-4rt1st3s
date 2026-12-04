<script lang="ts">
	let { what }: { what: string } = $props();
</script>

<div class="card pad note">
	<strong>{what} : backend Rust requis.</strong>
	<p class="muted">Le serveur de référence Python ne propose pas cette fonction. Lancez <code class="mono">make rust-demo</code> pour l’utiliser.</p>
</div>

<style>
	.note {
		padding: 1rem 1.2rem;
		border-left: 3px solid var(--amber);
	}
	p {
		margin: 0.3rem 0 0;
	}
</style>
