<script lang="ts">
  /** A key drawn, not pressable: the designer's previews and view-only screens. The same face, no button. */
  import type { KeyFaceView } from '@/lib/designer/keys';
  import KeyFace from './KeyFace.svelte';

  let { face, reason = null, why = true, hint = '', knob = null, like = undefined, px = 15, wide = 1, words = '' }: { face: KeyFaceView; reason?: string | null; why?: boolean; hint?: string; knob?: 'on' | 'off' | null; like?: string; px?: number; wide?: number; /** For screen readers after the face ("view only"). */ words?: string } = $props();
</script>

<span class="cp-key" data-still data-look={face.look} data-tone={face.tone === 'warn' || face.tone === 'danger' ? face.tone : undefined} data-dim={reason !== null || undefined}>
  <span class="cp-ab"><span class="ab-btn"><KeyFace {face} sub={reason === null ? hint : why ? reason : ''} {knob} {like} {px} {wide} /></span></span>
  {#if words}<span class="cp-sr">{words}</span>{/if}
</span>
