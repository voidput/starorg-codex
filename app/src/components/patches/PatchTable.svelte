<script lang="ts">
  /**
   * The rows of one group on the Patches screen: title, keys, state badge, switch and actions.
   * An official copy that replaces a built-in says so; an opt-in repo patch that is off reads
   * "Off by default"; an overridden one names the patch that took its key. Own patches have
   * Export and Delete, repo patches Copy to own patches.
   */
  import { Switch } from '@/components/ui/switch';
  import { Button } from '@/components/ui/button';
  import ConfirmButton from '@/components/common/ConfirmButton.svelte';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import FileDown from '@lucide/svelte/icons/file-down';
  import CopyPlus from '@lucide/svelte/icons/copy-plus';
  import type { PatchView } from '@/lib/contract/types';
  import { int, patchStateView } from '@/lib/format';
  import { offByDefault, overriddenHint, overriddenLabel } from '@/lib/patchrepos';

  let {
    rows,
    all,
    caption,
    empty,
    ontoggle,
    onopen,
    onexport,
    ondelete,
    oncopy,
  }: {
    rows: PatchView[];
    /** Every row of the screen (an overridden row names its taker by title). */
    all: PatchView[];
    caption: string;
    /** Shown instead of an empty table. */
    empty: string;
    ontoggle: (p: PatchView, on: boolean) => void;
    onopen: (p: PatchView) => void;
    onexport: (p: PatchView) => void;
    ondelete: (p: PatchView) => void;
    oncopy: (p: PatchView) => void;
  } = $props();

  function view(p: PatchView) {
    if (offByDefault(p)) return { label: 'Off by default', tone: 'muted' as const, hint: 'The repository lists it as one to switch on yourself.', skipped: false };
    const v = patchStateView(p.state, p.enabled);
    const label = p.enabled ? overriddenLabel(p, all) : null;
    return label ? { ...v, label, hint: overriddenHint(p) ?? v.hint } : v;
  }
  const domId = (id: string) => id.replace(/[^A-Za-z0-9_-]/g, '_');
</script>

{#if !rows.length}
  <p class="text-muted-foreground px-1 text-[12.5px]">{empty}</p>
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
              <div class="mono text-muted-foreground text-[11px] break-all">{p.id}</div>
            </td>
            <td class="mono px-3 py-2">{int(p.keys)}</td>
            <td class="px-3 py-2"><ToneBadge tone={v.tone} label={v.label} hint={v.hint} /></td>
            <td class="px-3 py-2">
              <div class="flex items-center gap-2">
                <Switch checked={p.enabled} aria-label={`${p.title} on`} aria-describedby={p.enabled && v.skipped ? `skip-${domId(p.id)}` : undefined} onCheckedChange={(on) => ontoggle(p, on)} />
                {#if p.enabled && v.skipped}<span id="skip-{domId(p.id)}" class="text-muted-foreground text-[12px] whitespace-nowrap">On, skipped</span>{/if}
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
