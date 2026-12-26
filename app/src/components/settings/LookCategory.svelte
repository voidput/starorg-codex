<script lang="ts">
  /** Settings > Look and window: Appearance (theme, accent, ship maker accent, palette, interface size, reduce effects) and Window (tray). */
  import Check from '@lucide/svelte/icons/check';
  import * as Card from '@/components/ui/card';
  import Segmented from '@/components/common/Segmented.svelte';
  import SwitchRow from '@/components/common/SwitchRow.svelte';
  import SelectField from '@/components/common/SelectField.svelte';
  import WindowCard from '@/components/settings/WindowCard.svelte';
  import type { Accent, MakerAccent, Palette, Theme } from '@/lib/contract/types';
  import { patchSettings } from '@/lib/settingsNav.svelte';
  import { app } from '@/lib/stores/app.svelte';
  import { DEFAULT_UI_SCALE, normalizeUiScale, UI_SCALES, uiScaleLabel } from '@/lib/uiscale';
  import { cn } from '@/lib/utils';

  const accents: Accent[] = ['cyan', 'green', 'amber', 'orange', 'rose', 'violet'];
  const swatch: Record<Accent, string> = { cyan: '#3cc8ff', green: '#3ddc97', amber: '#ffd166', orange: '#ff9f43', rose: '#ff6b9d', violet: '#a78bfa' };

  function accentKey(e: KeyboardEvent, i: number) {
    const n = accents.length;
    const j = e.key === 'ArrowRight' || e.key === 'ArrowDown' ? (i + 1) % n : e.key === 'ArrowLeft' || e.key === 'ArrowUp' ? (i - 1 + n) % n : -1;
    if (j < 0) return;
    e.preventDefault();
    const a = accents[j]!;
    void patchSettings((x) => (x.appearance.accent = a));
    ((e.currentTarget as HTMLElement).parentElement?.children[j] as HTMLElement | undefined)?.focus();
  }
</script>

{#if app.settings}
  {@const s = app.settings}
  <Card.Root id="appearance">
    <Card.Header><Card.Title tabindex={-1} class="focus-visible:ring-ring/60 rounded-sm outline-none focus-visible:ring-2">Appearance</Card.Title></Card.Header>
    <Card.Content class="grid gap-3">
      <div class="grid grid-cols-[8rem_minmax(0,1fr)] items-center gap-x-3 gap-y-3 max-sm:grid-cols-1 max-sm:gap-y-1.5">
        <span id="set-theme-l">Theme</span>
        <div id="set-theme">
          <Segmented
            ariaLabel="Theme"
            options={[{ id: 'system', label: 'System' }, { id: 'dark', label: 'Dark' }, { id: 'light', label: 'Light' }] as { id: Theme; label: string }[]}
            value={s.appearance.theme}
            onchange={(v) => patchSettings((x) => (x.appearance.theme = v))}
          />
        </div>
        <span id="accent-label">Accent</span>
        <div id="set-accent" role="radiogroup" aria-labelledby="accent-label" class="flex gap-1.5">
          {#each accents as a, i (a)}
            {@const on = s.appearance.accent === a}
            <button
              type="button"
              role="radio"
              aria-checked={on}
              aria-label={a[0]!.toUpperCase() + a.slice(1)}
              tabindex={on ? 0 : -1}
              class={cn('focus-visible:ring-ring focus-visible:ring-offset-background flex size-6 items-center justify-center rounded-full border-2 outline-none focus-visible:ring-2 focus-visible:ring-offset-2', on ? 'border-foreground' : 'border-transparent')}
              style="background: {swatch[a]}"
              onclick={() => patchSettings((x) => (x.appearance.accent = a))}
              onkeydown={(e) => accentKey(e, i)}
            >{#if on}<Check class="size-3.5 text-black" strokeWidth={3} aria-hidden="true" />{/if}</button>
          {/each}
        </div>
        <span id="maker-accent-label">Ship maker</span>
        <div id="set-maker-accent" class="grid justify-items-start gap-1">
          <Segmented
            ariaLabel="Ship maker accent"
            options={[{ id: 'default', label: 'Default' }, { id: 'auto', label: 'Auto: ship maker' }] as { id: MakerAccent; label: string }[]}
            value={s.appearance.maker_accent ?? 'default'}
            onchange={(v) => patchSettings((x) => (x.appearance.maker_accent = v))}
          />
          <p class="text-muted-foreground text-xs">Auto: while Live telemetry knows your ship, the accent and the cockpit's frames take its maker's HUD colours and borders. Ten makers have one; other ships, on foot and no ship keep the accent above.</p>
        </div>
        <span>Palette</span>
        <div id="set-palette">
          <Segmented
            ariaLabel="Palette"
            options={[{ id: 'void', label: 'Void' }, { id: 'black', label: 'Black (OLED)' }] as { id: Palette; label: string }[]}
            value={s.appearance.palette}
            onchange={(v) => patchSettings((x) => (x.appearance.palette = v))}
          />
        </div>
        <span>Interface size</span>
        <div id="set-ui-scale" class="grid justify-items-start gap-1">
          <SelectField
            ariaLabel="Interface size"
            options={UI_SCALES.map((p) => ({ id: String(p), label: p === DEFAULT_UI_SCALE ? `${uiScaleLabel(p)} (default)` : uiScaleLabel(p) }))}
            value={String(normalizeUiScale(s.appearance.ui_scale))}
            onchange={(v) => void app.setUiScale(normalizeUiScale(Number(v)))}
          />
          <p class="text-muted-foreground text-xs">Ctrl+= and Ctrl+- step it; Ctrl+0 goes back to 100%.</p>
        </div>
      </div>
      <hr class="border-border" />
      <SwitchRow
        id="reduce-effects"
        label="Reduce effects"
        hint="Solid surfaces instead of see-through blur, for a smoother window."
        checked={s.appearance.reduce_effects}
        onchange={(v) => patchSettings((x) => (x.appearance.reduce_effects = v))}
      >
        {#snippet details()}
          <p>On by default on Linux: the Linux web view draws blur slowly on some graphics cards.</p>
        {/snippet}
      </SwitchRow>
      <SwitchRow
        id="show-internal-names"
        label="Show internal names"
        hint="Ids, class names, file paths and raw codes beside the readable names."
        checked={s.appearance.show_internal_names}
        onchange={(v) => patchSettings((x) => (x.appearance.show_internal_names = v))}
      >
        {#snippet details()}
          <p>For bug reports and for looking things up in the game files: a backup's id, a patch's id, an item's class name, a commodity's ore, the folder the app reads, the raw text of a log line. Nothing else changes.</p>
          <p>The Developer tools plugin has its own Show IDs button on its screens.</p>
        {/snippet}
      </SwitchRow>
    </Card.Content>
  </Card.Root>
  <WindowCard />
{/if}
