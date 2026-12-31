<script lang="ts">
  /**
   * What a package would be allowed, before anything of it is installed (docs/plans/specs/plugin-sandbox.md
   * 22.5 and 22.15): where it comes from, the boxed line when it can read something and send it
   * away, one line per permission, what it may read of the game's log (nothing is picked for the
   * user), and every button of its widgets with its real action. The yes here is not the last
   * word: the backend asks again in a system dialog. Closing it is a no.
   */
  import LoaderCircle from '@lucide/svelte/icons/loader-circle';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import * as Dialog from '@/components/ui/dialog';
  import { Button } from '@/components/ui/button';
  import CodeText from './CodeText.svelte';
  import type { PluginLogPick } from '@/lib/contract/plugins';
  import { switchLine } from '@/lib/designer/appSwitch';
  import { reviewButtons } from '@/lib/designer/packItems';
  import { LOG_WORDS, droppedText, shortHash } from '@/lib/pluginPackages';
  import { pluginPackages } from '@/lib/stores/pluginPackages.svelte';

  const uid = $props.id();
  const r = $derived(pluginPackages.review);
  const busy = $derived(pluginPackages.busy.has('install'));
  const error = $derived(pluginPackages.errorOf('install'));
  let pick = $state<PluginLogPick | null>(null);
  $effect(() => {
    void r?.ticket;
    pick = null;
  });

  const levels = $derived(Array.isArray(r?.levels) ? r.levels : []);
  const level = $derived(levels.find((l) => l.pick === pick));
  const lines = $derived(Array.isArray(r?.lines) ? r.lines : []);
  const buttons = $derived(r && Array.isArray(r.content) ? reviewButtons(r.content) : []);
  const looks = $derived(r && Array.isArray(r.content) ? r.content.filter((c) => c.kind === 'looks' && c.change !== 'gone').length : 0);
  /** The boxed lines, the most important first. */
  const boxed = $derived(r ? [r.standing_text, level?.louder ?? r.louder].filter((t): t is string => !!t) : []);
  const title = $derived(!r ? '' : r.previous ? `Update ${r.name}?` : `Install ${r.name}?`);
  const about = $derived(
    !r ? '' : !r.previous ? `Version ${r.version}. This is what it asks for.` : r.private?.same_version ? `Another file with the same version, ${r.version}. This is what it asks for.` : `Version ${r.previous} is replaced by ${r.version}. This is what it asks for.`,
  );
</script>

