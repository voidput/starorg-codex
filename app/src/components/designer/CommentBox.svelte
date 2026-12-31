<script lang="ts" module>
  import type { DesignCommentOn } from '@/lib/contract/designDrafts';

  /** The comment being written. It lives in the workspace: rounds, tabs and a failed send leave it. */
  export interface CommentDraft {
    /** The comment that is edited; null: a new one. */
    comment: string | null;
    /** The round it was picked in. */
    round: number;
    on: DesignCommentOn;
    /** What it may be about: the place picked and the wider ones. */
    wider: DesignCommentOn[];
    text: string;
  }
</script>

<script lang="ts">
  /**
   * The box a comment is written in. Quick words fill the text, which stays the player's; nothing
   * is sent but by Send or Ctrl+Enter.
   */
  import { tick, untrack } from 'svelte';
  import { Button } from '@/components/ui/button';
  import { MAX_COMMENT_BREAKS, MAX_COMMENT_CHARS, type DesignDraftKind } from '@/lib/contract/designDrafts';
  import { KIND_WORD, placeName } from '@/lib/designer/anchors';

  let { box = $bindable(), nudge = $bindable(null), kind, sending, error, onsend, oncancel }: { box: CommentDraft; /** Why the text here was not replaced: a new object each time. */ nudge?: { text: string } | null; kind: DesignDraftKind; sending: boolean; error: string | null; onsend: () => void; oncancel: () => void } = $props();

  const uid = $props.id();
  let area = $state<HTMLTextAreaElement | null>(null);
  const QUICK = [
    ['Bigger', 'Make this bigger.'],
    ['Smaller', 'Make this smaller.'],
    ['Move it', 'Move this to '],
    ['Other colour', 'Use another colour here: '],
    ['Remove it', 'Remove this.'],
    ['Another version', 'Try another version of this.'],
  ] as const;
  const chars = $derived([...box.text].length);
  const breaks = $derived(box.text.split('\n').length - 1);
  const over = $derived(chars > MAX_COMMENT_CHARS ? `${chars - MAX_COMMENT_CHARS} characters too many.` : breaks > MAX_COMMENT_BREAKS ? `At most ${MAX_COMMENT_BREAKS} line breaks.` : null);
  const can = $derived(!!box.text.trim() && !over && !sending);

  // Another place or comment: the text gets the focus, at its end.
  const key = $derived(`${box.comment ?? ''} ${JSON.stringify(box.wider[0] ?? box.on)}`);
  $effect(() => {
    void key;
    untrack(() => void toText());
  });
  $effect(() => {
    if (nudge) untrack(() => void toText());
  });
  async function toText() {
    await tick();
    area?.focus({ preventScroll: true });
    area?.setSelectionRange(area.value.length, area.value.length);
    area?.closest('[data-comment-box]')?.scrollIntoView({ block: 'nearest' });
  }
  function quick(words: string) {
    const was = box.text.trim();
    // A second tap takes the first one's place; the player's own words stay.
    box.text = !was || QUICK.some(([, w]) => w.trim() === was) ? words : `${box.text.trimEnd()} ${words}`;
    void toText();
  }
  function keys(e: KeyboardEvent) {
    if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) {
      e.preventDefault();
      if (can) onsend();
    } else if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      // A typed text is not thrown away by a key.
      if (!box.text.trim()) oncancel();
    }
  }
  const short = (on: DesignCommentOn) => (on.what === 'all' ? `Whole ${KIND_WORD[kind]}` : on.what === 'page' ? 'Whole page' : on.what === 'panel' ? 'Whole panel' : on.what === 'area' ? 'This area' : 'This part');
</script>

<section class="dz-box border-primary/60 grid scroll-mt-4 scroll-mb-32 min-w-0 gap-2.5 p-3" aria-labelledby="{uid}-t" data-comment-box>
  <h3 id="{uid}-t" class="min-w-0 text-[13px] font-semibold [overflow-wrap:anywhere]">{box.comment ? 'Edit the comment on' : 'Comment on'} {placeName(box.on, kind)}</h3>
  {#if box.wider.length > 1}
    <div class="flex flex-wrap gap-1" role="group" aria-label="What it is about">
      {#each box.wider as on (on.what)}<Button size="xs" variant={on.what === box.on.what ? 'secondary' : 'ghost'} class="pointer-coarse:min-h-11" aria-pressed={on.what === box.on.what} onclick={() => (box.on = on)}>{short(on)}</Button>{/each}
    </div>
  {/if}
  <div class="flex flex-wrap gap-1" role="group" aria-label="Quick words">
    {#each QUICK as [label, words] (label)}<Button size="xs" variant="outline" class="pointer-coarse:min-h-11" onclick={() => quick(words)}>{label}</Button>{/each}
  </div>
  <textarea bind:this={area} bind:value={box.text} rows="3" class="border-input bg-background focus-visible:ring-ring/60 w-full min-w-0 resize-y rounded-md border px-2.5 py-2 text-[13.5px] outline-none focus-visible:ring-2" aria-label="Your comment" aria-describedby="{uid}-h" aria-invalid={over ? true : undefined} placeholder="What should be different?" onkeydown={keys} oninput={() => (nudge = null)}></textarea>
  {#if nudge?.text}<p class="text-warning text-[12.5px]" role="alert" data-comment-nudge>{nudge.text}</p>{/if}
  <p id="{uid}-h" class={over ? 'text-destructive text-[12px]' : 'text-muted-foreground text-[12px]'}>{over ?? `Your assistant reads it. Ctrl+Enter sends it.${chars > 800 ? ` ${MAX_COMMENT_CHARS - chars} characters left.` : ''}`}</p>
  {#if error}<p class="text-destructive text-[12.5px]" role="alert">Not sent: {error}</p>{/if}
  <div class="flex flex-wrap gap-2">
    <Button size="sm" class="pointer-coarse:min-h-11" disabled={!can} onclick={onsend}>{sending ? 'Sending…' : box.comment ? 'Save the comment' : 'Send comment'}</Button>
    <Button size="sm" variant="ghost" class="pointer-coarse:min-h-11" onclick={oncancel}>Cancel</Button>
  </div>
</section>
