<script lang="ts">
  /**
   * The press of an indicator (`press` on a lamp, a gauge, a bar...), laid over it: a real button the
   * size of its place, with nothing of the reading in it. The indicator under it is drawn as ever and
   * its colour is only what it reads; a press shows its answer in words along the bottom for a moment.
   *
   * ControlKey cannot do it (its ActionButton sends one action, and this has two), so it takes the parts
   * they share: the hold machine and its handlers (lib/cockpit/holdPress.svelte.ts), the press guard, the
   * answers (lib/designer/keys.ts), the risky half of a switch (lib/cockpit/offHold.ts) and the controls
   * store, whose gate decides every press. What is sent: lib/designer/press.ts, one action a press.
   *
   * At rest it shows that it presses: a thin edge and, at the lower right, a filled corner for a tap, a
   * ring for a hold, a ring and "!" for a dangerous action. A mark broken into dashes: that half cannot be sent now. Dashed edge: it cannot be pressed now, why is in
   * the panel's head. In a preview it is only drawn.
   */
  import { untrack } from 'svelte';
  import HoldRing from '@/components/telemetry/controls/HoldRing.svelte';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';
  import { HINT_MS } from '@/lib/cockpit/cockpitPress.svelte';
  import { HoldPress } from '@/lib/cockpit/holdPress.svelte';
  import { offHold } from '@/lib/cockpit/offHold';
  import { CHANGED_WORDS, blockedBy, guardAction, guardClick, guardDown, guardStart, guardUp, keyLine, type GuardState } from '@/lib/designer/keys';
  import { reportKeyOff } from '@/lib/designer/keysOff.svelte';
  import { DANGEROUS_ACTIONS, type DrawElement, type LampItem, type Press } from '@/lib/designer/panel';
  import { pressDoes, pressPlan, pressReading, pressSends, type PressPlan } from '@/lib/designer/press';
  import type { RuleValues } from '@/lib/designer/rules';
  import { controls } from '@/lib/stores/controls.svelte';
  import { humanName } from '@/lib/telemetry';
  import '../press.css';

  let { el, values, rule, now, pressable }: { el: DrawElement | LampItem; values: TelemetrySignals | null; rule: RuleValues; now: number; pressable: boolean } = $props();

  const press = $derived<Press>(('press' in el && el.press) || {});
  // Its answers come with the control states: read while it can be pressed.
  $effect(() => (pressable ? controls.hold() : undefined));

  const plan = $derived(
    pressPlan(press, {
      dangerous: (a) => DANGEROUS_ACTIONS.includes(a) || controls.dangerous.includes(a),
      risky: (a) => (pressable ? offHold(a, controls.index.byAction.get(a)) : null),
    }),
  );
  const views = $derived([...new Set([plan?.tap, plan?.hold])].flatMap((a) => (a && pressable ? [controls.view(a)] : [])));
  const pending = $derived(views.some((v) => v.pending));
  /** Why nothing of it can be pressed now. */
  const off = $derived(!pressable ? null : (blockedBy(press.enabled, rule) ?? (views.length === 0 ? 'Not available now' : views.every((v) => v.disabled) ? views[0]!.disabled : null)));
  reportKeyOff(() => off);

  const key = $derived(plan ? `${plan.mode}|${plan.tap}|${plan.hold}` : '');
  // Just drawn under the finger (a switch turned over) counts as just changed.
  let guard = $state.raw<GuardState>(guardStart(untrack(() => key), performance.now()));
  $effect.pre(() => {
    const k = key;
    untrack(() => (guard = guardAction(guard, k, performance.now())));
  });

  let note = $state('');
  let timer: ReturnType<typeof setTimeout> | null = null;
  $effect(() => () => {
    if (timer) clearTimeout(timer);
  });
  function say(words: string) {
    note = words;
    if (timer) clearTimeout(timer);
    timer = setTimeout(() => (note = ''), HINT_MS);
  }

  /** What the press began with: its release sends only that. */
  let pin: { plan: PressPlan; at: number } | null = null;
  const hp = new HoldPress(() => ({ swiped: true, mode: plan?.mode ?? 'tap', inert: off !== null || pending, target: `${key}|${controls.shipClass}` }), {
    begin: () => {
      pin = plan && { plan, at: Date.now() };
      guard = guardDown(guard, performance.now());
      note = '';
    },
    result: (r) => {
      if (!r.send) {
        if (r.note !== 'holding' && r.note !== 'armed' && r.note !== 'ready_off') guard = guardUp(guard);
        if (r.note === 'hold_to_arm') say('Hold 1 second');
        else if (r.note === 'expired') say('Not sent: held too long');
        return;
      }
      const from = r.send.kind === 'click' ? plan : pin?.plan;
      const heldFor = pin ? Date.now() - pin.at : 0;
      const settled = guardClick(guard, performance.now()) !== null;
      guard = guardUp(guard);
      pin = null;
      if (!from || off !== null || pending) return;
      if (!settled) return say(CHANGED_WORDS);
      const s = pressSends(from, r.send, heldFor);
      if (!s) return say(from.hold ? `Hold: ${humanName(from.hold)}` : '');
      const v = controls.view(s.action);
      if (v.disabled) return say(v.disabled);
      if (hp.el) controls.opener = hp.el;
      if (s.armed) controls.arm(s.action);
      else controls.tap(s.action);
    },
  });

  let focused = $state(false);
  const reading = $derived(pressReading(el, values, rule, now));
  // A figure moves five times a second: while the button has the focus its name keeps the one it had, or it would be read out on and on.
  let kept = $state<string | null>(null);
  /** Why this half alone cannot be sent (all of it: `off`, said once). */
  const halfOff = (a: string): string | null => (pressable && off === null ? controls.view(a).disabled : null);
  const does = $derived(plan ? pressDoes(plan, halfOff) : '');
  const spoken = $derived([`${kept ?? reading.text}.`, does, off ? `${off}.` : ''].filter(Boolean).join(' '));

  /** The words along the bottom: what a press under way will send, a hint, the answer, or (by keyboard, where there is room beside the reading) what it does. */
  const line = $derived.by((): { text: string; tone?: 'ok' | 'warn' | 'danger'; still?: true } | null => {
    if (!plan || !pressable) return null;
    if (hp.pressing) {
      if (hp.armed) return { text: `Let go: ${humanName((plan.mode === 'arm' ? plan.tap : plan.hold)!)}`, tone: plan.mode === 'arm' ? 'danger' : undefined };
      if (hp.hs.ring || !plan.tap) return { text: `Hold: ${humanName((plan.mode === 'arm' ? plan.tap : plan.hold)!)}` };
      return { text: humanName(plan.tap) };
    }
    if (note) return { text: note, tone: 'warn' };
    const busy = views.find((v) => v.word || v.phase);
    const said = busy ? keyLine(busy, { said: '', off: off !== null, hint: '', asks: controls.kind === 'local' }) : null;
    if (said?.answer) return { text: said.answer, tone: said.tone ?? undefined };
    return focused ? { text: off ?? does, still: true } : null;
  });
  const noMenu = (e: Event) => e.preventDefault();
