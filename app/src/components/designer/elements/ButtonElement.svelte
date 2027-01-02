<script lang="ts">
  /**
   * `button`: one key (ControlKey: the app's ActionButton behind its gate). Its face is its state
   * signal's, or that of the first of its `states` whose rule holds, which may also name the one
   * action a press then sends; `enabled` says when it can be pressed and why not. The real action is
   * the key's tooltip, and a line under the state where the words shown say something else. On a
   * view-only screen and in the designer's previews it is drawn and presses nothing. While its state is on
   * its way a key whose action follows the state takes no press (keys.ts `buttonNow`).
   */
  import type { ButtonEl } from '@/lib/designer/panel';
  import { aboutAction, blockedBy, buttonHint, buttonNow, controlName, keyFace, keyName, type ButtonNow } from '@/lib/designer/keys';
  import { defOf } from '@/lib/designer/pluginValues';
  import { readSignal, whyMissing } from '@/lib/designer/values';
  import { humanName } from '@/lib/telemetry';
  import type { RuleValues } from '@/lib/designer/rules';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';
  import ControlKey from './ControlKey.svelte';
  import KeyStill from './KeyStill.svelte';
  import '../controls.css';

  let { el, values, rule, pressable, preview = false, px = 15, wide = 1 }: { el: ButtonEl; values: TelemetrySignals | null; rule: RuleValues; pressable: boolean; preview?: boolean; px?: number; wide?: number } = $props();
  /** A key without a state or an icon of its own takes what its action is about. */
  const about = $derived(aboutAction(el.action));
  const state = $derived(el.state ?? about.state);
  const said = $derived(el.label ?? (state ? keyName(humanName(el.action)) : humanName(el.action)));
  const name = $derived(el.states?.length ? said : controlName(said, el.action, state, state ? defOf(state) : undefined));
  const now = $derived<ButtonNow>(
    el.states?.length
      ? buttonNow({ ...el, icon: el.icon ?? about.icon }, name, values, rule)
      : { face: keyFace({ label: name, icon: el.icon ?? about.icon, action: el.action, r: state ? readSignal(values, state) : null, def: state ? defOf(state) : undefined }), action: el.action, index: -1 },
  );
  // A key whose action follows its state cannot say what it would press while that is not known.
  const lost = $derived(!!el.states?.some((s) => s.action && s.action !== el.action) && now.face.look === 'unknown');
  const reason = $derived(blockedBy(el.enabled, rule) ?? (lost ? (now.lost ? whyMissing(now.lost) : 'No data from the game') : (now.wait ?? null)));
  const real = $derived(humanName(now.action));
  const hint = $derived(buttonHint(el, name, real, now.face));
</script>

<div class="cp-button" data-view={pressable ? undefined : ''}>
  {#if preview || !pressable}
    <KeyStill face={now.face} {reason} {hint} {px} {wide} words={preview ? `${real}, preview` : `${real}, view only`} />
  {:else}
    <ControlKey action={now.action} face={now.face} {reason} {hint} {px} {wide} />
  {/if}
</div>
