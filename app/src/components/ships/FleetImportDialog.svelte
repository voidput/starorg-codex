<script lang="ts">
  /**
   * Fleet import (addendum §6.3, 6.6): choose a file (RSI+ / FleetYards / FleetView / hangar.link
   * export, HangarXPLOR JSON or CSV) or paste a list, see the dry-run report (hulls with counts,
   * unmatched, ambiguous with a pick per row, rename suggestions), then Import. Replace is the
   * default; "Add to my current fleet" merges; "Remove all ships first" also drops the ships of
   * My ships the import lacks (the report lists them). Nothing is written before Import. The real backend
   * opens the file picker inside the dry run and keeps the file for the Import step.
   *
   * A list from a `starorg-codex://fleet/import` link (`incoming`, lib/fleetlink.ts) is untrusted: it
   * fills the paste box and nothing else, never over the user's own work (then a line offers it),
   * and goes when the dialog closes, unless the user edited it.
   */
  import { untrack } from 'svelte';
  import FileJson from '@lucide/svelte/icons/file-json';
  import ClipboardPaste from '@lucide/svelte/icons/clipboard-paste';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import Link from '@lucide/svelte/icons/link';
  import LoaderCircle from '@lucide/svelte/icons/loader-circle';
  import * as Dialog from '@/components/ui/dialog';
  import * as Alert from '@/components/ui/alert';
  import { Button } from '@/components/ui/button';
  import { Checkbox } from '@/components/ui/checkbox';
  import { Label } from '@/components/ui/label';
  import Segmented from '@/components/common/Segmented.svelte';
  import SelectField from '@/components/common/SelectField.svelte';
  import { api, toContractError } from '@/lib/contract/client';
  import type { ChannelRef, FleetHull, FleetImportReport } from '@/lib/contract/types';
  import { boxAfterClose, entriesOf, holdsList, listText, onArrival } from '@/lib/fleetlink';
  import { int } from '@/lib/format';
  import { toast } from '@/lib/stores/toast.svelte';
  import { app } from '@/lib/stores/app.svelte';

  let {
    open = $bindable(false),
    target,
    catalog,
    initialMode = 'file',
    incoming = $bindable(null),
    ondone,
  }: {
    open: boolean;
    target: ChannelRef;
    catalog: FleetHull[];
    initialMode?: 'file' | 'paste' | 'starorg';
    /** A list that came by link, taken (set to null) at once. */
    incoming?: string[] | null;
    ondone: () => void;
  } = $props();

  const uid = $props.id();
  let mode = $state<'file' | 'paste' | 'starorg'>('file');
  /** "From StarOrg Tools" only while the network switch and "Pull fleet/hangar" are on. */
  const hangarOn = $derived(!!app.settings?.network.starorg && !!app.settings?.starorg.pull_fleet);
  let text = $state('');
  let merge = $state(false);
  /** "Remove all ships first": My ships keeps only the ships of this import. Not with merge. */
  let prune = $state(false);
  let report = $state<FleetImportReport | null>(null);
  let busy = $state(false);
  let failed = $state<string | null>(null);
  /** Picks for ambiguous rows: row name -> hull. Applied right after the import. */
  let picks = $state<Record<string, string>>({});
  /** The box holds a link's list (as it came, or edited since). */
  let linked = $state(false);
  /** A link's list the user's own work keeps out, until they choose. */
  let offered = $state<string | null>(null);
  /** Text in the box that a new list may replace (`ImportBox.settled`). */
  let settled = '';

  $effect(() => {
    if (open) {
      mode = initialMode;
      report = null;
      failed = null;
      picks = {};
    } else untrack(forgetLink);
  });
  // After the effect above: a list that opened the dialog finds it reset.
  $effect(() => {
    const ships = incoming;
    if (!ships) return;
    untrack(() => {
      incoming = null;
      const list = listText(ships);
      const what = onArrival({ mode, text, settled, report: !!report, busy }, list);
      if (what === 'fill') useList(list);
      else offered = what === 'ask' ? list : null;
    });
  });

  /** Put a link's list into the box. Only that: the check and the import are the user's clicks. */
  function useList(list: string) {
    mode = 'paste';
    report = null;
    failed = null;
    picks = {};
    text = settled = list;
    linked = true;
    offered = null;
  }

  /** The dialog closed: a link's list does not come back when it opens again, the user's edits do. */
  function forgetLink() {
    offered = null;
    ({ text, settled, linked } = boxAfterClose({ text, settled, linked }));
  }

  const hullName = (id: string) => catalog.find((h) => h.hull === id)?.name.trim() ?? id;
  const source = () => (mode === 'paste' ? { kind: 'text' as const, text } : mode === 'starorg' ? { kind: 'star-org' as const } : { kind: 'file' as const });

  async function check() {
    busy = true;
    failed = null;
    try {
      report = await api.fleetImport({ target, source: source(), dry_run: true, merge, prune });
    } catch (e) {
      const c = toContractError(e);
      if (c.code !== 'cancelled') failed = c.message;
    } finally {
      busy = false;
    }
  }

  async function confirm() {
    if (!report) return;
    busy = true;
    failed = null;
    try {
      const src = mode === 'file' ? { kind: 'last' as const } : source();
      const r = await api.fleetImport({ target, source: src, dry_run: false, merge, prune });
      for (const [name, hull] of Object.entries(picks)) await api.fleetMatch({ target, name, hull });
      const ships = r.hulls.reduce((n, h) => n + h.count, 0);
      const left = r.unmatched.length + r.ambiguous.length - Object.keys(picks).length;
      const gone = r.removed_from_order.length;
      toast('success', `Imported ${ships} ships (${r.hulls.length} models)`, `${gone ? `${gone} removed from My ships, ` : ''}${r.added_to_order} added to the end.${left > 0 ? ` ${left} still to match.` : ''} Nothing is written to the game until ship names are on and you apply.`);
      if (mode === 'paste') settled = text;
      // A list that came meanwhile is not lost with the dialog: it is next.
      if (offered !== null) useList(offered);
      else open = false;
      ondone();
    } catch (e) {
      failed = toContractError(e).message;
    } finally {
      busy = false;
    }
  }

  const suggestions = $derived(report ? report.hulls.filter((h) => h.names.length) : []);
