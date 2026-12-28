<script lang="ts">
  /**
   * Putting a copy of the game's settings back (Settings backup): reads what would change, says
   * what is lost, and writes only after the tick and the button. Asked for through
   * lib/stores/settingsBackup.svelte.ts; mounted once in App.svelte. Every rule is checked again in
   * Rust, with the stamp of what is shown here.
   */
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import * as Alert from '@/components/ui/alert';
  import { Button } from '@/components/ui/button';
  import { Checkbox } from '@/components/ui/checkbox';
  import { Label } from '@/components/ui/label';
  import { Skeleton } from '@/components/ui/skeleton';
  import ActionDialog from '@/components/common/ActionDialog.svelte';
  import { toContractError } from '@/lib/contract/client';
  import { settingsBackupApi, type SettingsComparison } from '@/lib/contract/settingsbackup';
  import { guard } from '@/lib/loadstate';
  import { fmtDateTime } from '@/lib/format';
  import { REASON, ackText, byKind, changeText, copyNotes, fileName, losses, notNow, restoredText, writes } from '@/lib/settingsBackup';
  import { settingsBackup } from '@/lib/stores/settingsBackup.svelte';
  import { app } from '@/lib/stores/app.svelte';
  import { toast } from '@/lib/stores/toast.svelte';

  const ask = $derived(settingsBackup.ask);
  let shown = $state.raw<SettingsComparison | null>(null);
  let error = $state<string | null>(null);
  let chosen = $state.raw<ReadonlySet<string>>(new Set());
  let choosing = $state(false);
  const runs = guard();

  async function read(keep: boolean) {
    const a = ask;
    const mine = runs.next();
    if (!a) return;
    try {
      const v = await settingsBackupApi.compare(a.from, a.into === a.from.channel.channel ? null : a.into);
      if (!mine()) return;
      shown = v;
      error = null;
      if (keep) return;
      const only = a.only?.map((p) => p.toLowerCase()) ?? null;
      chosen = new Set(v.files.map((f) => f.path).filter((p) => !only || only.includes(p.toLowerCase())));
    } catch (e) {
      if (mine()) error = toContractError(e).message;
    }
  }
  $effect(() => {
    shown = null;
    error = null;
    choosing = ask?.choose ?? false;
    if (ask) void read(false);
    else runs.drop();
  });

  const files = $derived(Array.isArray(shown?.files) ? shown.files : []);
  /** With the ticks closed only the files it is about are listed. */
  const groups = $derived(byKind(choosing ? files : files.filter((f) => chosen.has(f.path)), (f) => f.path));
  const lost = $derived(shown ? losses(shown, chosen) : []);
  const count = $derived(shown ? writes(shown, chosen).length : 0);

  function tick(paths: string[], on: boolean) {
    const next = new Set(chosen);
    for (const p of paths) {
      if (on) next.add(p);
      else next.delete(p);
    }
    chosen = next;
  }

  async function go() {
    const a = ask;
    const v = shown;
    if (!a || !v) return;
    try {
      const all = files.every((f) => chosen.has(f.path));
      const r = await settingsBackupApi.restore({ from: a.from, into: v.into === a.from.channel.channel ? null : v.into, files: all ? null : [...chosen], stamp: v.stamp });
      const before = r.before;
      settingsBackup.changed();
      void app.refresh();
      toast(r.note ? 'warning' : 'success', 'Your settings are put back', restoredText(r), before ? { label: 'Undo', run: () => settingsBackup.restore(before) } : undefined, null);
    } catch (e) {
      // The files moved on, or the game started: show them as they are now, with the reason.
      void read(true);
      settingsBackup.changed();
      throw e;
    }
  }
</script>

<ActionDialog
  bind:open={() => ask !== null, (v) => { if (!v) settingsBackup.close(); }}
  title={ask ? `Put this copy back on ${ask.into}?` : ''}
  description={shown ? `${REASON[shown.copy.reason]}, ${fmtDateTime(shown.copy.time)}${ask && ask.into !== ask.from.channel.channel ? `, from ${ask.from.channel.channel}` : ''}. Your files as they are now are copied first, so you can go back.` : 'Reading what would change.'}
  confirmLabel={count === 1 ? 'Put 1 file back' : `Put ${count} files back`}
  busyLabel="Putting back…"
  destructive={lost.length > 0}
  ack={shown && !notNow(shown, chosen) ? ackText(shown, chosen) : null}
  disabledReason={shown ? notNow(shown, chosen) : (error ? 'This copy cannot be put back now.' : 'One moment…')}
  wide
  onconfirm={go}
