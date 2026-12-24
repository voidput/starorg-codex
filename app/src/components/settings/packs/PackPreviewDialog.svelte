<script lang="ts">
  /**
   * The preview before a pack is added (v2-content-packs.md section 5): name, author, licence,
   * each item it adds (sounds with Play), what is skipped and why, and kinds this version does
   * not know. Nothing is written until Add: then the copy that was checked is installed. An
   * installed copy of the same id is replaced only after its own tick box.
   */
  import Play from '@lucide/svelte/icons/play';
  import ActionDialog from '@/components/common/ActionDialog.svelte';
  import { Button } from '@/components/ui/button';
  import { bytesText, installAction, packByline, previewNotes, previewRows } from '@/lib/packs';
  import { playPack } from '@/lib/packPlay';
  import { packs } from '@/lib/stores/packs.svelte';

  const p = $derived(packs.preview);
  const action = $derived(p ? installAction(p) : null);
  let playError = $state<string | null>(null);

  async function play(alert: string, sha: string) {
    if (!p) return;
    playError = null;
    try {
      await playPack(p.pack.info.id, alert, sha, p.token);
    } catch (e) {
      playError = e instanceof Error ? e.message : String(e);
    }
  }
</script>

{#if p && action}
  <ActionDialog
    bind:open={() => packs.preview !== null, (v) => { if (!v) void packs.cancel(); }}
    title="Add {p.pack.info.name}?"
    description="What this pack holds, as checked. Nothing is written until you add it."
    confirmLabel={action.label}
    busyLabel="Adding…"
    ack={action.kind === 'replace' ? `Replace the installed ${p.installed}` : null}
    disabledReason={action.kind === 'same' ? action.note : null}
    onconfirm={() => packs.install(action.kind === 'replace')}
  >
    <div class="grid gap-1 text-[12.5px]" data-pack-preview>
      <p><span class="font-semibold">{p.pack.info.name}</span> <span class="text-muted-foreground">{packByline(p.pack)} · {bytesText(p.bytes)} · from a {p.origin}</span></p>
      {#if p.pack.info.about}<p>{p.pack.info.about}</p>{/if}
      {#if !p.pack.info.author || !p.pack.info.license}
        <p class="text-muted-foreground">{!p.pack.info.author && !p.pack.info.license ? 'No author or licence given.' : !p.pack.info.author ? 'No author given.' : 'No licence given.'}</p>
      {/if}
    </div>
    <ul class="grid max-h-64 gap-0.5 overflow-y-auto rounded-md border p-2 text-[12.5px]" aria-label="What it adds">
      {#each previewRows(p.pack) as r (r.kind + r.label + r.sha256)}
        <li class="flex items-center gap-2 pointer-coarse:min-h-11">
          {#if r.alert}
            <Button variant="ghost" size="icon-xs" class="pointer-coarse:size-11" aria-label="Play {r.label}" title="Play" onclick={() => void play(r.alert!, r.sha256)}><Play aria-hidden="true" /></Button>
          {:else}
            <span class="inline-block w-6" aria-hidden="true"></span>
          {/if}
          <span class="min-w-0 flex-1 truncate">{r.label}</span>
          <span class="text-muted-foreground shrink-0">{r.detail}</span>
        </li>
      {/each}
    </ul>
    {#if playError}<p role="status" class="text-warning text-[12px]">It did not play: {playError}</p>{/if}
    {#if action.kind === 'replace'}<p class="text-[12.5px]">{action.note}</p>{/if}
    <ul class="text-muted-foreground grid gap-0.5 text-[12px]">
      {#each previewNotes(p) as n, i (i)}<li class={n.startsWith('Skipped') ? 'text-warning' : ''}>{n}</li>{/each}
    </ul>
  </ActionDialog>
{/if}
