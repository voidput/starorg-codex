<script lang="ts">
  /**
   * The questions about a plugin that comes as a package (stores/pluginPackages.svelte.ts), mounted
   * once in App.svelte: install or update (what it may do, one line each, with what is new against
   * the installed version; that the app asks GitHub whether it was stopped), and remove (what it
   * saved: keep or delete, with no answer chosen before). Cancel has the focus; Esc closes. No
   * `bind:group`: its runtime lands in the chunk the game overlay loads too (bundle budget).
   */
  import LoaderCircle from '@lucide/svelte/icons/loader-circle';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import ExternalLink from '@lucide/svelte/icons/external-link';
  import * as Dialog from '@/components/ui/dialog';
  import { Button } from '@/components/ui/button';
  import { Checkbox } from '@/components/ui/checkbox';
  import type { PluginLogPick, PluginSavedAnswer } from '@/lib/contract/plugins';
  import { openLink } from '@/lib/links';
  import { ASKS_GITHUB, DELETE_SAVED, KEEP_SAVED, bytesText, installModel } from '@/lib/pluginpackage';
  import { RELAY_PLUGIN, pluginAnchor } from '@/lib/plugins';
  import { FORGET_ADDRESS, SECRETS_GO, UPDATE_ENDS } from '@/lib/relayslot';
  import { pluginPackages } from '@/lib/stores/pluginPackages.svelte';

  const uid = $props.id();
  const at = $derived(pluginPackages.installing);
  const m = $derived(at?.review ? installModel(at.review, at.review.id === RELAY_PLUGIN ? UPDATE_ENDS : null) : null);
  /** It can send: the app then follows the stop list. */
  const sends = $derived(!!at?.review?.lines.some((l) => l.kind === 'net' || l.kind === 'user_origin'));
  let level = $state<PluginLogPick | null>(null);
  $effect(() => {
    void at?.review?.ticket;
    level = null;
  });
  const louder = $derived(m?.levels.find((l) => l.pick === level)?.louder ?? null);
  const blocked = $derived(!!m?.levels.length && !level);

  const gone = $derived(pluginPackages.removing);
  let saved = $state<PluginSavedAnswer | null>(null);
  let forget = $state(false);
  $effect(() => {
    void gone?.id;
    saved = null;
    forget = false;
  });
  const size = $derived(gone?.package?.installed?.saved_bytes ?? 0);

  /** The plugin asked about last: its button may be gone when the dialog closes. */
  let last = '';
  $effect(() => {
    last = at?.id ?? gone?.id ?? last;
  });
  /** The keyboard goes back to the button that asked; where that is gone, to the plugin's switch or Install, else to the page. */
  const refocus = () =>
    requestAnimationFrame(() =>
      requestAnimationFrame(() => {
        if (document.activeElement && document.activeElement !== document.body) return;
        const own = last ? document.getElementById(pluginAnchor(last)) : null;
        (own ?? document.querySelector<HTMLElement>('[data-relay-held] button, [data-plugin-off] a, [data-plugin-off] button') ?? document.getElementById('main'))?.focus();
      }),
    );

  let cancelInstall = $state<HTMLElement | null>(null);
  let cancelRemove = $state<HTMLElement | null>(null);
  const focus = (el: () => HTMLElement | null) => (e: Event) => {
    e.preventDefault();
    el()?.focus();
  };
</script>