</script>

<Dialog.Root bind:open={() => open, (v) => { if (!busy) open = v; }}>
  <Dialog.Content class="flex max-h-[min(88dvh,46rem)] flex-col overflow-hidden sm:max-w-2xl" showCloseButton={!busy}>
    <Dialog.Header>
      <Dialog.Title>Import your fleet</Dialog.Title>
      <Dialog.Description>
        Reads your RSI+ fleet export and matches each one to a ship of {target.channel}. Your fleet replaces the one imported before; the order you set stays, new ships are added at the end.
      </Dialog.Description>
    </Dialog.Header>
    {#if offered !== null}
      {@const list = offered}
      <div class="border-primary/40 bg-primary/10 flex shrink-0 flex-wrap items-center gap-2 rounded-md border p-2.5 text-[12.5px]" role="status" data-link-offer>
        <Link class="text-primary size-4 shrink-0" aria-hidden="true" />
        <span class="min-w-48 flex-1">A link sent a ship list with {entriesOf(list)}. What you have here was kept.</span>
        <span class="flex flex-wrap gap-2">
          <Button size="sm" variant="outline" disabled={busy} onclick={() => useList(list)}>Use the link's list</Button>
          <Button size="sm" variant="ghost" onclick={() => (offered = null)}>Keep mine</Button>
        </span>
      </div>
    {/if}
    {#if linked && mode === 'paste'}
      <p class="text-muted-foreground flex shrink-0 items-start gap-1.5 text-[12.5px]" role="status" data-link-note><Link class="mt-0.5 size-3.5 shrink-0" aria-hidden="true" /> This list came from a link. Nothing changes until you press Import.</p>
    {/if}
    {#if !report}
      <div class="grid min-h-0 gap-3 overflow-y-auto">
        <Segmented
          ariaLabel="Import from"
          options={[{ id: 'file', label: 'RSI+ export' }, { id: 'paste', label: 'Paste a list' }, ...(hangarOn ? [{ id: 'starorg' as const, label: 'StarOrg Tools hangar' }] : [])]}
          value={mode}
          onchange={(v) => (mode = v)}
        />
        {#if mode === 'file'}
          <div class="text-muted-foreground grid gap-1.5 text-[12.5px]">
            <p class="text-foreground font-medium">The RSI+ export is the one fully supported way to bring in your fleet.</p>
            <ol class="list-decimal space-y-0.5 pl-5">
              <li>In RSI+, open Hangar and pick the ships category.</li>
              <li>Choose Export fleet, then HangarXPLOR JSON.</li>
              <li>Choose that file below.</li>
            </ol>
            <details>
              <summary class="cursor-pointer">Other files (may work, not supported)</summary>
              <div class="mt-1 grid gap-1 pl-3">
                <p>FleetYards, FleetView (myfleet.gg) and hangar.link exports in the same JSON format are read the same way, but only the RSI+ file is tested.</p>
                <p>CSV is read too, but a ship you named is listed under its name only, so it has to be matched by hand.</p>
              </div>
            </details>
            <p>Only ship names, counts and the names you gave your ships are kept. Pledge names, prices, dates and insurance are not stored.</p>
          </div>
        {:else if mode === 'starorg'}
          <p class="text-muted-foreground text-[12.5px]">Reads your hangar on {app.settings?.starorg.environment === 'dev' ? 'dev.starorg.tools' : 'starorg.tools'} (ship names, counts and the names you gave them) with your sign-in. Nothing is sent but the request.</p>
        {:else}
          <div class="grid gap-1">
            <label for="{uid}-paste" class="text-[12.5px]">One ship per line; "2x Gladius" for two</label>
            <textarea
              id="{uid}-paste"
              bind:value={text}
              oninput={(e) => { if (linked && !holdsList(e.currentTarget.value, settled)) linked = false; }}
              rows="8"
              spellcheck="false"
              placeholder={'Aegis Gladius\n2x Drake Cutlass Black\nF7A Hornet Mk II'}
              class="dark:bg-input/30 border-input focus-visible:border-ring focus-visible:ring-ring/50 mono min-h-36 w-full rounded-lg border bg-transparent px-2.5 py-2 text-[12.5px] outline-none focus-visible:ring-3"
            ></textarea>
          </div>
        {/if}
        <div class="flex items-start gap-2">
          <Checkbox id="{uid}-merge" checked={merge} onCheckedChange={(v) => { merge = v === true; if (merge) prune = false; }} class="mt-0.5" />
          <Label for="{uid}-merge" class="leading-snug font-normal">Add to my current fleet instead of replacing it</Label>
        </div>
        <div class="flex items-start gap-2">
          <Checkbox id="{uid}-prune" checked={prune} onCheckedChange={(v) => { prune = v === true; if (prune) merge = false; }} class="mt-0.5" aria-describedby="{uid}-prune-hint" />
          <div class="grid gap-0.5">
            <Label for="{uid}-prune" class="leading-snug font-normal">Remove all ships first</Label>
            <p id="{uid}-prune-hint" class="text-muted-foreground text-[12px]">My ships keeps only the ships of this import, so ships you sold or picked by hand go. Ships that stay keep their name, group and place. The check shows what goes before anything is removed.</p>
          </div>
        </div>
      </div>
    {:else}
      {@const r = report}
      <section aria-label="Dry-run report" class="-mr-2 grid min-h-0 flex-1 content-start gap-3 overflow-y-auto pr-2">
        <div class="flex items-start gap-2">
          {#if r.file}<FileJson class="text-muted-foreground mt-0.5 size-4 shrink-0" aria-hidden="true" />{:else}<ClipboardPaste class="text-muted-foreground mt-0.5 size-4 shrink-0" aria-hidden="true" />{/if}
          <div class="min-w-0">
            <div class="mono truncate text-[12px]" title={r.file ?? 'Pasted list'}>{r.file ?? 'Pasted list'}</div>
            <div class="text-muted-foreground text-[12px]">{r.format === 'xplor-json' ? 'HangarXPLOR JSON' : r.format === 'xplor-csv' ? 'HangarXPLOR CSV' : 'Plain list'} · {int(r.total)} rows · {r.skipped} not ships (paints, items) skipped{r.not_in_game ? ` · ${r.not_in_game} you marked "not in the game"` : ''}</div>
          </div>
        </div>
        {#if r.empty_catalog}
          <Alert.Root variant="warning">
            <TriangleAlert aria-hidden="true" />
            <Alert.Title>Nothing could be matched yet</Alert.Title>
            <Alert.Description>The game data of {target.channel} has not been read, so no ship names are known. Read it from the Ships screen, then import again.</Alert.Description>
          </Alert.Root>
        {/if}
        <dl class="grid grid-cols-3 gap-2">
          <div class="rounded-md border px-3 py-2"><dt class="text-muted-foreground text-[12px]">Matched ships</dt><dd class="mono text-[16px] font-semibold">{r.hulls.reduce((n, h) => n + h.count, 0)} <span class="text-muted-foreground text-[12px] font-normal">({r.hulls.length} models)</span></dd></div>
          <div class="rounded-md border px-3 py-2"><dt class="text-muted-foreground text-[12px]">Not matched</dt><dd class="mono text-[16px] font-semibold">{r.unmatched.length}</dd></div>
          <div class="rounded-md border px-3 py-2"><dt class="text-muted-foreground text-[12px]">More than one fits</dt><dd class="mono text-[16px] font-semibold">{r.ambiguous.length}</dd></div>
        </dl>
        {#if r.hulls.length}
          <div>
            <h3 class="mb-1 font-semibold">Your ships</h3>
            <ul class="grid max-h-56 gap-x-4 gap-y-0.5 overflow-y-auto rounded-md border p-2 text-[12.5px] sm:grid-cols-2">
              {#each r.hulls as h (h.hull)}
                <li class="flex min-w-0 items-baseline gap-2">
                  <span class="truncate" title={h.name}>{h.name}</span>
                  {#if h.count > 1}<span class="mono text-muted-foreground shrink-0 text-[11.5px]">×{h.count}</span>{/if}
                  {#if !h.new}<span class="text-muted-foreground shrink-0 text-[11.5px]">already listed</span>{/if}
                </li>
              {/each}
            </ul>
          </div>
        {/if}
        {#if r.prune && r.removed_from_order.length}
          <Alert.Root variant="warning">
            <TriangleAlert aria-hidden="true" />
            <Alert.Title>Removed from My ships ({r.removed_from_order.length})</Alert.Title>
            <Alert.Description>
              <p>Not in this import, so they leave the list{r.removed_from_order.some((x) => x.rename) ? ', with the names you gave them' : ''}. Your settings for every other ship stay.</p>
              <ul class="max-h-32 list-inside list-disc overflow-y-auto text-[12px]">{#each r.removed_from_order as x (x.hull)}<li>{x.name}{x.rename ? ` (“${x.rename}”)` : ''}</li>{/each}</ul>
            </Alert.Description>
          </Alert.Root>
        {:else if r.prune}
          <p class="text-muted-foreground text-[12.5px]">Every ship in My ships is in this import: nothing is removed.</p>
        {/if}
        {#if suggestions.length}
          <div>
            <h3 class="mb-1 font-semibold">Names you gave your ships</h3>
            <p class="text-muted-foreground mb-1 text-[12px]">Kept as suggestions: nothing is renamed until you choose “Use” on the Ships screen.</p>
            <ul class="grid gap-0.5 text-[12.5px]">
              {#each suggestions as h (h.hull)}<li><span class="text-muted-foreground">{h.name}:</span> {h.names.map((n) => `“${n}”`).join(', ')}</li>{/each}
            </ul>
          </div>
        {/if}
        {#if r.ambiguous.length}
          <div class="grid gap-1.5">
            <h3 class="font-semibold">Pick the right ship</h3>
            <p class="text-muted-foreground text-[12px]">These names fit more than one ship (for example Mk I and Mk II), so none was guessed. Leave one open to decide later.</p>
            {#each r.ambiguous as a (a.name)}
              <div class="flex flex-wrap items-center gap-2">
                <span class="min-w-40 font-medium">{a.name}{a.count > 1 ? ` ×${a.count}` : ''}</span>
                <SelectField ariaLabel={`Ship for ${a.name}`} options={a.candidates.map((c) => ({ id: c, label: hullName(c) }))} value={picks[a.name] ?? null} placeholder="Decide later" onchange={(v) => (picks = { ...picks, [a.name]: v })} class="min-w-56" />
              </div>
            {/each}
          </div>
        {/if}
        {#if r.unmatched.length}
          <Alert.Root variant="warning">
            <TriangleAlert aria-hidden="true" />
            <Alert.Title>Not matched</Alert.Title>
            <Alert.Description>
              <p>No ship of {target.channel} has these names: concept ships, store names the game spells differently, or typos. They stay in a list to match by hand later.{#if r.format === 'xplor-csv'} A HangarXPLOR CSV gives a ship you named only by that name, so it lands here; the JSON export keeps both.{/if}</p>
              <ul class="max-h-32 list-inside list-disc overflow-y-auto text-[12px]">{#each r.unmatched as u (u.name)}<li>{u.name}{u.count > 1 ? ` ×${u.count}` : ''}</li>{/each}</ul>
            </Alert.Description>
          </Alert.Root>
        {/if}
      </section>
    {/if}
    {#if failed}<p role="alert" class="text-destructive">{failed}</p>{/if}
    <Dialog.Footer class="shrink-0">
      <Button variant="ghost" disabled={busy} onclick={() => (open = false)}>Cancel</Button>
      {#if !report}
        <Button disabled={busy || (mode === 'paste' && !text.trim())} aria-busy={busy} onclick={check}>
          {#if busy}<LoaderCircle class="animate-spin" aria-hidden="true" />Checking…{:else if mode === 'file'}<FileJson aria-hidden="true" /> Choose file and check{:else if mode === 'starorg'}Read hangar and check{:else}Check list{/if}
        </Button>
      {:else}
        <Button variant="outline" disabled={busy} onclick={() => (report = null)}>Back</Button>
        <Button disabled={busy || report.empty_catalog || !report.hulls.length} aria-busy={busy} onclick={confirm}>
          {#if busy}<LoaderCircle class="animate-spin" aria-hidden="true" />Importing…{:else}{merge ? 'Add' : report.removed_from_order.length ? `Remove ${report.removed_from_order.length} and import` : 'Import'} {report.hulls.length} model{report.hulls.length === 1 ? '' : 's'}{/if}
        </Button>
      {/if}
    </Dialog.Footer>
  </Dialog.Content>
</Dialog.Root>
