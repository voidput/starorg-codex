<script lang="ts">
  /** Which access token a private patch repository needs, and where it is kept (spec patch-repos). */
  let { id }: { id: string } = $props();
</script>

<p {id} class="text-muted-foreground text-[12px]">
  Use a fine-grained GitHub token for this repository only, with the permission Contents: Read-only. It is kept in your system's keyring, or in a private file when there is none, and sent to GitHub only.
</p>
