<script lang="ts">
  /**
   * LAN view's paired devices (docs/plans/specs/telemetry-lan-view.md, stages 4 and 5), on the
   * LAN view card (LanSection: Live > Sharing and Settings > LAN view): each device's
   * name, online now, never connected (paired on the PC but no signed request from its page yet:
 * remove it and pair again) or when last seen, when and how it was paired, and Rename, Remove and its
   * "Allow actions" switch; "Remove all" under the list.
   *
   * - "Allow actions" is off when a device pairs. Turning it on asks first (that device can then
   *   press game actions while "Allow game actions" is on and the game runs); turning it off acts
   *   at once and ends the device's open sessions, so its next press is refused. Only this PC
   *   can change it: no device can.
   * - "Screens on this device": it may show screen designs (lan/screens.rs); off for a device
   *   paired before there was one, and as answered in the pairing question.
   * - "Cockpit screen", while "Screens on this device" is on: the device chooses, or a screen it
   *   opens at once (or when it comes back), once; Back there stands until it is set here again.
   *   "Open it now" sets the same one again. A pack's screen is not offered (duplicate it first).
   * - "Remove all" asks first: every device must pair again, and the secret their keys come from
   *   is replaced.
   * Every change goes through the shared LAN state (`lan`), whose answer is the new status.
   */
  import ActionDialog from '@/components/common/ActionDialog.svelte';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import { Button } from '@/components/ui/button';
  import { Input } from '@/components/ui/input';
  import type { LanDevice } from '@/lib/contract/lan';
  import { BUILTIN_DESIGNS } from '@/lib/designer/builtins/designs';
  import { readyDesigns } from '@/lib/stores/readyDesigns.svelte';
  import { designer } from '@/lib/designer/store.svelte';
  import { deviceLine, deviceState } from '@/lib/lanView';
  import { lan } from '@/lib/stores/lan.svelte';
  import { cn } from '@/lib/utils';
  import { untrack } from 'svelte';

  let { devices }: { devices: LanDevice[] } = $props();

  const uid = $props.id();
  // "Last seen" moves on by itself, once a minute.
  let now = $state(Date.now());
  $effect(() => {
    const t = setInterval(() => (now = Date.now()), 60_000);
    return () => clearInterval(t);
  });

  let editing = $state<string | null>(null);
  let draft = $state('');
  function startRename(d: LanDevice) {
    editing = d.id;
    draft = d.name;
  }
  async function saveRename(id: string) {
    const name = draft.trim();
    if (name && (await lan.rename(id, name))) editing = null;
  }

  let allowFor = $state<LanDevice | null>(null);
  let allowOpen = $state(false);
  function toggle(d: LanDevice) {
    if (d.allow_actions) {
      void lan.allowActions(d.id, false);
      return;
    }
    allowFor = d;
    allowOpen = true;
  }

  // Your own screens' names, once a device may show them.
  const anyScreens = $derived(Array.isArray(devices) && devices.some((d) => d.screens));
  $effect(() => {
    if (anyScreens) untrack(() => designer.ensure());
  });
  const known = (id: string) => designer.designs.some((x) => x.id === id) || BUILTIN_DESIGNS.some((b) => b.design.id === id);
  async function setScreen(d: LanDevice, el: HTMLSelectElement) {
    // Refused: the list shows what is set, not what was picked.
    if (!(await lan.deviceScreen(d.id, el.value || null))) el.value = d.screen ?? '';
  }

  let clearOpen = $state(false);
</script>

