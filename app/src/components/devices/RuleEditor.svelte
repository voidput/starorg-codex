<script lang="ts">
  /**
   * Customise one binding (devices spec section 7, task D15): its rules in order (the first that
   * matches decides), each with a condition, what the light shows and a blink; a swatch grid of
   * only the colours this light can show; the binding's priority and its switch. "Back to the
   * defaults" stores no map, so better defaults in a later version reach it. Keyboard: every
   * control is a button or a field; the swatch grid opens for one rule at a time.
   */
  import { untrack } from 'svelte';
  import ArrowDown from '@lucide/svelte/icons/arrow-down';
  import ArrowUp from '@lucide/svelte/icons/arrow-up';
  import Trash from '@lucide/svelte/icons/trash-2';
  import * as Dialog from '@/components/ui/dialog';
  import { Button } from '@/components/ui/button';
  import { Input } from '@/components/ui/input';
  import { Switch } from '@/components/ui/switch';
  import Choice from './Choice.svelte';
  import SelectField from '@/components/common/SelectField.svelte';
  import type { BindingInput, BindingRule, DeviceBinding, DeviceOutput, RuleBlink, RuleWhen, SignalInfo } from '@/lib/contract/devices';
  import { BLINK_OPTIONS, colourName, draftProblem, draftRules, moveRule, showText, signalName, whenChoices, whenKey, whenText } from '@/lib/devices';
  import { cn } from '@/lib/utils';

  let {
    open = $bindable(false),
    binding,
    output,
    signal,
    busy = false,
    onsave,
  }: {
    open: boolean;
    binding: DeviceBinding | null;
    output: DeviceOutput | null;
    signal: SignalInfo | undefined;
    busy?: boolean;
    onsave: (input: BindingInput) => void;
  } = $props();

  let rules = $state<BindingRule[]>([]);
  let priority = $state('');
  let enabled = $state(true);
  /** The rule whose swatch grid is open. */
  let picking = $state<number | null>(null);
  const bindingKey = $derived(binding ? `${binding.index}|${binding.signal}|${open}` : '');

  $effect(() => {
    // A fresh draft each time the editor opens for a binding (a primitive key).
    if (!bindingKey) return;
    untrack(() => {
      if (!open || !binding) return;
      rules = draftRules(binding);
      priority = binding.priority === null ? '' : String(binding.priority);
      enabled = binding.enabled;
      picking = null;
    });
  });

  const choices = $derived(whenChoices(signal));
  const whenOptions = $derived(choices.map((w) => ({ id: whenKey(w), label: whenText(w).replace(/ 25$/, ' a number') })));
  const colours = $derived(Array.isArray(output?.colours) ? output.colours : []);
  const SPECIAL = [
    { id: 'off', label: 'Off' },
    { id: 'release', label: "Device's own colour" },
    { id: 'pass', label: 'Next binding decides' },
  ];
  const problem = $derived(draftProblem(rules) ?? (priority.trim() && !/^-?\d{1,5}$/.test(priority.trim()) ? 'Priority is a whole number.' : null));

  function setWhen(i: number, key: string) {
    const w = choices.find((c) => whenKey(c) === key);
    if (!w) return;
    const prev = rules[i]!.when;
    const value = 'value' in prev ? prev.value : 'value' in w ? w.value : 0;
    const next: RuleWhen = w.kind === 'below' || w.kind === 'at_least' ? { kind: w.kind, value } : { ...w };
    rules[i] = { ...rules[i]!, when: next };
  }

  function setValue(i: number, v: string) {
    const w = rules[i]!.when;
    if (w.kind === 'below' || w.kind === 'at_least') rules[i] = { ...rules[i]!, when: { kind: w.kind, value: v.trim() === '' ? Number.NaN : Number(v) } };
  }

  function setShow(i: number, show: string) {
    rules[i] = { ...rules[i]!, show };
    picking = null;
  }

  function setBlink(i: number, blink: RuleBlink) {
    rules[i] = { ...rules[i]!, blink };
  }

  function add() {
    rules = [...rules, { when: { kind: 'any' }, show: 'off', blink: 'none' }];
  }

  function save(defaults = false) {
    if (!binding) return;
    const p = priority.trim();
    onsave({
      output: binding.output,
      signal: binding.signal,
      enabled,
      priority: p ? Number(p) : null,
      rules: defaults ? null : rules.map((r) => ({ when: r.when, show: r.show, blink: r.blink })),
    });
  }

  const swatchStyle = (show: string) => (show.startsWith('#') ? `background:${show}` : undefined);
</script>

