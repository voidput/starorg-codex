<script lang="ts" module>
  import type { DesignComment } from '@/lib/contract/designDrafts';

  export interface CommentRow {
    c: DesignComment;
    n: number;
    /** What it is about, in words. */
    about: string;
    /** It is not in the round on the screen. */
    gone: string | null;
    movedTo: string | null;
    /** What is there now may be another one: in words. */
    perhaps: string | null;
  }
</script>

<script lang="ts">
  /**
   * The player's comments on a draft with their state and the assistant's answers. An answer is
   * another program's text: a text node, never markup or a link.
   */
  import ConfirmButton from '@/components/common/ConfirmButton.svelte';
  import { Button } from '@/components/ui/button';
  import type { DesignCommentsFile } from '@/lib/contract/designDrafts';

  let { rows, file, now, busy, onshow, onedit, onreopen, ondelete }: { rows: readonly CommentRow[]; file: DesignCommentsFile; /** The comment shown in the drawing. */ now: string | null; busy: boolean; onshow: (c: DesignComment) => void; onedit: (c: DesignComment) => void; onreopen: (c: DesignComment) => void; ondelete: (ids: string[]) => void } = $props();

  const STATE = { open: 'Not read yet', seen: 'Read', answered: 'Answered' } as const;
  const answered = $derived(rows.filter((r) => r.c.state === 'answered').map((r) => r.c.id));
</script>

{#if file === 'newer'}<p class="text-warning text-[12.5px]">These comments were made by a newer version of the app. Update it to read and write them.</p>
{:else if file === 'damaged'}<p class="text-warning text-[12.5px]">The file with your comments was damaged and cannot be read. Your next comment starts a new one.</p>{/if}
{#if !rows.length}
  <p class="text-muted-foreground text-[13px]">No comments yet. Click a part of the drawing, or drag over an area, and say what should be different.</p>
{:else}
  <ol class="grid min-w-0 gap-2" aria-label="Your comments">
    {#each rows as { c, n, about, gone, movedTo, perhaps } (c.id)}
      <li class={['dz-box grid min-w-0 gap-1.5 p-2.5 text-[13px]', now === c.id && 'border-primary']} data-comment={c.id} data-state={c.state}>
        <div class="flex min-w-0 items-start gap-2">
          <button type="button" class="focus-visible:ring-ring/60 min-w-0 flex-1 rounded text-left outline-none focus-visible:ring-2 enabled:hover:underline" aria-current={now === c.id ? 'true' : undefined} disabled={!!gone} onclick={() => onshow(c)}><span class="font-semibold">{n}.</span> <span class="text-muted-foreground [overflow-wrap:anywhere]">{about}</span></button>
          <span class={['shrink-0 rounded-full border px-2 py-px text-[11.5px]', c.state === 'answered' ? 'border-success/60 text-success' : c.state === 'seen' ? 'text-foreground' : 'text-muted-foreground border-dashed']}>{STATE[c.state]}</span>
        </div>
        {#if gone}<p class="text-warning text-[12px]">{gone}</p>{:else if movedTo}<p class="text-muted-foreground text-[12px]">Now on page {movedTo}.</p>{/if}
        {#if perhaps}<p class="text-warning text-[12px]">{perhaps}</p>{/if}
        <p class="[overflow-wrap:anywhere] whitespace-pre-wrap">{c.text}</p>
        {#if c.answer}
          <div class="border-primary/50 min-w-0 border-l-2 pl-2.5">
            <p class="text-muted-foreground text-[12px]">Your assistant{c.answer.round ? `, version ${c.answer.round}` : ''}{c.state === 'answered' ? '' : ' (before you opened it again)'}</p>
            <p class="[overflow-wrap:anywhere]">{c.answer.text}</p>
          </div>
        {/if}
        <div class="flex flex-wrap items-center gap-1">
          <span class="text-muted-foreground mr-auto text-[12px]">on version {c.round}</span>
          {#if c.state !== 'open'}<Button size="xs" variant="ghost" class="pointer-coarse:min-h-11" disabled={busy || file === 'newer'} onclick={() => onreopen(c)} aria-label="Open comment {n} again">Open again</Button>{/if}
          <Button size="xs" variant="ghost" class="pointer-coarse:min-h-11" disabled={busy || file === 'newer'} onclick={() => onedit(c)} aria-label="Edit comment {n}">Edit</Button>
          <ConfirmButton size="xs" variant="ghost" class="pointer-coarse:min-h-11" disabled={busy || file === 'newer'} confirmLabel="Delete it?" onconfirm={() => ondelete([c.id])}>Delete</ConfirmButton>
        </div>
      </li>
    {/each}
  </ol>
  {#if answered.length > 1}<div><ConfirmButton size="xs" variant="ghost" class="pointer-coarse:min-h-11" disabled={busy || file === 'newer'} confirmLabel="Delete {answered.length} comments?" onconfirm={() => ondelete(answered)}>Delete the answered ones</ConfirmButton></div>{/if}
{/if}
