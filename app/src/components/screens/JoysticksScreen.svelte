<script lang="ts">
  /**
   * Devices > Joysticks (the plugin Joystick slots, experimental): one row per joystick slot of the
   * channel, against the order the user saved as good, and the console lines that put the binds
   * back, to copy. The words are in lib/joysticks.ts; Rust compares.
   *
   * Read when the page opens, when the window comes back, and when the game starts a new session:
   * the app's own game status says it runs (then once more, when it has named its sticks), or Live
   * telemetry's Game.log reader saw a new file. No timer of its own reads again and again.
   */
  import { untrack } from 'svelte';
  import * as Card from '@/components/ui/card';
  import { Button } from '@/components/ui/button';
  import { Skeleton } from '@/components/ui/skeleton';
  import ConfirmButton from '@/components/common/ConfirmButton.svelte';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import CircleCheck from '@lucide/svelte/icons/circle-check';
  import CircleDashed from '@lucide/svelte/icons/circle-dashed';
  import Copy from '@lucide/svelte/icons/copy';
  import Info from '@lucide/svelte/icons/info';
  import RefreshCw from '@lucide/svelte/icons/refresh-cw';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import { toContractError } from '@/lib/contract/client';
  import { joysticksApi, type JoystickSlots } from '@/lib/contract/joysticks';
  import { SETTLE_MS, SIMPLE_WAY, TEXT, bindsText, blockLines, flightRows, headline, howTo, rowState, saveAction, sources, stickName } from '@/lib/joysticks';
  import { offersCopy } from '@/lib/settingsBackup';
  import JoystickCopyOffer from './JoystickCopyOffer.svelte';
  import { app } from '@/lib/stores/app.svelte';
  import { telemetry } from '@/lib/stores/telemetry.svelte';
  import { toast } from '@/lib/stores/toast.svelte';

  let view = $state.raw<JoystickSlots | null>(null);
  let error = $state<string | null>(null);
  let busy = $state(false);

  const key = $derived(app.targetKey);
  const running = $derived(!!app.channel?.game_running);
  /** Goes up when Live telemetry's reader finds a new Game.log (only while that is on). */
  const newLogs = $derived(telemetry.gamelog?.rotations ?? 0);
  const rows = $derived(Array.isArray(view?.rows) ? view.rows : []);
  const flight = $derived(view ? flightRows(view) : []);
  const head = $derived(view ? headline(view) : null);
  const blocks = $derived(view ? blockLines(view) : []);
  const from = $derived(view ? sources(view) : null);
  const save = $derived(view ? saveAction(view) : null);

  let seq = 0;
  async function load() {
    const t = app.target;
    if (!t) return;
    const mine = ++seq;
    try {
      const v = await joysticksApi.read(t);
      if (mine !== seq) return;
      view = v;
      error = null;
    } catch (e) {
      if (mine === seq) error = toContractError(e).message;
    }
  }

  let shownKey = '';
  $effect(() => {
    const k = key;
    void newLogs;
    const again = running;
    if (!k) return;
    untrack(() => {
      if (k !== shownKey) view = null;
      shownKey = k;
      void load();
    });
    if (!again) return;
    const once = setTimeout(() => void load(), SETTLE_MS);
    return () => clearTimeout(once);
  });
  function onShow() {
    if (document.visibilityState === 'visible') void load();
  }

  async function saveOrder() {
    const t = app.target;
    if (!t || !view || busy) return;
    busy = true;
    // A read on its way would show the order as not saved.
    seq++;
    try {
      view = await joysticksApi.save(t, view.stamp);
      error = null;
      toast('success', 'Saved this order as good');
    } catch (e) {
      toast('error', 'The order was not saved', toContractError(e).message);
      void load();
    } finally {
      busy = false;
    }
  }

  async function copy(text: string) {
    try {
      await navigator.clipboard.writeText(text);
      toast('success', 'Copied');
    } catch {
      toast('error', 'The clipboard is not available here');
    }
  }

  const ICON = { success: CircleCheck, warning: TriangleAlert, info: Info, muted: CircleDashed, destructive: TriangleAlert } as const;
  const COLOUR = { success: 'text-success', warning: 'text-warning', info: 'text-info', muted: 'text-muted-foreground', destructive: 'text-destructive' } as const;
