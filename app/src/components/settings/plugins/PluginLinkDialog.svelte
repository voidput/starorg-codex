<script lang="ts">
  /**
   * The question of a plugin link (docs/plans/specs/plugin-sandbox.md, section 22.16). Mounted once
   * in App.svelte. Anybody can write such a link: the plugin's name has the user's own label of
   * its maker beside it, the package's label stands in quotes, the values are plain text, Cancel has the focus, and the other button
   * takes no press in the first moment after the window came to the front. The box scrolls as a
   * whole: nobody gets to the buttons past a value that is out of sight.
   */
  import * as Dialog from '@/components/ui/dialog';
  import { Button } from '@/components/ui/button';
  import { Checkbox } from '@/components/ui/checkbox';
  import { readyAfter, valueCount } from '@/lib/pluginLinks';
  import { pluginLink } from '@/lib/stores/pluginLink.svelte';

  const READY_MS = 700;
  const q = $derived(pluginLink.question);
  const ticket = $derived(q?.ticket ?? null);
  const busy = $derived(pluginLink.asked.busy);
  let cancelRef = $state<HTMLElement | null>(null);
  let always = $state(false);
  let ready = $state(false);

  // Without scrolling: the question is read from its first line on.
  const focusCancel = () => cancelRef?.focus({ preventScroll: true });

  $effect(() => {
    if (ticket === null) return;
    always = false;
    focusCancel();
    return readyAfter(READY_MS, (r) => (ready = r));
  });

  function go() {
    if (ready && !busy) void pluginLink.answer(always ? 'always' : 'open');
  }
</script>

{#snippet who(p: { plugin: string; maker: string | null })}<bdi>{p.plugin}</bdi>{#if p.maker}{' '}(<bdi>{p.maker}</bdi>){/if}{/snippet}
{#snippet ownId(id: string | null)}
  {#if id}<p class="text-[13px]">The id of this private plugin is <span class="mono break-all" data-own-id>{id}</span>.</p>{/if}
{/snippet}

<Dialog.Root bind:open={() => !!q, (v) => { if (!v && !busy) void pluginLink.answer('cancel'); }}>
  <Dialog.Content
    class="sm:max-w-lg"
    showCloseButton={!busy}
    data-plugin-link={q?.t}
    onOpenAutoFocus={(e: Event) => {
      e.preventDefault();
      focusCancel();
    }}
  >
    {#if q?.t === 'off'}
      <Dialog.Header>
        <Dialog.Title>{@render who(q)} is not running</Dialog.Title>
        <Dialog.Description>A link for it was opened. The plugin is off or cannot run now, so nothing was done. A link never turns a plugin on.</Dialog.Description>
      </Dialog.Header>
      {@render ownId(q.own_id)}
      <Dialog.Footer>
        <Button variant="ghost" bind:ref={cancelRef} onclick={() => void pluginLink.answer('cancel')}>Cancel</Button>
        <Button variant="outline" disabled={!ready} onclick={() => void pluginLink.showOff()}>Show it in Plugins</Button>
      </Dialog.Footer>
    {:else if q}
      <Dialog.Header>
        <Dialog.Title>{q.opens_page ? 'Open the page of' : 'Give this link to'} {@render who(q)}?</Dialog.Title>
        <Dialog.Description>A link from outside StarOrg Codex asks for this. Go on only if you opened it yourself.</Dialog.Description>
      </Dialog.Header>
      <div class="grid gap-3 text-[13px]">
        {@render ownId(q.own_id)}
        <p class="break-words">The plugin calls this link <strong class="font-medium">“<bdi>{q.label}</bdi>”</strong>.</p>
        {#if Array.isArray(q.values) && q.values.length}
          <p class="font-medium">It brings {valueCount(q.values.length)}:</p>
          <dl class="grid gap-x-4 gap-y-1.5 rounded-lg border px-3 py-2.5 sm:grid-cols-[auto_minmax(0,1fr)]" data-link-values>
            {#each q.values as v (v.name)}
              <dt class="text-muted-foreground mono break-all">{v.name}</dt>
              <dd class="min-w-0 overflow-hidden break-words whitespace-pre-wrap"><bdi>{v.text}</bdi></dd>
            {/each}
          </dl>
        {/if}
        {#if q.opens_page}
          <p class="text-muted-foreground">It only shows the plugin's page. The plugin is not told.</p>
          <div class="flex items-center gap-2">
            <Checkbox id="plugin-link-always" checked={always} onCheckedChange={(v) => (always = v === true)} />
            <label for="plugin-link-always" class="cursor-pointer font-medium">Always allow this link</label>
          </div>
        {:else}
          <p class="text-muted-foreground">{q.values.length ? 'The plugin gets the name of the link and these values. What it does with them is up to the plugin.' : 'The plugin gets the name of the link. What it does then is up to the plugin.'}</p>
        {/if}
        {#if pluginLink.asked.error}<p class="text-destructive" role="alert">{pluginLink.asked.error}</p>{/if}
      </div>
      <Dialog.Footer>
        <Button variant="ghost" bind:ref={cancelRef} disabled={busy} onclick={() => void pluginLink.answer('cancel')}>Cancel</Button>
        <Button disabled={!ready || busy} onclick={go}>{q.opens_page ? 'Open the page' : 'Give it to the plugin'}</Button>
      </Dialog.Footer>
    {/if}
  </Dialog.Content>
</Dialog.Root>
