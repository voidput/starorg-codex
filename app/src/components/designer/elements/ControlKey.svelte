<script lang="ts">
  /**
   * One pressable key of a panel: the app's ActionButton (its press book, the Rust gate behind
   * `telemetry_trigger`, the question for dangerous actions) with the panel's own face. There is no
   * other way to press here, and one press sends one action.
   *
   * The action may depend on a state, so it is fixed when the finger (or the key) goes down; if it
   * had changed in the 300 ms before that, the press is ignored and the key says so
   * (lib/designer/keys.ts, the press guard).
   *
   * The risky half of a switch is held 0.6 s, not tapped (ActionButton `guard`, lib/cockpit/offHold.ts).
   */
  import { untrack } from 'svelte';
  import ActionButton from '@/components/telemetry/controls/ActionButton.svelte';
  import { controls } from '@/lib/stores/controls.svelte';
  import { CHANGED_WORDS, guardAction, guardClick, guardDown, guardStart, guardUp, type GuardState, type KeyFaceView } from '@/lib/designer/keys';
  import type { ButtonView } from '@/lib/cockpit/press';
  import KeyFace from './KeyFace.svelte';
  import { reportKeyOff } from '@/lib/designer/keysOff.svelte';

  let { action, face, reason = null, why: _why = true, hint = '', knob = null, name = null, like = undefined, px = 15, wide = 1 }: { action: string; face: KeyFaceView; reason?: string | null; /** Kept for callers: the reason is never on the key now, its panel says it once. */ why?: boolean; hint?: string; knob?: 'on' | 'off' | null; name?: string | null; /** Sizes the name as if it were this text (KeyFace `like`): keys side by side share one size. */ like?: string; px?: number; wide?: number } = $props();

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
  /** Whether this press may go: not when the action had just changed under it (and says so). */
  function settled(): boolean {
    if (guardClick(guard, performance.now()) !== null) return true;
    note = CHANGED_WORDS;
    if (timer) clearTimeout(timer);
    timer = setTimeout(() => (note = ''), 1800);
    return false;
  }
  function click(e: MouseEvent) {
    // The click of a held press is that press's own: its release has asked already.
    const go = e.target instanceof Element && e.target.closest('[data-hold]') !== null && e.detail !== 0 ? true : settled();
    // This press is over once its click has been handled.
    setTimeout(() => (guard = guardUp(guard)), 0);
    if (go) return;
    e.stopPropagation();
    e.preventDefault();
  }

  type Sub = { text: string; tone: 'ok' | 'warn' | 'danger' | null };
  function subOf(v: ButtonView): Sub {
    if (note) return { text: note, tone: 'warn' };
    if (v.word) return { text: v.word.text, tone: v.word.ok ? 'ok' : 'warn' };
    if (v.phase === 'sending') return { text: 'Sending\u2026', tone: null };
    if (v.phase === 'waiting') return { text: 'Sent, waiting\u2026', tone: null };
    // Why it cannot be pressed: in its tooltip and spoken name, and once in the panel's head; the face only dims.
    if (reason !== null || v.disabled) return { text: '', tone: null };
    if (v.dangerous && controls.kind === 'local') return { text: 'Asks first', tone: 'danger' };
    if (v.warns) return { text: v.warns, tone: 'warn' };
    return { text: hint, tone: null };
  }
  const now = $derived(controls.view(sends));
  // (`face` is ActionButton's snippet below.)
  const drawn = $derived(now.warns && face.tone !== 'danger' ? { ...face, tone: 'warn' as const } : face);
  const dim = $derived(reason !== null || !!now.disabled);
  /** Why it cannot be pressed now, if so. */
  const off = $derived(reason ?? now.disabled ?? null);
  reportKeyOff(() => off);
  const spoken = $derived(off ? `${name ?? [face.label, face.word].filter(Boolean).join(' ')}, ${off}` : name);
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
  <ActionButton cell={{ kind: 'one', action: sends }} size="bar" blocked={reason} guard={settled} name={spoken} tip={off} class="cp-ab">
    {#snippet face(v)}
      {@const s = subOf(v)}
      <KeyFace face={drawn} sub={s.text} subTone={s.tone} cool={v.word?.ok === true} {knob} {like} {px} {wide} />
    {/snippet}
  </ActionButton>
</span>