{#snippet flip(id: string, on: boolean, label: string, aria: string, hint: string, onflip: () => void)}
  <div class="flex items-start gap-2.5">
    <button
      type="button"
      role="switch"
      {id}
      aria-checked={on}
      aria-label={aria}
      aria-describedby="{id}-hint"
      class={cn(
        'focus-visible:ring-ring/60 relative mt-px inline-flex h-[18px] w-8 shrink-0 items-center rounded-full border border-transparent outline-none transition-colors focus-visible:ring-2',
        on ? 'bg-primary' : 'bg-input',
      )}
      onclick={onflip}
    >
      <span class={cn('bg-background block size-4 rounded-full shadow transition-transform', on ? 'translate-x-[14px]' : 'translate-x-0')}></span>
    </button>
    <label for={id} class="grid cursor-pointer gap-0.5 leading-snug">
      <span>{label}</span>
      <span id="{id}-hint" class="text-muted-foreground text-[12px]">{hint}</span>
    </label>
  </div>
{/snippet}

<div class="grid gap-2" data-lan-devices>
  <h4 class="text-[13px] font-semibold" id="{uid}-title">Paired devices</h4>
  <ul class="grid gap-2" aria-labelledby="{uid}-title">
    {#each Array.isArray(devices) ? devices : [] as d (d.id)}
      <li class="grid gap-2 rounded-md border p-2 text-[13px]">
        <div class="flex flex-wrap items-center gap-2">
          {#if editing === d.id}
            <form
              class="flex min-w-0 flex-1 flex-wrap items-center gap-2"
              onsubmit={(e) => {
                e.preventDefault();
                void saveRename(d.id);
              }}
            >
              <Input class="h-8 w-48" maxlength={32} bind:value={draft} aria-label="New name for {d.name}" />
              <Button size="sm" type="submit" disabled={!draft.trim()}>Save</Button>
              <Button size="sm" variant="ghost" type="button" onclick={() => (editing = null)}>Cancel</Button>
            </form>
          {:else}
            <span class="min-w-0 font-medium [overflow-wrap:anywhere]">{d.name}</span>
            {#if deviceState(d) === 'connected'}<ToneBadge tone="success" label="Online" />{:else if deviceState(d) === 'never'}<span class="text-muted-foreground text-[12px]">never connected</span>{/if}
            {#if d.allow_actions}<ToneBadge tone="warning" label="Actions allowed" />{/if}
            <span class="ml-auto flex flex-wrap gap-1">
              <Button size="sm" variant="outline" onclick={() => startRename(d)} aria-label="Rename {d.name}">Rename</Button>
              <Button size="sm" variant="outline" onclick={() => void lan.remove(d.id)} aria-label="Remove {d.name}">Remove</Button>
            </span>
          {/if}
        </div>
        <p class="text-muted-foreground text-[12px]">{deviceLine(d, now)}</p>
        {@render flip(`${uid}-allow-${d.id}`, d.allow_actions, 'Allow actions', `Allow actions from ${d.name}`, d.allow_actions ? 'This device can press game actions while "Allow game actions" is on and the game runs. Each press is in Activity.' : 'View only. Only this PC can turn it on.', () => toggle(d))}
        {@render flip(`${uid}-screens-${d.id}`, d.screens, 'Screens on this device', `Screens on ${d.name}`, d.screens ? 'It has a Screens tab with the ready-made screens and yours. A screen from a pack: duplicate it in the Designer first. Your balance, CrimeStat and log watches read as no data there.' : 'It shows the telemetry pages only.', () => void lan.screens(d.id, !d.screens))}
        {#if d.screens}
          <div class="ml-[42px] grid gap-1" data-device-screen>
            <label for="{uid}-screen-{d.id}">Cockpit screen</label>
            <div class="flex flex-wrap items-center gap-2">
              <select id="{uid}-screen-{d.id}" class="border-input bg-background focus-visible:ring-ring/60 h-8 max-w-full min-w-0 rounded-md border px-2 text-[13px] outline-none focus-visible:ring-2" aria-describedby="{uid}-screen-{d.id}-hint" value={d.screen ?? ''} onchange={(e) => void setScreen(d, e.currentTarget)}>
                <option value="">The device chooses</option>
                {#if d.screen && !known(d.screen)}<option value={d.screen}>{designer.loaded ? 'A screen that is not there any more' : 'Reading your screens…'}</option>{/if}
                {#if designer.designs.length}<optgroup label="Yours">{#each designer.designs as x (x.id)}<option value={x.id}>{x.name}</option>{/each}</optgroup>{/if}
                <optgroup label="Ready-made">{#each readyDesigns(d.screen) as b (b.design.id)}<option value={b.design.id}>{b.design.name}</option>{/each}</optgroup>
              </select>
              {#if d.screen}<Button size="sm" variant="outline" onclick={() => void lan.deviceScreen(d.id, d.screen)} aria-label="Open the cockpit screen on {d.name} now">Open it now</Button>{/if}
            </div>
            <span id="{uid}-screen-{d.id}-hint" class="text-muted-foreground text-[12px]">{d.screen ? (d.connected ? 'It opens there at once. The device can still go back or pick another one.' : 'It opens when the device comes back. The device can still go back or pick another one.') : 'Its own, not the one this PC shows: picked on its Screens tab.'}</span>
          </div>
        {/if}
      </li>
    {/each}
  </ul>
  <Button size="sm" variant="outline" class="w-fit" onclick={() => (clearOpen = true)}>Remove all</Button>
</div>

<ActionDialog
  bind:open={allowOpen}
  title={allowFor ? `Allow actions from ${allowFor.name}?` : 'Allow actions?'}
  description={'That device can then press game actions in your game, one tap per press, while "Allow game actions" is on and the game runs. Dangerous ones (self destruct, eject...) stay on this PC only. Turn it off here at any time: its next press is refused.'}
  confirmLabel="Allow actions"
  busyLabel="Allowing…"
  onconfirm={async () => {
    const d = allowFor;
    if (d && !(await lan.allowActions(d.id, true))) throw new Error(lan.error ?? 'Not changed.');
  }}
/>

<ActionDialog
  bind:open={clearOpen}
  title="Remove all paired devices?"
  description="Every device must pair again, and the secret their keys come from is replaced. Open pages on them stop at once."
  confirmLabel="Remove all"
  busyLabel="Removing…"
  destructive
  onconfirm={async () => {
    if (!(await lan.clear())) throw new Error(lan.error ?? 'Not removed.');
  }}
/>
