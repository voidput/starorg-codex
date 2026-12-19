<script lang="ts">
  /**
   * Draws Text-column pieces (lib/stringsText.ts): additions highlighted, removals struck, a `\n`
   * escape as a small ↵ (and a real break in `block` mode), <EM4> in the game's blue, search hits
   * marked. Text nodes only. Screen readers hear "added:" / "removed:" before a change.
   */
  import type { Piece } from '@/lib/stringsText';
  import { cn } from '@/lib/utils';

  let { pieces, block = false }: { pieces: Piece[]; block?: boolean } = $props();
</script>

{#each pieces as p, i (i)}{#if p.nl}<span class={cn('text-muted-foreground/80 mx-0.5 text-[0.85em]', p.op === 'add' && 'str-add', p.op === 'del' && 'str-del')} aria-hidden="true">↵</span><span class="sr-only">{p.op === 'add' ? '(added line break)' : p.op === 'del' ? '(removed line break)' : ' '}</span>{#if block}<br />{/if}{:else if p.op === 'add'}<ins class={cn('str-add', p.em === 4 && 'text-em4', p.em === 3 && 'underline')}><span class="sr-only">added: </span>{#if p.hit}<mark class="str-hit">{p.t}</mark>{:else}{p.t}{/if}</ins>{:else if p.op === 'del'}<del class="str-del"><span class="sr-only">removed: </span>{#if p.hit}<mark class="str-hit">{p.t}</mark>{:else}{p.t}{/if}</del>{:else}<span class={cn(p.em === 4 && 'text-em4', p.em === 3 && 'underline underline-offset-2')}>{#if p.hit}<mark class="str-hit">{p.t}</mark>{:else}{p.t}{/if}</span>{/if}{/each}

<style>
  :global(.str-add) {
    background: color-mix(in srgb, var(--success) 17%, transparent);
    color: inherit;
    text-decoration: none;
    border-radius: 2px;
    box-shadow: 0 1px 0 color-mix(in srgb, var(--success) 60%, transparent);
  }
  :global(.str-del) {
    color: color-mix(in srgb, var(--destructive) 55%, var(--foreground));
    text-decoration: line-through;
    text-decoration-color: color-mix(in srgb, var(--destructive) 70%, transparent);
    background: color-mix(in srgb, var(--destructive) 10%, transparent);
    border-radius: 2px;
  }
  :global(.str-hit) {
    background: color-mix(in srgb, var(--warning) 32%, transparent);
    color: inherit;
    border-radius: 2px;
  }
</style>
