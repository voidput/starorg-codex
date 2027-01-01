<script lang="ts">
  /** A key drawn, not pressable: the designer's previews and view-only screens. The same face, no button. */
  import type { KeyFaceView } from '@/lib/designer/keys';
  import { MOVING_WORDS, pressOnly } from '@/lib/designer/keys';
  import KeyFace from './KeyFace.svelte';
  import { reportKeyOff } from '@/lib/designer/keysOff.svelte';

  let { face, reason = null, why: _why = true, hint = '', knob = null, like = undefined, px = 15, wide = 1, words = '' }: { face: KeyFaceView; reason?: string | null; why?: boolean; hint?: string; knob?: 'on' | 'off' | null; like?: string; px?: number; wide?: number; /** For screen readers after the face ("view only"). */ words?: string } = $props();
  // Why it cannot be pressed: its tooltip, its spoken words and once in the panel's head; the face only dims. What it would send stays on it.
  reportKeyOff(() => (reason === MOVING_WORDS ? null : reason));
</script>

<span class="cp-key" data-still data-look={face.look} data-tone={face.tone === 'warn' || face.tone === 'danger' ? face.tone : undefined} data-dim={reason !== null || undefined} title={reason ?? undefined}>
  <span class="cp-ab"><span class="ab-btn"><KeyFace {face} press={pressOnly(hint)} note={reason === null && !pressOnly(hint) ? hint : ''} {knob} {like} {px} {wide} /></span></span>
  {#if words || reason}<span class="cp-sr">{[words, reason].filter(Boolean).join(', ')}</span>{/if}
</span>
