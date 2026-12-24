<script lang="ts">
  /**
   * One pressable key of a panel: the app's ActionButton (its press book, the Rust gate behind
   * `telemetry_trigger`, the question for dangerous actions) with the panel's own face. There is no
   * other way to press here, and one press sends one action.
   *
   * The action may depend on a state, so it is fixed when the finger (or the key) goes down; if it
   * had changed in the 300 ms before that, the press is ignored and the key says so
   * (lib/designer/keys.ts, the press guard).
   */
  import { untrack } from 'svelte';
  import ActionButton from '@/components/telemetry/controls/ActionButton.svelte';
  import { controls } from '@/lib/stores/controls.svelte';
  import { CHANGED_WORDS, guardAction, guardClick, guardDown, guardStart, guardUp, type GuardState, type KeyFaceView } from '@/lib/designer/keys';
  import type { ButtonView } from '@/lib/cockpit/press';
  import KeyFace from './KeyFace.svelte';

  let { action, face, reason = null, why = true, hint = '', knob = null, name = null, px = 15, wide = 1 }: { action: string; face: KeyFaceView; reason?: string | null; /** Show the reason on the key (off: its element says it once). */ why?: boolean; hint?: string; knob?: 'on' | 'off' | null; name?: string | null; px?: number; wide?: number } = $props();

  // Its answers come with the control states: read while a key is drawn.
  $effect(() => controls.hold());

  let guard = $state.raw<GuardState>(guardStart(untrack(() => action)));
  $effect.pre(() => {
    const a = action;
    untrack(() => (guard = guardAction(guard, a, performance.now())));
  });
  /** What a press sends: the action it began with. */
  const sends = $derived(guard.held?.action ?? action);
  let note = $state('');
  let timer: ReturnType<typeof setTimeout> | null = null;
  let letGo: ReturnType<typeof setTimeout> | null = null;
  $effect(() => () => {
    if (timer) clearTimeout(timer);
    if (letGo) clearTimeout(letGo);
  });

  function down() {
    if (letGo) clearTimeout(letGo);
    letGo = null;
    guard = guardDown(guard, performance.now());
  }
  /** Up anywhere, or cancelled. A touch's click comes a little after its up (and after its leave), so the action it began with is kept until then. */
  function up() {
    if (!guard.held || letGo) return;
    letGo = setTimeout(() => {
      letGo = null;
      guard = guardUp(guard);
    }, 400);
  }
  function click(e: MouseEvent) {
    const go = guardClick(guard, performance.now()) !== null;
    // This press is over once its click has been handled.
    setTimeout(() => (guard = guardUp(guard)), 0);
    if (go) return;
    e.stopPropagation();
    e.preventDefault();
    note = CHANGED_WORDS;
    if (timer) clearTimeout(timer);
    timer = setTimeout(() => (note = ''), 1800);
  }

  type Sub = { text: string; tone: 'ok' | 'warn' | 'danger' | null };
  function subOf(v: ButtonView): Sub {
    if (note) return { text: note, tone: 'warn' };
    if (v.word) return { text: v.word.text, tone: v.word.ok ? 'ok' : 'warn' };
    if (v.phase === 'sending') return { text: 'Sending\u2026', tone: null };
    if (v.phase === 'waiting') return { text: 'Sent, waiting\u2026', tone: null };
    if (reason !== null) return { text: why ? reason : '', tone: null };
    if (v.disabled) return { text: v.disabled, tone: null };
    if (v.dangerous && controls.kind === 'local') return { text: 'Asks first', tone: 'danger' };
    if (v.warns) return { text: v.warns, tone: 'warn' };
    return { text: hint, tone: null };
  }
  const now = $derived(controls.view(sends));
  // (`face` is ActionButton's snippet below.)
  const drawn = $derived(now.warns && face.tone !== 'danger' ? { ...face, tone: 'warn' as const } : face);
  const dim = $derived(reason !== null || !!now.disabled);
</script>

<svelte:window onpointerup={up} onpointercancel={up} onkeyup={up} />

<!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
<span
  class="cp-key"
  data-look={now.pending ? 'moving' : face.look}
  data-tone={drawn.tone === 'warn' || drawn.tone === 'danger' ? drawn.tone : undefined}
  data-dim={dim || undefined}
  data-ask={now.dangerous || undefined}
  onpointerdowncapture={down}
  onkeydowncapture={(e) => (e.key === 'Enter' || e.key === ' ') && !e.repeat && down()}
  onclickcapture={click}
>
  <ActionButton cell={{ kind: 'one', action: sends }} size="bar" blocked={reason} {name} class="cp-ab">
    {#snippet face(v)}
      {@const s = subOf(v)}
      <KeyFace face={drawn} sub={s.text} subTone={s.tone} cool={v.word?.ok === true} {knob} {px} {wide} />
    {/snippet}
  </ActionButton>
</span>
