<script lang="ts">
  /**
   * What the designs file says about itself (docs/plans/specs/v2-panel-designer.md 6): made by a
   * newer version (not shown, never written over), damaged (it reads as empty; the first save
   * keeps it beside app.json as `cockpit-layouts.damaged-<time>.json`, every earlier copy kept),
   * or some items this version cannot read (kept in the file unchanged, not shown).
   */
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import { designer } from '@/lib/designer/store.svelte';

  const d = $derived(designer.data);
  const newerItems = $derived(d.dropped.filter((x) => x.newer));
  const badItems = $derived(d.dropped.filter((x) => !x.newer));
  const words = (list: { kind: string }[]) => {
    const p = list.filter((x) => x.kind === 'panel').length;
    const l = list.length - p;
    return [p ? `${p} ${p === 1 ? 'panel' : 'panels'}` : '', l ? `${l} ${l === 1 ? 'look' : 'looks'}` : ''].filter(Boolean).join(' and ');
  };
</script>

{#if designer.error}
  <p class="text-destructive flex items-start gap-1.5 text-[13px]" role="alert"><TriangleAlert class="mt-0.5 size-4 shrink-0" aria-hidden="true" /> Your designs could not be read: {designer.error}</p>
{:else if d.state === 'newer'}
  <p class="text-warning flex items-start gap-1.5 text-[13px]" role="status"><TriangleAlert class="mt-0.5 size-4 shrink-0" aria-hidden="true" /> Your designs file (cockpit-layouts.json) was saved by a newer version of the app. Nothing of it is shown here, and this version does not write over it: update the app to use it.</p>
{:else if d.state === 'damaged'}
  <p class="text-warning flex items-start gap-1.5 text-[13px]" role="status"><TriangleAlert class="mt-0.5 size-4 shrink-0" aria-hidden="true" /> Your designs file (cockpit-layouts.json) could not be read, so nothing of it is shown. It is not lost: the first save moves it beside app.json as cockpit-layouts.damaged-&lt;time&gt;.json and starts a new file; earlier copies are kept.</p>
{/if}
{#if newerItems.length}
  <p class="text-muted-foreground text-[12.5px]" role="status">{words(newerItems)} made by a newer version {newerItems.length === 1 ? 'is' : 'are'} kept in the file as {newerItems.length === 1 ? 'it is' : 'they are'}, not shown here.</p>
{/if}
{#if badItems.length}
  <p class="text-muted-foreground text-[12.5px]" role="status">{words(badItems)} could not be read: kept in the file as {badItems.length === 1 ? 'it is' : 'they are'}, not shown here.</p>
{/if}