</script>

<svelte:window onfocus={onShow} />
<svelte:document onvisibilitychange={onShow} />

<div class="grid max-w-[900px] gap-3" data-joysticks={view?.state}>
  <p class="text-muted-foreground max-w-[90ch] text-[12.5px]">{TEXT.about}</p>

  {#if error}<p class="text-destructive text-[12.5px]" role="alert">{error}</p>{/if}

  {#if !app.target}
    <p class="text-[13px]" role="status">Pick a game channel first.</p>
  {:else if !view || !head || !from || !save}
    {#if !error}<Skeleton class="h-40 w-full" />{/if}
  {:else}
    {const Icon = $derived(ICON[head.tone])}
    <Card.Root size="sm">
      <Card.Content class="grid gap-2.5">
        <div class="flex items-start gap-2.5">
          <Icon class="mt-0.5 size-5 shrink-0 {COLOUR[head.tone]}" aria-hidden="true" />
          <div class="grid min-w-0 flex-1 gap-1" role="status">
            <h2 class="text-[15px] font-semibold text-balance">{head.title}</h2>
            {#each head.lines as l (l)}<p class="max-w-[85ch] text-[13px]">{l}</p>{/each}
          </div>
          <Button size="sm" variant="outline" class="pointer-coarse:min-h-11" onclick={() => void load()}><RefreshCw aria-hidden="true" /> Check again</Button>
        </div>
        {#if blocks.length}
          <ul class="grid max-w-[85ch] list-disc gap-1 pl-11 text-[13px]" data-joystick-blocks>
            {#each blocks as b (b)}<li>{b}</li>{/each}
          </ul>
          <p class="max-w-[85ch] pl-7.5 text-[13px]">{SIMPLE_WAY}</p>
        {/if}
        {#if view.commands.length}
          <div class="grid gap-2 pl-7.5" data-joystick-commands>
            <div class="bg-muted/50 flex items-center gap-3 rounded-md border px-3 py-2">
              <ol class="mono grid min-w-0 flex-1 gap-1 text-[13px] select-text">
                {#each view.commands as c, i (i)}<li>{c}</li>{/each}
              </ol>
              <Button size="sm" class="pointer-coarse:min-h-11" onclick={() => void copy(view?.commands.join('\n') ?? '')}><Copy aria-hidden="true" /> Copy</Button>
            </div>
            <p class="max-w-[85ch] text-[13px]">{howTo(view.commands.length)}</p>
            <p class="max-w-[85ch] text-[13px]"><strong class="font-semibold">{TEXT.saves}</strong> {TEXT.after}</p>
          </div>
        {/if}
        {#if offersCopy(view)}<JoystickCopyOffer {view} />{/if}
        {#if view.saved_unreadable}<p class="text-warning pl-7.5 text-[13px]">{TEXT.unreadable}</p>{/if}
      </Card.Content>
    </Card.Root>

    {#if rows.length}
      <div class="bg-card overflow-x-auto rounded-lg border">
        <table class="w-full min-w-[34rem] text-left text-[13px]">
          <caption class="sr-only">Joystick slots on {view.channel.channel}</caption>
          <thead class="text-muted-foreground text-[12px]">
            <tr class="border-b">
              <th scope="col" class="w-16 px-3 py-2 font-medium">Slot</th>
              <th scope="col" class="px-3 py-2 font-medium">Stick now</th>
              <th scope="col" class="w-24 px-3 py-2 font-medium">Binds</th>
              <th scope="col" class="px-3 py-2 font-medium">Saved as good</th>
              <th scope="col" class="w-52 px-3 py-2 font-medium">State</th>
            </tr>
          </thead>
          <tbody>
            {#each rows as r (r.slot)}
              {const s = $derived(rowState(r))}
              <tr class="border-b last:border-b-0" data-slot-state={r.state}>
                <th scope="row" class="mono px-3 py-2 font-medium">js{r.slot}</th>
                <td class="px-3 py-2 break-words">{#if r.now}{stickName(r.now, rows)}{:else}<span class="text-muted-foreground">No stick</span>{/if}</td>
                <td class="px-3 py-2 whitespace-nowrap tabular-nums">{bindsText(r.binds)}</td>
                <td class="px-3 py-2 break-words">{#if r.saved}{stickName(r.saved, rows)}{:else}<span class="text-muted-foreground">Nothing saved</span>{/if}</td>
                <td class="px-3 py-2"><ToneBadge tone={s.tone} label={s.label} /></td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {/if}

    <div class="flex flex-wrap items-center gap-x-3 gap-y-1">
      {#if save.ask && save.can}
        <ConfirmButton size="sm" variant="outline" class="pointer-coarse:min-h-11" confirmLabel={TEXT.replace} disabled={busy} onconfirm={() => void saveOrder()}>{save.label}</ConfirmButton>
      {:else}
        <Button size="sm" variant={view.state === 'no_saved_order' || view.state === 'followed' ? 'default' : 'outline'} class="pointer-coarse:min-h-11" disabled={!save.can || busy} aria-describedby="joystick-save-note" onclick={() => void saveOrder()}>{save.label}</Button>
      {/if}
      <p id="joystick-save-note" class="text-muted-foreground min-w-0 flex-1 basis-72 text-[12.5px]">{save.can ? TEXT.saveWhen : TEXT.cannotSave}</p>
    </div>

    {#if flight.length}
      <section class="grid gap-1.5" aria-labelledby="joystick-flight" data-joystick-flight>
        <h2 id="joystick-flight" class="text-[13px] font-medium">Flight controls</h2>
        <p class="text-muted-foreground max-w-[90ch] text-[12.5px]">{TEXT.flight}</p>
        <div class="bg-card overflow-x-auto rounded-lg border">
          <table class="w-full min-w-[40rem] text-left text-[13px]" aria-labelledby="joystick-flight">
            <thead class="text-muted-foreground text-[12px]">
              <tr class="border-b">
                <th scope="col" class="px-3 py-2 font-medium">Move</th>
                <th scope="col" class="w-16 px-3 py-2 font-medium">Slot</th>
                <th scope="col" class="px-3 py-2 font-medium">Control</th>
                <th scope="col" class="w-20 px-3 py-2 font-medium">Inverted</th>
                <th scope="col" class="w-28 px-3 py-2 font-medium">Full input at</th>
                <th scope="col" class="w-32 px-3 py-2 font-medium">From</th>
              </tr>
            </thead>
            {#each flight as f (f.move)}
              <tbody class="border-b last:border-b-0" data-move={f.move}>
                {#each f.lines as l, i (i)}
                  <tr>
                    {#if i === 0}<th scope="rowgroup" rowspan={f.lines.length} class="px-3 py-2 align-top font-medium">{f.label}</th>{/if}
                    <td class="mono px-3 py-2">{l.slot}</td>
                    <td class="px-3 py-2 break-words">{l.control}</td>
                    <td class="px-3 py-2">{l.inverted}</td>
                    <td class="px-3 py-2 tabular-nums">{l.full}</td>
                    <td class="text-muted-foreground px-3 py-2 whitespace-nowrap">{l.from}</td>
                  </tr>
                {:else}
                  <tr>
                    <th scope="row" class="px-3 py-2 font-medium">{f.label}</th>
                    <td colspan="5" class="text-muted-foreground px-3 py-2">{TEXT.notOnStick}</td>
                  </tr>
                {/each}
              </tbody>
            {/each}
          </table>
        </div>
        <p class="text-muted-foreground max-w-[90ch] text-[12.5px]">{TEXT.flightNote}</p>
      </section>
    {/if}

    <section class="text-muted-foreground grid gap-1 text-[12.5px]" aria-labelledby="joystick-sources">
      <h2 id="joystick-sources" class="text-foreground text-[13px] font-medium">What this is based on</h2>
      <ul class="list-disc pl-5">
        {#each from.known as k (k)}<li>{k}</li>{/each}
      </ul>
      {#if from.guessed.length}
        <p>What the app cannot see:</p>
        <ul class="list-disc pl-5">
          {#each from.guessed as g (g)}<li>{g}</li>{/each}
        </ul>
      {/if}
      <p>{TEXT.reads}</p>
    </section>
  {/if}
</div>
