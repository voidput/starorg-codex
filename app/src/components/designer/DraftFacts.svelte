<script lang="ts">
  /**
   * What the player has to know of an assistant's draft before saving it: what a change of theirs
   * changes, every panel and look with the action each button really presses, dangerous buttons with
   * the tick to keep them, and what a Replace touches or drops. The card and the workspace show it.
   */
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import ImportItems from './ImportItems.svelte';
  import type { DraftView } from '@/lib/designer/draftView.svelte';
  import { fmtDateTime } from '@/lib/format';

  let { view, keep = $bindable(false) }: { view: DraftView; /** Keep the dangerous buttons. */ keep?: boolean } = $props();
  const over = $derived(view.over);
  const preview = $derived(view.preview);
</script>

{#if preview}
  {#if view.shown.kind === 'overlay'}<p class="text-muted-foreground text-[12.5px]">Everybody who watches your stream sees it. Parts drawn faintly show only at times. {over ? 'CrimeStat and alert sounds stay as you set them.' : 'CrimeStat and alert sounds are off until you turn them on.'}</p>{/if}
  {#if over}
    <div>
      <h4 class="text-[12.5px] font-semibold">What changes</h4>
      {#if view.changes.length}<ul class="list-disc pl-4 text-[12.5px] [overflow-wrap:anywhere]">{#each view.changes as c, i (i)}<li>{c}</li>{/each}</ul>
      {:else}<p class="text-muted-foreground text-[12.5px]">Nothing: it is the same as yours.</p>{/if}
    </div>
  {/if}
  {#if preview.panels.length || preview.looks.length || preview.design?.missing.length || preview.overlay?.missing.length || preview.unreadable.length}
    <!-- It scrolls: the arrow keys need it in the tab order. -->
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <section class="focus-visible:ring-ring/60 grid max-h-[45dvh] min-w-0 gap-3 overflow-y-auto rounded-md border p-3 outline-none focus-visible:ring-2" tabindex="0" aria-label="What it holds">
      {#if preview.design?.missing.length}<p class="text-warning text-[12.5px]">Panels that are not there: {preview.design.missing.join(', ')} (drawn as "missing" until then).</p>{/if}
      {#if preview.overlay?.missing.length}<p class="text-warning text-[12.5px]">Panels that are not there: {preview.overlay.missing.join(', ')} (they draw nothing).</p>{/if}
      {#each preview.unreadable as u, i (i)}<p class="text-warning text-[12.5px]">{u}</p>{/each}
      <ImportItems panels={preview.panels} looks={preview.looks} lookNote="It is saved as it is; it cannot be saved from the look editor until these are fixed." />
    </section>
  {/if}
  {#if view.dangerous}
    <p class="text-destructive flex items-start gap-1.5 text-[12.5px]" role="status"><TriangleAlert class="mt-0.5 size-3.5 shrink-0" aria-hidden="true" /> {view.dangerous === 1 ? '1 dangerous button' : `${view.dangerous} dangerous buttons`} in this draft: {view.removed ? `left out unless you tick to keep ${view.dangerous === 1 ? 'it' : 'them'}` : 'kept, and saved with it'}.</p>
  {/if}
  {#if view.removed || keep}
    <label class="flex min-h-8 cursor-pointer items-start gap-2 text-[13px]">
      <input type="checkbox" class="mt-0.5 size-4 accent-current" bind:checked={keep} />
      <span>Keep the dangerous ones (a button asks every time, naming the real action; an indicator has to be held for 1 second first).</span>
    </label>
  {/if}
  {#if over?.newer}<p class="text-warning flex items-start gap-1.5 text-[12.5px]"><TriangleAlert class="mt-0.5 size-3.5 shrink-0" aria-hidden="true" /> Yours has parts made by a newer version of the app, which Replace would lose: save the draft as new.</p>{/if}
  {#each over?.shared ?? [] as s (s.name + s.by.join())}
    <p class="text-warning flex items-start gap-1.5 text-[12.5px]"><TriangleAlert class="mt-0.5 size-3.5 shrink-0" aria-hidden="true" /> {s.name} is used by {s.by.join(', ')} too: Replace changes it there as well.</p>
  {/each}
  {#if view.drops}<p class="text-warning flex items-start gap-1.5 text-[12.5px]"><TriangleAlert class="mt-0.5 size-3.5 shrink-0" aria-hidden="true" /> One earlier version is kept: Replace drops the one of {view.drops.name} from {fmtDateTime(new Date(view.drops.at).toISOString())}.</p>
  {:else if view.stays}<p class="text-muted-foreground text-[12.5px]">Your own version from before your assistant's first change stays kept.</p>{/if}
{/if}
