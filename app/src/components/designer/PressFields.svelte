<script lang="ts">
  /**
   * "Press" on an indicator or a lamp of a grid (docs/plans/specs/cockpit-controls.md): its tap and its
   * hold action, picked as a button's are, and when it can be pressed. Every edit hands up the whole
   * `press`, or undefined when nothing is left of it; the parser checks it again on save.
   */
  import X from '@lucide/svelte/icons/x';
  import { Button } from '@/components/ui/button';
  import { Input } from '@/components/ui/input';
  import ActionPicker from './ActionPicker.svelte';
  import RuleBuilder from './RuleBuilder.svelte';
  import { DANGEROUS_ACTIONS, MAX_BANNER_TEXT, type Press } from '@/lib/designer/panel';
  import type { Rule } from '@/lib/designer/rules';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';
  import { offHold } from '@/lib/cockpit/offHold';
  import { TOUCH_MIN_PX } from '@/lib/designer/shapes';
  import { humanName } from '@/lib/telemetry';

  let { press, name = '', values, onchange, readonly = false }: { press: Press | undefined; /** Whose press, where several stand under each other ("Gear"). */ name?: string; values: TelemetrySignals | null; onchange: (p: Press | undefined, key?: string) => void; readonly?: boolean } = $props();

  const uid = $props.id();
  let picking = $state<'tap' | 'hold' | null>(null);
  let refused = $state(false);
  const HALVES = [
    { how: 'tap', words: 'Tap action' },
    { how: 'hold', words: 'Hold action' },
  ] as const;
  const dangerous = $derived(!!press?.tap && DANGEROUS_ACTIONS.includes(press.tap));

  function set(patch: Partial<Press>, key?: string) {
    const next = Object.fromEntries(Object.entries({ ...press, ...patch }).filter(([, v]) => v !== undefined)) as Press;
    onchange(next.tap || next.hold ? next : undefined, key);
  }
  function picked(a: string) {
    const how = picking;
    picking = null;
    if (!how) return;
    refused = how === 'hold' && DANGEROUS_ACTIONS.includes(a);
    if (refused) return;
    // A dangerous tap is armed by holding: there is no other hold beside it.
    set(how === 'tap' && DANGEROUS_ACTIONS.includes(a) ? { tap: a, hold: undefined } : { [how]: a });
  }
</script>

<fieldset class="grid gap-1.5" data-press-fields>
  <legend class="mb-1 text-[12px] font-medium">Press{name ? `: ${name}` : ''} <span class="text-muted-foreground font-normal">· optional</span></legend>
  {#each HALVES as h (h.how)}
    {@const value = press?.[h.how]}
    <div class="grid gap-1">
      <span class="text-[12px]">{h.words}</span>
      <div class="flex items-center gap-1">
        <Button variant="outline" size="sm" class="min-w-0 flex-1 justify-start" disabled={readonly || (h.how === 'hold' && dangerous)} aria-label="{name ? `${name}, ` : ''}{h.words}: {value ? humanName(value) : 'none'}" onclick={() => (picking = h.how)}><span class="truncate">{value ? humanName(value) : 'None'}</span></Button>
        {#if value}<Button size="icon-sm" variant="ghost" aria-label="Clear {name ? `${name}, ` : ''}{h.words.toLowerCase()}" disabled={readonly} onclick={() => set({ [h.how]: undefined })}><X aria-hidden="true" /></Button>{/if}
      </div>
    </div>
  {/each}
  {#if refused}<p class="text-destructive text-[12px]" role="alert">A dangerous action cannot be the hold action. Set it as the tap action: it is then held 1 second to arm.</p>{/if}
  {#if dangerous}<p class="text-destructive text-[12px]">Dangerous: it is held 1 second to arm and sent when you let go. It leaves no hold action.</p>
  {:else if press?.tap && press.hold && offHold(press.tap)}<p class="text-warning text-[12px]">A tap never does this action's risky half ("{offHold(press.tap)}"), and the hold is taken. For on and off, use the on action as the tap and the off action as the hold.</p>
  {:else if press?.tap && offHold(press.tap)}<p class="text-muted-foreground text-[11.5px]">Its risky half ("{offHold(press.tap)}") is held 0.6 seconds, not tapped.</p>{/if}
  {#if press}
    <RuleBuilder label="{name ? `${name}: can` : 'Can'} be pressed when" none="Always" empty="Whenever the game takes it." rule={press.enabled?.when} {values} onchange={(r: Rule | undefined) => set({ enabled: r ? { when: r, ...(press.enabled?.reason ? { reason: press.enabled.reason } : {}) } : undefined })} />
    {#if press.enabled}
      <div class="grid gap-1">
        <label for="{uid}-reason" class="text-[12px] font-medium">Words shown when it cannot</label>
        <Input id="{uid}-reason" value={press.enabled.reason ?? ''} maxlength={MAX_BANNER_TEXT} disabled={readonly} oninput={(e) => set({ enabled: { when: press.enabled!.when, ...(e.currentTarget.value.trim() ? { reason: e.currentTarget.value.slice(0, MAX_BANNER_TEXT) } : {}) } }, 'press.reason')} />
      </div>
    {/if}
  {/if}
  <p class="text-muted-foreground text-[11.5px]">It still shows its reading. A corner mark shows a tap, a ring a hold. One press sends one action; a hold takes 0.6 seconds. For touch make it at least {TOUCH_MIN_PX} px each way. A stream and the game overlay never press.</p>
</fieldset>

<ActionPicker bind:open={() => picking !== null, (v) => !v && (picking = null)} armed current={(picking && press?.[picking]) || ''} onpick={picked} />
