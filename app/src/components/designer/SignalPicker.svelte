<script lang="ts">
  /**
   * Pick a signal (docs/plans/specs/v2-panel-designer.md 5.1): the catalogue by family, searchable,
   * each with its type and the value it reads now; only the signals the element can draw
   * (`filter`, panel.ts `accepts`). A modal dialog: focus stays inside, Escape closes, the page
   * behind does not scroll (bits-ui Dialog).
   */
  import * as Dialog from '@/components/ui/dialog';
  import { Input } from '@/components/ui/input';
  import { Button } from '@/components/ui/button';
  import { kindWords, pickableSignals, signalWords } from '@/lib/designer/catalog';
  import type { SignalDef } from '@/lib/designer/signals';
  import { readSignal, readingText } from '@/lib/designer/values';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';
  import { cn } from '@/lib/utils';

  let {
    open = $bindable(false),
    title = 'Pick a signal',
    filter = () => true,
    current = null,
    values = null,
    plugins = true,
    onpick,
  }: {
    open: boolean;
    title?: string;
    filter?: (d: SignalDef) => boolean;
    current?: string | null;
    values?: TelemetrySignals | null;
    /** The installed plugins' live values too; never for a rule. */
    plugins?: boolean;
    onpick: (id: string) => void;
  } = $props();

  const uid = $props.id();
  let query = $state('');
  const groups = $derived(open ? pickableSignals(filter, query, plugins) : []);
  const count = $derived(groups.reduce((n, g) => n + g.signals.length, 0));

  function pick(id: string) {
    onpick(id);
    open = false;
  }
</script>

<Dialog.Root bind:open onOpenChange={(o) => !o && (query = '')}>
  <Dialog.Content class="sm:max-w-xl">
    <Dialog.Header>
      <Dialog.Title>{title}</Dialog.Title>
      <Dialog.Description>Signals this element can draw, by family. The value each reads now is beside it.</Dialog.Description>
    </Dialog.Header>
    <label for="{uid}-q" class="sr-only">Search signals</label>
    <Input id="{uid}-q" type="search" placeholder="Search: speed, fuel, gear…" bind:value={query} autocomplete="off" />
    <p class="text-muted-foreground text-[12px]" aria-live="polite">{count} {count === 1 ? 'signal' : 'signals'}</p>
    <div class="-mx-1 max-h-[55dvh] overflow-y-auto px-1">
      {#each groups as g (g.family)}
        <section aria-labelledby="{uid}-{g.family}" class="mb-3">
          <h3 id="{uid}-{g.family}" class="text-muted-foreground mb-1 text-[11px] font-semibold tracking-wide uppercase">{g.label}</h3>
          <ul class="grid gap-1">
            {#each g.signals as d (d.id)}
              <li>
                <button
                  type="button"
                  class={cn('hover:bg-accent/50 focus-visible:ring-ring/60 flex w-full items-start gap-2 rounded-md border px-2.5 py-1.5 text-left outline-none focus-visible:ring-2', current === d.id && 'border-primary bg-primary/10')}
                  aria-current={current === d.id ? 'true' : undefined}
                  onclick={() => pick(d.id)}
                >
                  <span class="min-w-0 flex-1">
                    <span class="block text-[13px] font-medium">{signalWords(d.id)}</span>
                    <span class="text-muted-foreground mono block truncate text-[11px]">{d.id} · {kindWords(d)}{d.verified ? '' : ' · not verified yet'}</span>
                  </span>
                  {#if values}<span class="mono text-muted-foreground shrink-0 pt-0.5 text-[12px]">{readingText(readSignal(values, d.id), d)}</span>{/if}
                </button>
              </li>
            {/each}
          </ul>
        </section>
      {:else}
        <p class="text-muted-foreground py-6 text-center text-[13px]">No signal matches. Try fewer words.</p>
      {/each}
    </div>
    <Dialog.Footer>
      <Button variant="ghost" onclick={() => (open = false)}>Cancel</Button>
    </Dialog.Footer>
  </Dialog.Content>
</Dialog.Root>
