<script lang="ts" module>
  /**
   * Left padding that lines nested content up with a SwitchRow's label text: switch width plus
   * the gap (32 + 10 px; small switch 24 + 10 px). Use it instead of guessing `pl-11`.
   */
  export const SWITCH_INDENT = 'pl-[42px]';
  export const SWITCH_INDENT_SM = 'pl-[34px]';
</script>

<script lang="ts">
  /**
   * A setting as a switch with its label and hint — the one row shape for Settings, the popup, Watching, Friends.
   * With `details` the hint is one sentence and the rest sits behind a "Details" toggle under it; `badge`
   * goes after the label (a "Developer" tag). Without either the row is the plain label-and-hint shape.
   */
  import type { Snippet } from 'svelte';
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import { Switch } from '@/components/ui/switch';
  import { Label } from '@/components/ui/label';
  import { cn } from '@/lib/utils';

  let {
    id,
    label,
    hint = null,
    checked,
    onchange,
    disabled = false,
    size = 'default',
    class: className = '',
    children,
    details,
    detailsLabel = 'Details',
    detailsOpen = $bindable(false),
    badge,
  }: {
    id: string;
    label: string;
    hint?: string | null;
    checked: boolean;
    onchange: (v: boolean) => void;
    disabled?: boolean;
    size?: 'default' | 'sm';
    class?: string;
    /** Trailing control (a play button, a number field). */
    children?: Snippet;
    /** The rest of the explanation, shown under the hint after "Details". */
    details?: Snippet;
    detailsLabel?: string;
    detailsOpen?: boolean;
    /** After the label, e.g. a "Developer" tag. */
    badge?: Snippet;
  } = $props();
</script>

{#if details || badge}
  <div class={cn('flex items-start gap-2.5 py-1', className)} data-setting-row>
    <Switch {id} {size} class="mt-px" {checked} {disabled} onCheckedChange={onchange} aria-describedby={hint ? `${id}-hint` : undefined} />
    <div class={cn('grid min-w-0 flex-1 gap-0.5 leading-snug', disabled && 'opacity-60')}>
      <Label for={id} class="flex cursor-pointer flex-wrap items-center gap-x-2 gap-y-0.5 leading-snug font-normal">{label}{@render badge?.()}</Label>
      {#if hint || details}
        <p class="text-muted-foreground text-xs">
          {#if hint}<span id="{id}-hint">{hint}</span>{/if}
          {#if details}
            {' '}<button
              type="button"
              class="text-primary focus-visible:ring-ring/60 inline-flex items-center gap-0.5 rounded-sm whitespace-nowrap outline-none hover:underline focus-visible:ring-2"
              aria-expanded={detailsOpen}
              aria-controls="{id}-details"
              onclick={() => (detailsOpen = !detailsOpen)}>{detailsLabel}<ChevronDown class={cn('size-3 transition-transform', detailsOpen && 'rotate-180')} aria-hidden="true" /></button
            >
          {/if}
        </p>
      {/if}
      {#if details}
        <div id="{id}-details" hidden={!detailsOpen} class="border-primary/40 bg-background/50 text-muted-foreground mt-1.5 grid gap-1.5 rounded-r-md border-l-2 px-3 py-2 text-xs leading-relaxed">
          {@render details()}
        </div>
      {/if}
    </div>
    {@render children?.()}
  </div>
{:else}
  <div class={cn('flex items-start gap-2.5 py-1', className)} data-setting-row>
    <Switch {id} {size} class="mt-px" {checked} {disabled} onCheckedChange={onchange} />
    <Label for={id} class="grid flex-1 cursor-pointer gap-0.5 leading-snug font-normal">
      <span>{label}</span>
      {#if hint}<span class="text-muted-foreground text-xs">{hint}</span>{/if}
    </Label>
    {@render children?.()}
  </div>
{/if}