>
  {#if error}
    <p class="text-destructive text-[13px]" role="alert">{error}</p>
  {:else if !shown}
    <Skeleton class="h-28 w-full" />
  {:else}
    {#if ask?.note}<p class="text-[13px]">{ask.note}</p>{/if}
    {#if shown.also.length}<p class="text-[13px]">{[shown.into, ...shown.also].join(' and ')} share one settings folder, so this changes all of them.</p>{/if}
    {#each copyNotes(shown.copy) as n (n)}<p class="text-warning text-[12.5px]">{n}.</p>{/each}
    {#if lost.length}
      <Alert.Root variant="warning" data-settings-lost>
        <TriangleAlert aria-hidden="true" />
        <Alert.Title>You lose</Alert.Title>
        <Alert.Description><ul class="grid list-disc gap-1 pl-4">{#each lost as l (l)}<li>{l}</li>{/each}</ul></Alert.Description>
      </Alert.Root>
    {/if}
    <div class="grid gap-1.5">
      <div class="flex items-center justify-between gap-2">
        <h3 class="m-0 text-[13px] font-medium">Files</h3>
        <Button size="xs" variant="ghost" aria-expanded={choosing} onclick={() => (choosing = !choosing)}>{choosing ? 'Show less' : 'Choose files…'}</Button>
      </div>
      <ul class="m-0 grid max-h-64 list-none gap-1 overflow-y-auto p-0 text-[12.5px]" aria-label="Files of this copy">
        {#each groups as g (g.kind)}
          {const paths = $derived(g.items.map((f) => f.path))}
          {const on = $derived(paths.filter((p) => chosen.has(p)).length)}
          <li class="grid gap-1">
            <div class="flex items-start gap-2">
              {#if choosing}<Checkbox id="sr-{g.kind}" checked={on === paths.length} indeterminate={on > 0 && on < paths.length} onCheckedChange={(v) => tick(paths, v === true)} class="mt-0.5" />{/if}
              <Label for={choosing ? `sr-${g.kind}` : undefined} class="min-w-0 flex-1 leading-snug font-normal {on ? '' : 'text-muted-foreground'}">{g.kind}{#if g.items.length > 1}: {g.items.length} files{/if}</Label>
              {#if g.items.length === 1}<span class="text-muted-foreground shrink-0 text-right">{on ? changeText(g.items[0]!) : 'Left as it is'}</span>{/if}
            </div>
            {#if g.items.length > 1}
              <ul class="m-0 grid list-none gap-1 p-0 pl-6">
                {#each g.items as f (f.path)}
                  {const has = $derived(chosen.has(f.path))}
                  <li class="flex items-start gap-2">
                    {#if choosing}<Checkbox id="sr-{f.path}" checked={has} onCheckedChange={(v) => tick([f.path], v === true)} class="mt-0.5" />{/if}
                    <Label for={choosing ? `sr-${f.path}` : undefined} class="text-muted-foreground min-w-0 flex-1 leading-snug font-normal break-all">{fileName(f.path)}</Label>
                    <span class="text-muted-foreground shrink-0 text-right">{has ? changeText(f) : 'Left as it is'}</span>
                  </li>
                {/each}
              </ul>
            {/if}
          </li>
        {/each}
      </ul>
      {#if !choosing && chosen.size < files.length}<p class="text-muted-foreground m-0 text-[12px]">The other files of this copy are not put back.</p>{/if}
      {#if shown.extra}<p class="text-muted-foreground m-0 text-[12px]">{shown.extra === 1 ? '1 file' : `${shown.extra} files`} you have now {shown.extra === 1 ? 'is' : 'are'} not in this copy and {shown.extra === 1 ? 'stays' : 'stay'} as {shown.extra === 1 ? 'it is' : 'they are'}.</p>{/if}
    </div>
  {/if}
</ActionDialog>
