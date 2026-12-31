<script lang="ts">
  /**
   * What a package would be allowed, before anything of it is installed (docs/plans/specs/plugin-sandbox.md
   * 22.5 and 22.15): where it comes from, the boxed line when it can read something and send it
   * away, one line per permission, what it may read of the game's log (nothing is picked for the
   * user), its own switches in its maker's words, and every item it brings with what each button really does. The yes here is not the last
   * word: the backend asks again in a system dialog. Closing it is a no.
   */
  import LoaderCircle from '@lucide/svelte/icons/loader-circle';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import * as Dialog from '@/components/ui/dialog';
  import { Button } from '@/components/ui/button';
  import ExternalLink from '@lucide/svelte/icons/external-link';
  import CodeText from './CodeText.svelte';
  import type { PluginLogPick } from '@/lib/contract/plugins';
  import { noKeys, reviewItems, type ReviewKeys } from '@/lib/designer/pluginReview';
  import { ASKS_GITHUB, CONTENT_ONE, LOG_WORDS, changeWord, droppedText, shortHash } from '@/lib/pluginPackages';
  import { openLink } from '@/lib/links';
  import { RELAY_PLUGIN } from '@/lib/plugins';
  import { UPDATE_ENDS } from '@/lib/relayslot';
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
  const items = $derived(r && Array.isArray(r.content) ? reviewItems(r.content) : []);
  const options = $derived(Array.isArray(r?.private?.options) ? r.private.options : []);
  /** Nothing to warn of: said in a plain line. */
  const published = $derived(r?.standing === 'published');
  /** The boxed lines, the most important first. */
  const boxed = $derived(r ? [published ? null : r.standing_text, level?.louder ?? r.louder].filter((t): t is string => !!t) : []);
  /** An official one that can send: the app then follows the stop list. */
  const follows = $derived(!!r && !r.private && lines.some((l) => l.kind === 'net' || l.kind === 'user_origin'));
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
        {#if r.private?.new_maker}
          <div class="border-warning/40 bg-warning/10 grid gap-1.5 rounded-lg border px-3 py-2.5" data-new-maker>
            <p class="font-medium">{r.private.removed_before ? 'A maker you had before' : 'New maker'}</p>
            <p>Installing it also puts this maker {r.private.removed_before ? 'back ' : ''}on your list of makers you trust. Whoever holds the key can then make more plugins and updates that this PC offers to install.</p>
            <p class="text-muted-foreground text-[12px]">If you can, ask the maker for the fingerprint of their key and compare it:</p>
            <p class="mono text-[12px] break-words" data-fingerprint>{r.private.new_maker}</p>
          </div>
        {/if}
        {#if published}<p>{r.standing_text}.</p>{/if}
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

        {#if options.length}
          <div class="grid gap-1.5" data-review-options>
            <h3 class="font-medium">Its own switches</h3>
            <p class="text-muted-foreground text-[12px]">The words are its maker's.</p>
            <ul class="m-0 grid list-none gap-1.5 p-0">
              {#each options as o, i (i)}
                <li class="border-border border-l-2 pl-3">
                  "<bdi>{o.label}</bdi>" {#if r.previous}<span class="text-muted-foreground text-[12px]">{o.change === 'changed' ? 'says something else than before: switched off' : changeWord(o.change)}</span>{/if}
                  {#if o.help}<span class="text-muted-foreground block text-[12px]">"<bdi>{o.help}</bdi>"</span>{/if}
                </li>
              {/each}
            </ul>
          </div>
        {/if}

        {#if items.length}
          <div class="grid gap-1.5">
            <h3 class="font-medium">What it brings for your cockpit</h3>
            {#snippet keys(k: ReviewKeys, name: string)}
              {#if k.buttons.length || k.does.length}
                <ul class="text-muted-foreground m-0 list-disc pl-5 text-[12px]" aria-label="Buttons of {name}">
                  {#each k.buttons as b, j (j)}<li>"{b.label}" {b.removed ? 'is taken out: it would press' : 'presses'} {b.actionName}</li>{/each}
                  {#each k.does as d (d)}<li>{d}</li>{/each}
                </ul>
              {/if}
            {/snippet}
            {#each items as it, i (i)}
              <div class="grid gap-1" data-review-item="{it.kind}/{it.file}">
                <p><span class="font-medium">{it.name}</span> <span class="text-muted-foreground text-[12px]">{CONTENT_ONE[it.kind] ?? it.kind}, {changeWord(it.change)}</span></p>
                {#if it.error}<p class="text-warning text-[12px]">It cannot be shown: {it.error}</p>
                {:else if it.read}
                  {@render keys(it, it.name)}
                  {#each it.builtins as b (b.name)}
                    <p class="text-muted-foreground text-[12px]">Places the app's own panel "{b.name}"{b.buttons.length || b.does.length ? ':' : ', which has no buttons.'}</p>
                    {@render keys(b, b.name)}
                  {/each}
                  {#if it.unread}<p class="text-warning text-[12px]">{it.unread === 1 ? '1 part of it needs' : `${it.unread} parts of it need`} a newer version of the app, which may draw {it.unread === 1 ? 'it' : 'them'} later. What {it.unread === 1 ? 'it does' : 'they do'} cannot be said here.</p>{/if}
                  {#if noKeys(it)}<p class="text-muted-foreground text-[12px]">No buttons.</p>{/if}
                {/if}
              </div>
            {/each}
          </div>
        {/if}

        {#if follows}<p>{ASKS_GITHUB}</p>{/if}
        {#if r.id === RELAY_PLUGIN && r.previous}<p class="text-warning" role="note">{UPDATE_ENDS}</p>{/if}
        {#if r.id === RELAY_PLUGIN && r.origin === 'index'}<div><Button size="sm" variant="link" class="h-auto px-0 pointer-coarse:min-h-11" onclick={() => void openLink('relay-releases')}>Release notes <ExternalLink aria-hidden="true" /></Button></div>{/if}

        <dl class="text-muted-foreground grid grid-cols-[auto_minmax(0,1fr)] gap-x-3 gap-y-0.5 border-t pt-2.5 text-[12px]">
          {#if r.private}<dt>Its own id</dt><dd class="mono break-all">{r.private.own_id}</dd>{/if}
          <dt>Signed with</dt><dd class="break-words">{#if r.private}{r.private.removed_before ? 'a key that was on your list before' : r.private.new_maker ? 'a key that is new on this PC' : r.private.label} ·{' '}{/if}<span class="mono">{r.key_id}</span></dd>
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
