<script lang="ts">
  /**
   * One state light (`lamp`, an item of `lamps`, a button on a view-only screen): its label and
   * its state in words, so colour is never the only signal; variants dot and tile (the look). A
   * state still settling carries a still hatch band (nothing blinks). Its colours cross over when the
   * state changes, and a lamp that turns worse is washed once in its tone (lib/designer/glide.ts
   * `Rise`; never for the state it opens in). A control group that was
   * never seen changing in a real session (`verified` false) reads UNKNOWN: never a guess.
   */
  import type { IconName, Tone } from '@/lib/designer/panel';
  import type { SignalDef } from '@/lib/designer/signals';
  import { TONE_WORD, isMissing, readingText, type Reading } from '@/lib/designer/values';
  import { isSentId } from '@/lib/designer/sent';
  import { inUtc } from '@/lib/designer/zone';
  import { Rise } from '@/lib/designer/glide';
  import MissingFace from './MissingFace.svelte';
  import PanelIcon from './PanelIcon.svelte';

  let { label, icon, map, r, def, tone, wrong = false }: { label: string; icon?: IconName; map?: Record<string, string>; r: Reading; def: SignalDef | undefined; tone: Tone | null; wrong?: boolean } = $props();
  const utc = inUtc();
  const unverified = $derived(!!def && def.family === 'control' && !def.verified);
  /** A warning light that is fine is not lit. */
  const fine = $derived(r.t === 'state' && (r.key === 'nominal' || r.key === 'OK' || r.key === 'NOM'));
  /** What this app last sent is not what is so: never lit. */
  const sent = $derived(!!def && isSentId(def.id));
  const lit = $derived(!unverified && !sent && !fine && ((r.t === 'state' && (r.on === true || (r.on === null && !['OFF', 'off', 'none', 'NONE', 'UP', 'STOWED', 'COUPLED'].includes(r.key)))) || (r.t === 'bool' && r.v) || (r.t === 'alert' && r.active)));
  /** The state's length in characters: the word shrinks to fit its cell (customPanel.css). */
  const wordLength = $derived(wrong || isMissing(r) ? 7 : unverified ? 7 : readingText(r, def, { map, utc }).length);
  const pending = $derived(!unverified && r.t === 'state' && r.pending);
  const shown = $derived(unverified || wrong || isMissing(r) ? null : tone);
  const rises = new Rise();
  /** How many times it turned worse since it was drawn: each one starts its wash again. No reading (null) keeps the tone before; a lamp without a tone is calm. */
  const rose = $derived(rises.of(unverified || wrong || isMissing(r) ? null : (tone ?? 'none')));
</script>

<span class="cp-lamp" data-short={label.length <= 7 || undefined} data-lit={lit || undefined} data-alert={r.t === 'alert' || undefined} data-tone={unverified ? undefined : (tone ?? undefined)} data-unverified={unverified || undefined} data-pending={pending || undefined} style:--n={label.length + (icon ? 2 : 0)} style:--m={wordLength}>
  <span class="cp-lamp-dot" aria-hidden="true"></span>
  <span class="cp-label">{#if icon}<PanelIcon name={icon} class="cp-icon" />{/if}{label}</span>
  {#if wrong || isMissing(r)}
    <MissingFace r={isMissing(r) ? r : { t: 'bad' }} {wrong} compact />
  {:else if unverified}
    <span class="cp-lamp-word" title="This switch's state is not confirmed for every ship: it is not guessed">UNKNOWN</span>
  {:else}
    <span class="cp-lamp-word">{readingText(r, def, { map, utc })}{#if tone && tone !== 'dim' && tone !== 'ok'}<span class="cp-sr"> ({TONE_WORD[tone]})</span>{/if}{#if pending}<span class="cp-sr"> (changing)</span>{/if}</span>
  {/if}
  {#if pending}<span class="cp-hatch" aria-hidden="true"></span>{/if}
  {#key rose}{#if rose}<span class="cp-lamp-flash" data-tone={shown === 'danger' ? 'danger' : undefined} aria-hidden="true"></span>{/if}{/key}
</span>