<Dialog.Root bind:open={() => !!at, (v) => { if (!v) pluginPackages.cancel(); }}>
  <Dialog.Content class="flex max-h-[calc(100dvh-2rem)] flex-col sm:max-w-xl" showCloseButton={!pluginPackages.busy} onOpenAutoFocus={focus(() => cancelInstall)} onCloseAutoFocus={refocus}>
    {#if at}
      <Dialog.Header>
        <Dialog.Title>{m?.title ?? (at.error ? `${at.name} was not installed` : `Install ${at.name}`)}</Dialog.Title>
        <Dialog.Description>{#if m}{m.version} {m.standing.text}{:else if at.error}{at.error}{:else}Reading the official list…{/if}</Dialog.Description>
      </Dialog.Header>
      {#if m}
        <!-- svelte-ignore a11y_no_noninteractive_tabindex (it scrolls: the keyboard must reach it) -->
        <div class="focus-visible:ring-ring/60 grid min-h-0 gap-3 overflow-y-auto rounded-sm pr-1 text-[12.5px] outline-none [overflow-wrap:anywhere] focus-visible:ring-2" tabindex="0" role="group" aria-label="What this plugin may do" data-install-review>
          {#if !m.standing.ok}<p class="text-warning flex items-start gap-2"><TriangleAlert class="mt-0.5 size-3.5 shrink-0" aria-hidden="true" /> {m.standing.text}</p>{/if}
          {#if m.louder}<p class="border-warning/50 bg-warning/10 rounded-md border px-3 py-2 font-medium">{m.louder}</p>{/if}
          <section class="grid gap-1" aria-labelledby="{uid}-may">
            <h3 id="{uid}-may" class="font-medium">{m.asksMore ? 'What it may do; it asks for more than before' : 'What it may do'}</h3>
            <ul class="grid gap-1.5">
              {#each m.lines as l (l.text)}
                <li class="text-muted-foreground relative pl-3.5 before:absolute before:left-0.5 before:content-['•']">{#if l.more}<span class="text-warning font-medium">New:</span>{' '}{/if}{l.text}</li>
              {/each}
            </ul>
            {#if m.dropped}<p class="text-muted-foreground">{m.dropped}</p>{/if}
          </section>
          {#if m.content.length}
            <section class="grid gap-1" aria-labelledby="{uid}-content">
              <h3 id="{uid}-content" class="font-medium">Cockpit content in it</h3>
              <ul class="text-muted-foreground list-disc pl-4">{#each m.content as c (c)}<li>{c}</li>{/each}</ul>
            </section>
          {/if}
          {#if m.levels.length}
            <fieldset class="grid gap-1">
              <legend class="font-medium">What may it read of the game's log?</legend>
              {#each m.levels as l (l.pick)}
                <label class="flex min-h-11 items-start gap-2 py-1.5"><input type="radio" class="accent-primary mt-0.5" name="{uid}-log" value={l.pick} checked={level === l.pick} onchange={() => (level = l.pick)} /><span class="grid"><span>{l.label}</span>{#if l.text}<span class="text-muted-foreground text-[12px]">{l.text}</span>{/if}</span></label>
              {/each}
              {#if louder}<p class="text-warning" role="status">{louder}</p>{/if}
            </fieldset>
          {/if}
          {#if sends}<p>{ASKS_GITHUB}</p>{/if}
          {#if m.ends}<p class="text-warning" role="note">{m.ends}</p>{/if}
          <p class="text-muted-foreground text-[12px]">SHA-256 <span class="mono">{at.review?.sha256}</span>, key <span class="mono">{at.review?.key_id}</span></p>
          {#if at.review?.id === RELAY_PLUGIN && at.review.origin === 'index'}<div><Button size="sm" variant="link" class="h-auto px-0 pointer-coarse:min-h-11" onclick={() => void openLink('relay-releases')}>Release notes <ExternalLink aria-hidden="true" /></Button></div>{/if}
        </div>
      {:else if !at.error}
        <p class="flex items-center gap-2 text-[12.5px]" role="status"><LoaderCircle class="size-4 animate-spin motion-reduce:animate-none" aria-hidden="true" /> Asking GitHub for the newest version.</p>
      {/if}
      <Dialog.Footer>
        <Button variant="outline" class="min-h-11" bind:ref={cancelInstall} disabled={pluginPackages.busy} onclick={() => pluginPackages.cancel()}>{at.error ? 'Close' : 'Cancel'}</Button>
        {#if m}
          <Button class="min-h-11" disabled={pluginPackages.busy || blocked} aria-busy={pluginPackages.busy} onclick={() => void pluginPackages.install(m.levels.length ? (level ?? undefined) : undefined)}>
            {#if pluginPackages.busy}<LoaderCircle class="animate-spin motion-reduce:animate-none" aria-hidden="true" /> Installing…{:else}{m.confirm}{/if}
          </Button>
        {:else if at.error && at.id}
          <Button class="min-h-11" onclick={() => void pluginPackages.start(at.id!)}>Try again</Button>
        {/if}
      </Dialog.Footer>
    {/if}
  </Dialog.Content>
</Dialog.Root>

<Dialog.Root bind:open={() => !!gone, (v) => { if (!v && !pluginPackages.busy) pluginPackages.removing = null; }}>
  <Dialog.Content class="flex max-h-[calc(100dvh-2rem)] flex-col sm:max-w-lg" showCloseButton={!pluginPackages.busy} onOpenAutoFocus={focus(() => cancelRemove)} onCloseAutoFocus={refocus}>
    {#if gone}
      <Dialog.Header>
        <Dialog.Title>Remove {gone.name}?</Dialog.Title>
        <Dialog.Description>
          <span class="block">{gone.id === RELAY_PLUGIN ? 'Sharing and See my team end at once. ' : 'It stops at once. '}Its code is deleted from this PC. Cockpits that use it stay as they are.</span>
        </Dialog.Description>
      </Dialog.Header>
      <div class="grid min-h-0 gap-2 overflow-y-auto text-[12.5px]">
        <fieldset class="grid">
          <legend class="font-medium">What it saved on this PC{size > 0 ? ` (${bytesText(size)})` : ''}</legend>
          <label class="flex min-h-11 items-center gap-2"><input type="radio" class="accent-primary" name="{uid}-saved" value="keep" checked={saved === 'keep'} onchange={() => (saved = 'keep')} /> {KEEP_SAVED}</label>
          <label class="flex min-h-11 items-center gap-2"><input type="radio" class="accent-primary" name="{uid}-saved" value="delete" checked={saved === 'delete'} onchange={() => (saved = 'delete')} /> {DELETE_SAVED}</label>
        </fieldset>
        {#if gone.id === RELAY_PLUGIN}
          <p>{SECRETS_GO}</p>
          <label class="flex min-h-11 items-center gap-2 border-t pt-1"><Checkbox bind:checked={forget} /> {FORGET_ADDRESS}</label>
        {/if}
        {#if pluginPackages.error}<p class="text-destructive" role="alert">{pluginPackages.error}</p>{/if}
      </div>
      <Dialog.Footer>
        <Button variant="outline" class="min-h-11" bind:ref={cancelRemove} disabled={pluginPackages.busy} onclick={() => (pluginPackages.removing = null)}>Cancel</Button>
        <Button variant="destructive" class="min-h-11" disabled={pluginPackages.busy || !saved} onclick={() => saved && void pluginPackages.remove(saved, forget)}>Remove</Button>
      </Dialog.Footer>
    {/if}
  </Dialog.Content>
</Dialog.Root>
