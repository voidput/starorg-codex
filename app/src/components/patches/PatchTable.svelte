<script lang="ts">
  /**
   * The rows of one group on the Patches screen: title, keys, state badge, switch and actions.
   * An official copy that replaces a built-in says so; an opt-in repo patch that is off reads
   * "Off by default"; an overridden one names the patch that took its key. Own patches have
   * Export and Delete, repo patches Copy to own patches. A patch with options lists them
   * under its title, each with its own switch (usable while the patch is on).
   */
  import { Switch } from '@/components/ui/switch';
  import { Checkbox } from '@/components/ui/checkbox';
  import { Button } from '@/components/ui/button';
  import ConfirmButton from '@/components/common/ConfirmButton.svelte';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import Empty from '@/components/common/Empty.svelte';
  import type { Snippet } from 'svelte';
  import { app } from '@/lib/stores/app.svelte';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import FileDown from '@lucide/svelte/icons/file-down';
  import CopyPlus from '@lucide/svelte/icons/copy-plus';
  import type { PatchView } from '@/lib/contract/types';
  import { int, patchStateView } from '@/lib/format';
  import { cn } from '@/lib/utils';
  import { domId, offByDefault, overriddenHint, overriddenLabel } from '@/lib/patchrepos';

  let {
    rows,
    all,
    caption,
    empty,
    ontoggle,
    onoption,
    onopen,
    onexport,
    ondelete,
    oncopy,
    emptyAction,
  }: {
    rows: PatchView[];
    /** Every row of the screen (an overridden row names its taker by title). */
    all: PatchView[];
    caption: string;
    /** Shown instead of an empty table. */
    empty: string;
    ontoggle: (p: PatchView, on: boolean) => void;
    /** Switch one option of a patch. */
    onoption: (p: PatchView, option: string, on: boolean) => void;
    onopen: (p: PatchView) => void;
    onexport: (p: PatchView) => void;
    ondelete: (p: PatchView) => void;
    oncopy: (p: PatchView) => void;
    /** A button beside the empty text (Your own patches: Add patch). */
    emptyAction?: Snippet;
  } = $props();
  /** Patch ids are developer detail: shown only with Developer mode on. */
  // Settings > Look > "Show internal names" (ids, class names, paths, raw codes).
  const internal = $derived(app.internalNames);

  function view(p: PatchView) {
    if (offByDefault(p)) return { label: 'Off by default', tone: 'muted' as const, hint: 'The repository lists it as one to switch on yourself.', skipped: false };
    const v = patchStateView(p.state, p.enabled);
    const label = p.enabled ? overriddenLabel(p, all) : null;
    return label ? { ...v, label, hint: overriddenHint(p) ?? v.hint } : v;
  }
</script>

{#if !rows.length}
  <Empty class="bg-card rounded-lg border">
    {empty}
    {#if emptyAction}<span class="mt-2 block">{@render emptyAction()}</span>{/if}
  </Empty>
{:else}
  <div class="bg-card overflow-x-auto rounded-lg border">
    <table class="w-full text-left">
      <caption class="sr-only">{caption}</caption>
      <thead class="text-muted-foreground border-b text-[12px]">
        <tr>
          <th scope="col" class="px-3 py-2 font-medium">Patch</th>
          <th scope="col" class="px-3 py-2 font-medium">Keys</th>
          <th scope="col" class="px-3 py-2 font-medium">State</th>
          <th scope="col" class="px-3 py-2 font-medium">On</th>
          <th scope="col" class="px-3 py-2"><span class="sr-only">Actions</span></th>
        </tr>
      </thead>
      <tbody class="divide-y">
        {#each rows as p (p.id)}
          {@const v = view(p)}
          <tr class="hover:bg-accent/40">
            <td class="px-3 py-2">
              <div class="flex flex-wrap items-center gap-2">
                <span class="font-medium">{p.title}</span>
                {#if p.replaces_builtin}<ToneBadge tone="info" label="Replaces built-in" hint="A newer copy from the official repository, used in place of the built-in patch with the same id." />{/if}
              </div>
              <div class="text-muted-foreground text-[12px]">{p.description}</div>
              {#if internal}<div class="mono text-muted-foreground text-[11px] break-all">{p.id}</div>{/if}
              {#if p.options?.length}
                <fieldset class="mt-1.5 grid gap-1" aria-label={`Options of ${p.title}`}>
                  <legend class="sr-only">Options of {p.title}</legend>
                  {#each p.options as o (o.id)}
                    {@const cid = domId('opt', `${p.id}#${o.id}`)}
                    <div class="flex items-start gap-2">
                      <Checkbox id={cid} checked={o.enabled} disabled={!p.enabled} class="mt-0.5" onCheckedChange={(on) => onoption(p, o.id, on === true)} />
                      <label for={cid} class={cn('grid text-[12.5px]', !p.enabled && 'text-muted-foreground')}>
                        <span>{o.title}{#if !o.default}<span class="text-muted-foreground">{' · '}off by default</span>{/if}</span>
                        {#if o.description}<span class="text-muted-foreground text-[11.5px]">{o.description}</span>{/if}
                      </label>
                    </div>
                  {/each}
                  {#if !p.enabled}<span class="text-muted-foreground text-[11.5px]">Switch the patch on to use its options.</span>{/if}
                </fieldset>
              {/if}
            </td>
            <td class="mono px-3 py-2">{int(p.keys)}</td>
            <td class="px-3 py-2"><ToneBadge tone={v.tone} label={v.label} hint={v.hint} /></td>
            <td class="px-3 py-2">
              <div class="flex items-center gap-2">
                <Switch checked={p.enabled} aria-label={`${p.title} on`} aria-describedby={p.enabled && v.skipped ? domId('skip', p.id) : undefined} onCheckedChange={(on) => ontoggle(p, on)} />
                {#if p.enabled && v.skipped}<span id={domId('skip', p.id)} class="text-muted-foreground text-[12px] whitespace-nowrap">On, skipped</span>{/if}
              </div>
            </td>
            <td class="px-3 py-2 text-right">
              <div class="flex items-center justify-end gap-1">
                {#if p.origin === 'user'}
                  <Button variant="ghost" size="sm" aria-label={`Export ${p.title}`} onclick={() => onexport(p)}><FileDown aria-hidden="true" /> Export</Button>
                  <ConfirmButton variant="ghost" size="sm" confirmLabel="Delete? Press again" aria-label={`Delete ${p.title}`} onconfirm={() => ondelete(p)}>Delete</ConfirmButton>
                {:else if p.origin === 'repo'}
                  <Button variant="ghost" size="sm" aria-label={`Copy ${p.title} to your own patches`} onclick={() => oncopy(p)}><CopyPlus aria-hidden="true" /> Copy to own patches</Button>
                {/if}
                <Button variant="ghost" size="sm" aria-label={`Details of ${p.title}`} onclick={() => onopen(p)}>Details <ChevronRight aria-hidden="true" /></Button>
              </div>
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
{/if}
