<script lang="ts">
  /**
   * One sound choice as a native select (keyboard and screen readers for free): silent, spoken,
   * a built-in tone, a tone then spoken, or one of the user's own sounds. `defaultLabel` adds a
   * first "Default (...)" entry that clears the rule's own choice (`onchange(null)`).
   */
  import type { TelemetrySoundChoice, TelemetrySoundFile } from '@/lib/contract/telemetry';
  import { TONE_LABELS } from '@/lib/alertTones';
  import { choiceKey, parseChoiceKey } from '@/lib/soundPlan';

  let {
    id,
    label,
    value,
    tones,
    files = [],
    defaultLabel = null,
    disabled = false,
    touch = false,
    onchange,
  }: {
    id: string;
    /** For screen readers (the visible label is outside). */
    label: string;
    /** The choice now; null when the default applies (with `defaultLabel`). */
    value: TelemetrySoundChoice | null;
    tones: readonly string[];
    files?: readonly TelemetrySoundFile[];
    defaultLabel?: string | null;
    disabled?: boolean;
    /** Always 44 px tall (it is on any touch screen: `pointer-coarse`). */
    touch?: boolean;
    onchange: (c: TelemetrySoundChoice | null) => void;
  } = $props();

  const key = $derived(value ? choiceKey(value) : 'default');
  const missing = $derived(value?.kind === 'file' && !files.some((f) => f.id === (value as { file: string }).file));

  function pick(k: string) {
    if (k === 'default') return onchange(null);
    const c = parseChoiceKey(k);
    if (c) onchange(c);
  }
</script>

<select
  {id}
  class="border-input bg-background text-foreground focus-visible:ring-ring max-w-full min-w-0 rounded-md border px-2 text-[12px] focus-visible:ring-2 focus-visible:outline-none {touch ? 'h-11' : 'h-8 pointer-coarse:h-11'}"
  aria-label={label}
  value={key}
  {disabled}
  onchange={(e) => pick(e.currentTarget.value)}
  data-sound-choice={id}
>
  {#if defaultLabel}<option value="default">{defaultLabel}</option>{/if}
  <option value="silent">Silent</option>
  <option value="speech">Spoken callout</option>
  <optgroup label="Tones">
    {#each tones as t (t)}<option value={`tone:${t}`}>{TONE_LABELS[t] ?? t}</option>{/each}
  </optgroup>
  <optgroup label="Tone, then spoken">
    {#each tones as t (t)}<option value={`tone_speech:${t}`}>{TONE_LABELS[t] ?? t} + spoken</option>{/each}
  </optgroup>
  {#if files.length || missing}
    <optgroup label="Your sounds">
      {#each files as f (f.id)}<option value={`file:${f.id}`}>Own: {f.name}</option>{/each}
      {#if missing}<option value={key}>Missing sound</option>{/if}
    </optgroup>
  {/if}
</select>
