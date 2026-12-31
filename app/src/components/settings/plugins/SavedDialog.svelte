<script lang="ts">
  /**
   * Something is uninstalled: is what it saved kept or deleted? Neither is picked for the user.
   * With nothing saved (`ask` false) there is nothing to pick.
   */
  import type { Snippet } from 'svelte';
  import LoaderCircle from '@lucide/svelte/icons/loader-circle';
  import * as Dialog from '@/components/ui/dialog';
  import { Button } from '@/components/ui/button';
  import type { PluginSavedAnswer } from '@/lib/contract/plugins';
  import { SAVED_CHOICES } from '@/lib/pluginPackages';
  import type { Ran } from '@/lib/stores/pluginPackages.svelte';

  let {
    open = $bindable(false),
    title,
    description,
    confirmLabel,
    ask = true,
    keepHint,
    error = null,
    onconfirm,
    children,
  }: {
    open: boolean;
    title: string;
    description: string;
    confirmLabel: string;
    ask?: boolean;
    /** What "keep" means here, when it is not what it means elsewhere. */
    keepHint?: string;
    /** Why it did not work; the dialog then stays open. */
    error?: string | null;
    onconfirm: (saved: PluginSavedAnswer) => Promise<Ran>;
    /** What goes or can go whatever is answered. */
    children?: Snippet;
  } = $props();

  const uid = $props.id();
  let saved = $state<PluginSavedAnswer | null>(null);
  let busy = $state(false);
  let tried = $state(false);
  $effect(() => {
    if (open) {
      saved = null;
      tried = false;
    }
  });

  async function go() {
    busy = true;
    tried = true;
    try {
      // Nothing is saved: "keep" never deletes what was not seen.
      if ((await onconfirm(ask ? saved! : 'keep')) !== 'failed') open = false;
    } finally {
      busy = false;
    }
  }
</script>

<Dialog.Root bind:open={() => open, (v) => { if (!busy) open = v; }}>
  <Dialog.Content class="sm:max-w-lg" showCloseButton={!busy}>
    <Dialog.Header>
      <Dialog.Title>{title}</Dialog.Title>
      <Dialog.Description>{description}</Dialog.Description>
    </Dialog.Header>
    {#if ask}
      <fieldset class="grid gap-2" disabled={busy}>
        <legend class="mb-1.5 text-[13px] font-medium">What it saved on this PC</legend>
        {#each SAVED_CHOICES as c (c.id)}
          <label class="has-checked:border-primary/60 has-checked:bg-accent/45 flex min-h-11 items-start gap-2.5 rounded-md border px-3 py-2">
            <input type="radio" class="accent-primary mt-1 size-4 shrink-0" name="{uid}-saved" value={c.id} checked={saved === c.id} onchange={() => (saved = c.id)} aria-describedby="{uid}-{c.id}" />
            <span class="grid gap-0.5"><span class="text-[13px] font-medium">{c.label}</span><span id="{uid}-{c.id}" class="text-muted-foreground text-[12px]">{c.id === 'keep' && keepHint ? keepHint : c.hint}</span></span>
          </label>
        {/each}
      </fieldset>
    {/if}
    {@render children?.()}
    {#if tried && error}<p class="text-destructive text-[12.5px]" role="alert">{error}</p>{/if}
    <Dialog.Footer>
      <Button variant="ghost" disabled={busy} onclick={() => (open = false)}>Cancel</Button>
      <Button variant="destructive" disabled={busy || (ask && !saved)} aria-busy={busy} onclick={go}>
        {#if busy}<LoaderCircle class="animate-spin" aria-hidden="true" />Working…{:else}{confirmLabel}{/if}
      </Button>
    </Dialog.Footer>
  </Dialog.Content>
</Dialog.Root>
