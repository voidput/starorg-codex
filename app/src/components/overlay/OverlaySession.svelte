<script lang="ts">
  /**
   * Session stats: played, deaths, ships lost, kills (only when served), earned, net (signed,
   * coloured), missions done. Missing values read "unknown", never 0. No wallet line: the
   * projection has no balance. The graphic look draws each as a tile (big value, label under).
   * No sparkline: the projection carries no history, and none is added for a picture. Shown while
   * the overlay runs it fades in (lib/overlay/motion.ts); it goes at once, so a style switch never
   * shows the old and the new block side by side.
   */
  import { overlaySessionItems } from '@/lib/overlay/items';
  import { part } from '@/lib/overlay/motion';
  import type { SessionData } from '@/lib/overlay/types';

  let { session, plate, graphic = false, pos = 'right' }: { session: SessionData | null; plate: boolean; graphic?: boolean; pos?: 'left' | 'center' | 'right' } = $props();

  const rows = $derived(overlaySessionItems(session));
  const tone = (id: string, s: SessionData | null) => (id !== 'net' || !s || s.net === null || s.net === undefined || s.net === 0 ? undefined : s.net < 0 ? 'bad' : 'good');
  /** Tiles: short labels, money without its unit (the label says aUEC). */
  const SHORT: Record<string, string> = { played: 'Played', deaths: 'Deaths', ships_lost: 'Ships lost', kills: 'Kills', earned: 'Earned aUEC', net: 'Net aUEC', missions_done: 'Missions' };
  const tileText = (id: string, text: string) => (id === 'earned' || id === 'net' ? text.replace(/\s*aUEC$/, '') : text);
</script>

{#if rows.length > 0 && graphic}
  <div class="ov-w ovg-frame ovg-session" data-maker-pos={pos} data-widget="session" in:part>
    <div class="ov-label">Session</div>
    <div class="ovg-tiles">
      {#each rows as r (r.id)}
        <div class="ovg-tile" data-wide={r.id === 'earned' || r.id === 'net' ? '' : undefined}>
          <span class="ovg-tile-val" data-tone={tone(r.id, session)}>{tileText(r.id, r.text)}</span>
          <span class="ov-label">{SHORT[r.id] ?? r.label}</span>
        </div>
      {/each}
    </div>
  </div>
{:else if rows.length > 0}
  <div class="ov-w ov-block" data-plate={plate ? '' : undefined} data-widget="session" in:part>
    <div class="ov-label">Session</div>
    <dl class="ov-rows" style="margin:0">
      {#each rows as r (r.id)}
        <dt>{r.label}</dt>
        <dd data-tone={tone(r.id, session)}>{r.text}</dd>
      {/each}
    </dl>
  </div>
{/if}