</script>

{#snippet marks()}
  <span class="cp-press-marks" aria-hidden="true">
    {#if plan?.mode === 'arm'}<span class="cp-press-ask">!</span>{/if}
    {#if plan?.mode === 'arm' || press.hold || plan?.hold}<svg viewBox="0 0 8 8" data-mark="hold" data-out={(!!plan?.hold && halfOff(plan.hold) !== null) || undefined}><circle cx="4" cy="4" r="3" /></svg>{/if}
    {#if plan?.tap && plan.mode !== 'arm'}<svg viewBox="0 0 8 8" data-mark="tap" data-out={halfOff(plan.tap) !== null || undefined}><path d="M8 0V8H0Z" /></svg>{/if}
  </span>
{/snippet}

{#if !pressable}
  <span class="cp-press" data-still data-ask={plan?.mode === 'arm' || undefined}>{@render marks()}</span>
{:else}
  <button
    bind:this={hp.el}
    type="button"
    class="cp-press"
    data-hold={(plan && plan.mode !== 'tap') || undefined}
    data-ask={plan?.mode === 'arm' || undefined}
    data-off={off !== null || undefined}
    data-down={hp.pressing || undefined}
    aria-label={spoken}
    aria-disabled={off !== null || pending ? 'true' : undefined}
    aria-busy={pending || undefined}
    onpointerdown={hp.down}
    onpointermove={hp.move}
    onpointerup={hp.up}
    onpointercancel={hp.pcancel}
    onlostpointercapture={hp.lost}
    onfocus={(e) => {
      focused = e.currentTarget.matches(':focus-visible');
      kept = reading.figure ? reading.text : null;
    }}
    onblur={() => {
      focused = false;
      kept = null;
      hp.blur();
    }}
    onkeydown={hp.key}
    onkeyup={hp.key}
    oncontextmenu={noMenu}
    onclick={hp.click}
  >
    {@render marks()}
    {#if line}<span class="cp-press-say" data-tone={line.tone} data-still={line.still} aria-hidden="true">{line.text}</span>{/if}
    {#if hp.pressing && hp.hs.ring}<HoldRing progress={hp.progress} danger={plan?.mode === 'arm'} />{/if}
  </button>
  <span class="cp-sr" role="status">{note}</span>
{/if}
