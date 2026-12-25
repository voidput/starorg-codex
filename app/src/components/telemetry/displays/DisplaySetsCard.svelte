<script lang="ts">
  /**
   * Cockpit > Display window: the display sets (lib/displaySets.ts). Open, edit (also its name)
   * and delete one; make a new one, or from the displays that are open now and the screens set on
   * paired phones and tablets.
   */
  import Pencil from '@lucide/svelte/icons/pencil';
  import Play from '@lucide/svelte/icons/play';
  import Plus from '@lucide/svelte/icons/plus';
  import Trash from '@lucide/svelte/icons/trash-2';
  import * as Card from '@/components/ui/card';
  import { Button } from '@/components/ui/button';
  import ActionDialog from '@/components/common/ActionDialog.svelte';
  import DisplaySetDialog from './DisplaySetDialog.svelte';
  import { toContractError } from '@/lib/contract/client';
  import type { DisplayMonitors } from '@/lib/contract/telemetry';
  import { DISPLAY_MODE_LABELS } from '@/lib/display';
  import { MAX_SETS, devicesOf, deviceName, deviceStop, entriesFromDevices, freshSetId, newEntry, windowsOf, type DeviceEntry, type DisplaySet, type SetEntry, type WindowEntry } from '@/lib/displaySets';
  import { designer } from '@/lib/designer/store.svelte';
  import { displayWin } from '@/lib/stores/displayWin.svelte';
  import { displays } from '@/lib/stores/displays.svelte';
  import { lan } from '@/lib/stores/lan.svelte';
  import { toast } from '@/lib/stores/toast.svelte';

  let { mons }: { mons: DisplayMonitors | null } = $props();

  const uid = $props.id();
  let editing = $state.raw<DisplaySet | null>(null);
  let removing = $state.raw<DisplaySet | null>(null);
  $effect(() => lan.watch());
  const canSave = $derived(displayWin.open || entriesFromDevices(lan.status, () => null).length > 0);
  const full = $derived(displays.sets.length >= MAX_SETS);

  const start = (entries: SetEntry[]) => (editing = { id: freshSetId(displays.sets), name: '', entries });
  async function fromOpen() {
    try {
      const entries = await displays.openNow();
      if (entries.length) start(entries);
    } catch (e) {
      toast('error', 'Not read', toContractError(e).message);
    }
  }
  const deviceLine = (e: DeviceEntry) => `${deviceName(e, lan.status)}: ${displays.nameOf(e.screen) ?? e.screen_name ?? 'a screen'}`;
  const lineOf = (e: WindowEntry) => `${e.screen ? (displays.nameOf(e.screen) ?? `${designer.loaded ? 'missing: ' : ''}${e.screen_name ?? 'a screen'}`) : 'Classic pages'}, ${e.monitor ? (e.monitor.name ?? 'a monitor') : 'any monitor'}, ${DISPLAY_MODE_LABELS[e.mode].toLowerCase()}`;
</script>

<Card.Root aria-labelledby="{uid}-t">
  <Card.Header>
    <Card.Title id="{uid}-t">Display sets</Card.Title>
    <Card.Description>A set opens up to three displays in one click, each with its screen and monitor. Displays that are not in the set close.{#if lan.available}{' '}Paired phones and tablets in the set get their screen too.{/if}</Card.Description>
  </Card.Header>
  <Card.Content class="grid gap-3">
    {#if displays.newer}
      <p class="text-[13px]" role="status">Your sets were saved by a newer version of the app. Update the app to use them.</p>
    {:else}
      {#if displays.sets.length}
        <ul class="grid gap-2" aria-label="Display sets">
          {#each displays.sets as s (s.id)}
            <li class="flex flex-wrap items-center gap-x-3 gap-y-1.5 rounded-md border px-3 py-2">
              <div class="grid min-w-48 flex-1 gap-0.5">
                <span class="text-[13px] font-medium break-words">{s.name}</span>
                {#each windowsOf(s) as e, i (i)}<span class="text-muted-foreground text-[12px] break-words">{i + 1}: {lineOf(e)}</span>{/each}
                {#each devicesOf(s) as e (e.device)}
                  {const stop = $derived(lan.status && deviceStop(e, lan.status, displays.screensNow))}
                  <span class="text-muted-foreground text-[12px] break-words">{deviceLine(e)}{#if stop}. <span class="text-foreground">{stop.text}</span>{/if}</span>
                {/each}
              </div>
              <div class="flex items-center gap-1">
                <Button size="sm" variant="outline" aria-label="Open {s.name}" disabled={displayWin.busy} onclick={() => void displays.openSet(s)}><Play aria-hidden="true" /> Open</Button>
                <Button size="sm" variant="ghost" aria-label="Edit {s.name}" onclick={() => (editing = s)}><Pencil aria-hidden="true" /> Edit</Button>
                <Button size="icon-sm" variant="ghost" aria-label="Delete {s.name}" title="Delete" onclick={() => (removing = s)}><Trash aria-hidden="true" /></Button>
              </div>
            </li>
          {/each}
        </ul>
      {:else}
        <p class="text-muted-foreground text-[13px]">None yet.</p>
      {/if}
      <div class="flex flex-wrap items-center gap-2">
        <Button size="sm" variant="outline" disabled={full} onclick={() => start([newEntry()])}><Plus aria-hidden="true" /> New set</Button>
        <Button size="sm" variant="outline" disabled={full || !canSave} onclick={() => void fromOpen()}>Save what is open now as a set</Button>
        {#if full}<span class="text-muted-foreground text-[12px]">At most {MAX_SETS} sets.</span>{/if}
      </div>
    {/if}
  </Card.Content>
</Card.Root>

{#if editing}<DisplaySetDialog set={editing} {mons} onclose={() => (editing = null)} />{/if}
<ActionDialog
  bind:open={() => removing !== null, (v) => { if (!v) removing = null; }}
  title="Delete {removing?.name ?? 'the set'}?"
  description="The set goes. Displays that are open stay open."
  confirmLabel="Delete"
  destructive
  onconfirm={async () => {
    if (removing && !displays.deleteSet(removing.id)) throw new Error('Not saved: this window cannot store settings.');
  }}
/>