<Dialog.Root bind:open>
  <Dialog.Content class="flex max-h-[90vh] flex-col sm:max-w-2xl">
    {#if binding && output}
      <Dialog.Header>
        <Dialog.Title>Customise {output.label}: {signalName(binding.signal)}</Dialog.Title>
        <Dialog.Description>Rules are tried from the top; the first that matches decides what the light shows. Colours are the ones this light can show.</Dialog.Description>
      </Dialog.Header>
      <div class="min-h-0 flex-1 overflow-y-auto pr-1">
        <ol class="grid gap-2" aria-label="Rules">
          {#each rules as r, i (i)}
            <li class="grid gap-2 rounded-md border p-2">
              <div class="flex flex-wrap items-center gap-2">
                <span class="text-muted-foreground text-[12px]">{i + 1}.</span>
                <SelectField options={whenOptions} value={whenKey(r.when)} onchange={(k) => setWhen(i, k)} ariaLabel="When (rule {i + 1})" class="min-h-11" />
                {#if r.when.kind === 'below' || r.when.kind === 'at_least'}
                  <Input type="number" class="min-h-11 w-28" aria-label="Number (rule {i + 1})" value={Number.isFinite(r.when.value) ? String(r.when.value) : ''} oninput={(e) => setValue(i, (e.currentTarget as HTMLInputElement).value)} />
                {/if}
                <span class="ml-auto flex gap-1">
                  <Button size="icon" variant="ghost" class="size-11" aria-label="Move rule {i + 1} up" disabled={i === 0} onclick={() => (rules = moveRule(rules, i, -1))}><ArrowUp /></Button>
                  <Button size="icon" variant="ghost" class="size-11" aria-label="Move rule {i + 1} down" disabled={i === rules.length - 1} onclick={() => (rules = moveRule(rules, i, 1))}><ArrowDown /></Button>
                  <Button size="icon" variant="ghost" class="size-11" aria-label="Remove rule {i + 1}" onclick={() => (rules = rules.filter((_, j) => j !== i))}><Trash /></Button>
                </span>
              </div>
              <div class="flex flex-wrap items-center gap-2">
                <span class="text-[12px]">Shows</span>
                <Button
                  variant="outline"
                  class="min-h-11 gap-2"
                  aria-expanded={picking === i}
                  aria-controls="swatches-{i}"
                  onclick={() => (picking = picking === i ? null : i)}
                >
                  <span class={cn('inline-block size-5 rounded-full border', !r.show.startsWith('#') && 'bg-transparent')} style={swatchStyle(r.show)} aria-hidden="true"></span>
                  {showText(r.show)}
                </Button>
                <Choice options={BLINK_OPTIONS} value={r.blink} ariaLabel="Blink (rule {i + 1})" onchange={(b) => setBlink(i, b)} />
              </div>
              {#if picking === i}
                <div id="swatches-{i}" class="grid gap-2" role="group" aria-label="Colours this light can show">
                  <div class="flex flex-wrap gap-1">
                    {#each colours as c (c)}
                      <button
                        type="button"
                        class={cn('focus-visible:ring-ring/60 size-11 rounded-md border outline-none focus-visible:ring-2', r.show === c && 'ring-primary ring-2')}
                        style="background:{c}"
                        aria-label={colourName(c)}
                        aria-pressed={r.show === c}
                        title={colourName(c)}
                        onclick={() => setShow(i, c)}
                      ></button>
                    {/each}
                  </div>
                  <div class="flex flex-wrap gap-2">
                    {#each SPECIAL as sp (sp.id)}
                      <Button size="sm" variant={r.show === sp.id ? 'default' : 'outline'} class="min-h-11" aria-pressed={r.show === sp.id} onclick={() => setShow(i, sp.id)}>{sp.label}</Button>
                    {/each}
                  </div>
                </div>
              {/if}
            </li>
          {/each}
        </ol>
        <Button variant="outline" class="mt-2 min-h-11" disabled={rules.length >= 16} onclick={add}>Add a rule</Button>
        <div class="mt-4 grid gap-3 border-t pt-3">
          <label class="flex min-h-11 items-center gap-2.5">
            <Switch bind:checked={enabled} />
            <span>This binding is on</span>
          </label>
          <label class="grid max-w-xs gap-1 text-[12px]">
            <span>Priority: higher goes first on a light with more than one binding. Leave it empty for the signal's default.</span>
            <Input inputmode="numeric" class="min-h-11" bind:value={priority} placeholder="Default" />
          </label>
        </div>
      </div>
      {#if problem}<p class="text-destructive text-[12px]" role="alert">{problem}</p>{/if}
      <Dialog.Footer class="flex-wrap gap-2">
        <Button variant="outline" class="min-h-11" disabled={busy} onclick={() => save(true)}>Back to the defaults</Button>
        <Button variant="outline" class="min-h-11" disabled={busy} onclick={() => (open = false)}>Cancel</Button>
        <Button class="min-h-11" disabled={busy || !!problem} onclick={() => save(false)}>Save</Button>
      </Dialog.Footer>
    {/if}
  </Dialog.Content>
</Dialog.Root>