<Dialog.Root bind:open={() => r !== null, (v) => { if (!v && !busy) pluginPackages.drop(); }}>
  <Dialog.Content class="max-h-[calc(100dvh-2rem)] grid-rows-[auto_minmax(0,1fr)_auto] sm:max-w-2xl" showCloseButton={!busy}>
    {#if r}
      <Dialog.Header>
        <Dialog.Title>{title}</Dialog.Title>
        <Dialog.Description>{about}</Dialog.Description>
      </Dialog.Header>
      <!-- The keyboard scrolls it: with no log to pick there may be nothing in it to tab to. -->
      <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
      <div class="focus-visible:ring-ring/60 -mx-1 grid min-h-0 content-start gap-3.5 overflow-y-auto rounded-md px-1 text-[13px] outline-none focus-visible:ring-2" tabindex="0" role="region" aria-label="What it asks for" data-review>
        {#each boxed as t, i (i)}
          <p class="border-warning/40 bg-warning/10 flex items-start gap-2 rounded-lg border px-3 py-2.5" role={i ? 'status' : undefined}>
            <TriangleAlert class="text-warning mt-0.5 size-4 shrink-0" aria-hidden="true" /><span class="min-w-0"><CodeText text={t} /></span>
          </p>
        {/each}
        {#if r.replaces_unpublished}<p>It replaces a copy that was not published.</p>{/if}

        {#if levels.length}
          <fieldset class="grid gap-2" disabled={busy}>
            <legend class="mb-1.5 font-medium">What may it read of the game's log?</legend>
            {#each levels as l (l.pick)}
              <label class="has-checked:border-primary/60 has-checked:bg-accent/45 flex min-h-11 items-start gap-2.5 rounded-md border px-3 py-2">
                <input type="radio" class="accent-primary mt-1 size-4 shrink-0" name="{uid}-log" value={l.pick} checked={pick === l.pick} onchange={() => (pick = l.pick)} aria-describedby={l.text ? `${uid}-${l.pick}` : undefined} />
                <span class="grid min-w-0 gap-0.5">
                  <span class="font-medium">{LOG_WORDS[l.pick]}</span>
                  {#if l.text}<span id="{uid}-{l.pick}" class="text-muted-foreground text-[12px]"><CodeText text={l.text} /></span>{/if}
                </span>
              </label>
            {/each}
          </fieldset>
        {/if}

        <div class="grid gap-1.5">
          <h3 class="font-medium">{levels.length ? 'What else it asks for' : 'What it asks for'}</h3>
          {#if lines.length}
            <ul class="m-0 grid list-none gap-2 p-0">
              {#each lines as l, i (i)}
                <li class="border-border border-l-2 pl-3">{#if r.previous && l.more}<span class="border-info/40 text-info mr-1.5 rounded border px-1.5 text-[11px]">New</span>{/if}<CodeText text={l.text} /></li>
              {/each}
            </ul>
          {:else}
            <p class="text-muted-foreground">Nothing{levels.length ? ' else' : ''}.</p>
          {/if}
          {#if r.dropped.length}<p class="text-muted-foreground">It no longer asks for: {droppedText(r.dropped)}.</p>{/if}
        </div>

        {#if buttons.length || looks}
          <div class="grid gap-1.5">
            <h3 class="font-medium">What it brings for your cockpit</h3>
            {#if looks}<p class="text-muted-foreground">{looks === 1 ? '1 theme' : `${looks} themes`}.</p>{/if}
            {#each buttons as it, i (i)}
              <div class="grid gap-1">
                <p><span class="font-medium">{it.name}</span> <span class="text-muted-foreground text-[12px]">{it.kind === 'mfds' ? 'layout' : 'widget'}, {it.change}</span></p>
                {#if it.error}<p class="text-warning text-[12px]">It cannot be shown: {it.error}</p>
                {:else if it.buttons.length}
                  <ul class="text-muted-foreground m-0 list-disc pl-5 text-[12px]" aria-label="Buttons of {it.name}">
                    {#each it.buttons as b, j (j)}<li>"{b.label}" {b.removed ? 'is taken out: it would press' : 'presses'} {b.actionName}</li>{/each}
                  </ul>
                {:else if !it.switches.length}<p class="text-muted-foreground text-[12px]">No buttons.</p>{/if}
                {#if it.switches.length}<p class="text-muted-foreground text-[12px]">{switchLine(it.switches)}</p>{/if}
              </div>
            {/each}
          </div>
        {/if}

        <dl class="text-muted-foreground grid grid-cols-[auto_minmax(0,1fr)] gap-x-3 gap-y-0.5 border-t pt-2.5 text-[12px]">
          {#if r.private}<dt>Its own id</dt><dd class="mono break-all">{r.private.own_id}</dd>{/if}
          <dt>Signed with</dt><dd class="break-words">{#if r.private}{r.private.label} ·{' '}{/if}<span class="mono">{r.key_id}</span></dd>
          <dt>File</dt><dd class="mono" title={r.sha256}>{shortHash(r.sha256)}</dd>
        </dl>
      </div>
      <div class="grid gap-2">
        {#if error}<p class="text-destructive text-[12.5px]" role="alert">{error}</p>{/if}
        <Dialog.Footer>
          {#if error}
            <!-- A review is answered once. -->
            <Button variant="outline" onclick={() => pluginPackages.drop()}>Close</Button>
          {:else}
            {#if levels.length && !pick}<p class="text-muted-foreground self-center text-[12.5px] sm:mr-auto">Pick what it may read first.</p>{/if}
            <Button variant="ghost" disabled={busy} onclick={() => pluginPackages.drop()}>Cancel</Button>
            <Button disabled={busy || (levels.length > 0 && !pick)} aria-busy={busy} onclick={() => void pluginPackages.install(pick ?? undefined)}>
              {#if busy}<LoaderCircle class="animate-spin" aria-hidden="true" />Waiting for your answer…{:else}{r.previous ? 'Update' : 'Install'}…{/if}
            </Button>
          {/if}
        </Dialog.Footer>
      </div>
    {/if}
  </Dialog.Content>
</Dialog.Root>
