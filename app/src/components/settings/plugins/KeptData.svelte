<script lang="ts">
  /** "Data of removed plugins": what stayed after an uninstall, its size, and Delete. Nothing when there is none. */
  import { Button } from '@/components/ui/button';
  import ActionDialog from '@/components/common/ActionDialog.svelte';
  import { toContractError } from '@/lib/contract/client';
  import { pluginsApi, type PluginKeptItem } from '@/lib/contract/plugins';
  import { fmtSize } from '@/lib/format';
  import { privateOf, rowName } from '@/lib/pluginPackages';
  import { pluginPackages } from '@/lib/stores/pluginPackages.svelte';
  import { plugins } from '@/lib/stores/plugins.svelte';
  import { toast } from '@/lib/stores/toast.svelte';

  let open = $state(false);
  let item = $state.raw<PluginKeptItem | null>(null);
  const nameOf = (id: string) => rowName(plugins.rows, id);
  const own = (id: string) => privateOf(pluginPackages.keys, id).own_id;

  async function remove() {
    const it = item!;
    // What deletes it does not ask in the system's dialog: this one is the question.
    pluginPackages.kept = await pluginsApi.deleteKept(it.id).then((d) => (Array.isArray(d.items) ? d.items : []), (e) => {
      throw toContractError(e);
    });
    toast('success', `The data of ${nameOf(it.id)} is deleted`);
  }
</script>

{#if pluginPackages.here && pluginPackages.kept.length}
  <section class="grid gap-2" aria-labelledby="plugins-kept-t" data-kept>
    <h3 id="plugins-kept-t" class="text-[13px] font-medium">Data of removed plugins</h3>
    <ul class="m-0 grid list-none gap-1 p-0">
      {#each pluginPackages.kept as k (k.id)}
        <li class="flex flex-wrap items-center gap-x-3 gap-y-1 text-[13px]">
          <span class="min-w-0 flex-1 basis-48 break-words">{nameOf(k.id)}{#if own(k.id)}{' '}<span class="mono text-muted-foreground text-[12px]">{own(k.id)}</span>{/if} <span class="text-muted-foreground text-[12px]">{fmtSize(k.bytes)}</span></span>
          <Button size="sm" variant="ghost" class="pointer-coarse:min-h-11" aria-label="Delete the data of {nameOf(k.id)}" onclick={() => { item = k; open = true; }}>Delete…</Button>
        </li>
      {/each}
    </ul>
  </section>
{/if}
<ActionDialog bind:open title="Delete the data of {item ? nameOf(item.id) : ''}?" description="What it saved on this PC is gone for good." confirmLabel="Delete" busyLabel="Deleting…" destructive onconfirm={remove} />
