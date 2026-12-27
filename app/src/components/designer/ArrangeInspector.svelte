<script lang="ts">
  /**
   * Build on screen's inspector (docs/plans/specs/game-overlay.md, Build on screen): the selected
   * part's own settings over the game, in a small plate. Its size, how it comes and goes, when it
   * shows (always, or one context of the page logic; a rule made in the editor is kept and named),
   * a party list's options for this part only, and duplicate, order and remove. Each change is one
   * step to undo (ArrangeLayer.svelte keeps the history). No text field: the keys stay the
   * layer's. The editor's words for the same settings (OverlayEditor.svelte, ElementInspector.svelte).
   */
  import ArrowDownToLine from '@lucide/svelte/icons/arrow-down-to-line';
  import ArrowUpToLine from '@lucide/svelte/icons/arrow-up-to-line';
  import CopyPlus from '@lucide/svelte/icons/copy-plus';
  import Minus from '@lucide/svelte/icons/minus';
  import Plus from '@lucide/svelte/icons/plus';
  import Trash2 from '@lucide/svelte/icons/trash-2';
  import X from '@lucide/svelte/icons/x';
  import ArrangePlate from './ArrangePlate.svelte';
  import './arrange.css';
  import type { At } from '@/lib/designer/arrangeFloat';
  import { EFFECTS, EFFECT_LABEL, MAX_PARTS, PART_SCALE, PART_SCALE_STEP, type Effect, type OverlayPart, type PartyOpts } from '@/lib/designer/overlayDesigns';
  import { SHOW_CHOICES, hasParty, panelParty, showChoice, showRule } from '@/lib/designer/partOptions';
  import type { Panel } from '@/lib/designer/panel';
  import { ruleWords } from '@/lib/designer/ruleEdit';
  import type { Rule } from '@/lib/designer/rules';

  let {
    part,
    name,
    panel,
    order,
    count,
    disabled,
    start,
    onsize,
    oneffect,
    onshow,
    onparty,
    onduplicate,
    onorder,
    onremove,
    onclose,
  }: {
    part: OverlayPart;
    name: string;
    /** Its panel as drawn; null: the alerts, or a panel that is gone. */
    panel: Panel | null;
    /** Its place in the drawing order, 0 the bottom. */
    order: number;
    /** Parts on its page. */
    count: number;
    disabled: boolean;
    start: (vw: number, vh: number, w: number) => At;
    onsize: (to: number) => void;
    oneffect: (e: Effect) => void;
    onshow: (r: Rule | undefined) => void;
    onparty: (o: PartyOpts | undefined) => void;
    onduplicate: () => void;
    onorder: (by: 1 | -1) => void;
    onremove: () => void;
    onclose: () => void;
  } = $props();

  const uid = $props.id();
  const size = $derived(part.scale ?? 1);
  const pct = $derived(Math.round(size * 100));
  /** The next 5 % step up or down from where it is (a corner drag leaves it between steps). */
  const stepTo = (by: 1 | -1) => (by > 0 ? Math.floor(size / PART_SCALE_STEP + 1e-6) + 1 : Math.ceil(size / PART_SCALE_STEP - 1e-6) - 1) * PART_SCALE_STEP;
  const shows = $derived(showChoice(part.show));
  const party = $derived(hasParty(panel));
  const opts = $derived(part.party ?? panelParty(panel));
  function set(k: keyof PartyOpts, v: boolean) {
    onparty({ ...opts, [k]: v });
  }
</script>

<ArrangePlate id="arr-inspector" label="Selected part: {name}" width={320} {start}>
  {#snippet head()}
    <h2 class="arr-title" data-inspector-name>{name}</h2>
    <button type="button" class="arr-btn arr-icon arr-ghost" aria-label="Close the settings" title="Close (Esc)" onclick={onclose}><X size={16} aria-hidden="true" /></button>
  {/snippet}
  <div data-inspector>
    <h3 class="arr-h" id="{uid}-size">Size</h3>
    <div class="arr-row" role="group" aria-labelledby="{uid}-size">
      <button type="button" class="arr-btn arr-icon" aria-label="Smaller" title="Smaller, 5 %" disabled={disabled || size <= PART_SCALE[0] + 1e-6} onclick={() => onsize(stepTo(-1))}><Minus size={16} aria-hidden="true" /></button>
      <output class="size-pct" aria-live="polite" aria-label="Size {pct} %">{pct}%</output>
      <button type="button" class="arr-btn arr-icon" aria-label="Larger" title="Larger, 5 %" disabled={disabled || size >= PART_SCALE[1] - 1e-6} onclick={() => onsize(stepTo(1))}><Plus size={16} aria-hidden="true" /></button>
      <span class="arr-p tip">Panel and text together; a corner does it too.</span>
    </div>

    <fieldset class="set" {disabled}>
      <legend class="arr-h">Comes and goes with</legend>
      <div class="arr-row">
        {#each EFFECTS as e (e)}
          <label class="arr-check radio"><input type="radio" name="{uid}-effect" value={e} checked={part.effect === e} onchange={() => oneffect(e)} />{EFFECT_LABEL[e]}</label>
        {/each}
      </div>
    </fieldset>

    <h3 class="arr-h"><label for="{uid}-show">Shows</label></h3>
    <select id="{uid}-show" class="arr-field" {disabled} value={shows} aria-describedby="{uid}-show-now" onchange={(e) => e.currentTarget.value !== 'own' && onshow(showRule(e.currentTarget.value))} data-part-shows>
      {#each SHOW_CHOICES as c (c.id)}<option value={c.id}>{c.id === 'always' ? c.label : `Only: ${c.label.toLowerCase()}`}</option>{/each}
      {#if shows === 'own'}<option value="own" disabled>Your own rule (from the editor)</option>{/if}
    </select>
    <p class="arr-p" id="{uid}-show-now">{#if shows === 'own' && part.show}{ruleWords(part.show)}. Another choice here replaces it; the editor builds others.{:else if part.show}Over the game only then. Here it is drawn faintly while the made-up values do not match.{:else}Shows whenever its page does.{/if}</p>
    {#if part.alerts}<p class="arr-p">Empty while there is no alert. It shows alerts of Warning and up while Notifications are on: no session alerts (server, ping, connection), none that name a place, and CrimeStat ones only with the game overlay's CrimeStat switch on.</p>{/if}

    {#if party}
      <fieldset class="set" {disabled} aria-describedby="{uid}-party">
        <legend class="arr-h">Party list</legend>
        <p class="arr-p" id="{uid}-party">For this part only. Squads count when your party room has them.</p>
        <label class="arr-check"><input type="checkbox" checked={!!part.party} onchange={(e) => onparty(e.currentTarget.checked ? { ...opts } : undefined)} data-party-own />Own settings for this part</label>
        <label class="arr-check"><input type="checkbox" disabled={!part.party} checked={opts.hide_me} aria-describedby="{uid}-me" onchange={(e) => set('hide_me', e.currentTarget.checked)} />Leave me out of the list</label>
        <p class="arr-hint" id="{uid}-me">You are not listed; only your teammates.</p>
        <label class="arr-check"><input type="checkbox" disabled={!part.party} checked={opts.squads} onchange={(e) => set('squads', e.currentTarget.checked)} />Group by squad</label>
        <label class="arr-check"><input type="checkbox" disabled={!part.party || !opts.squads || opts.my_squad_only} checked={opts.my_squad_first} aria-describedby="{uid}-first" onchange={(e) => set('my_squad_first', e.currentTarget.checked)} />My squad first</label>
        <p class="arr-hint" id="{uid}-first">Your squad at the top; when rows run short, the other squads fold to one line each.</p>
        <label class="arr-check"><input type="checkbox" disabled={!part.party || !opts.squads} checked={opts.my_squad_only} aria-describedby="{uid}-only" onchange={(e) => set('my_squad_only', e.currentTarget.checked)} />My squad only</label>
        <p class="arr-hint" id="{uid}-only">Only your squad's members. In no squad, the part says so.</p>
      </fieldset>
    {/if}

    <h3 class="arr-h">This part</h3>
    <div class="arr-row">
      <button type="button" class="arr-btn" disabled={disabled || !!part.alerts || count >= MAX_PARTS} title={part.alerts ? 'A page shows the alerts once' : count >= MAX_PARTS ? `A page holds ${MAX_PARTS} parts at most` : 'Ctrl+D'} onclick={onduplicate}><CopyPlus size={16} aria-hidden="true" /> Duplicate</button>
      <button type="button" class="arr-btn" disabled={disabled || order >= count - 1} onclick={() => onorder(1)}><ArrowUpToLine size={16} aria-hidden="true" /> Bring forward</button>
      <button type="button" class="arr-btn" disabled={disabled || order <= 0} onclick={() => onorder(-1)}><ArrowDownToLine size={16} aria-hidden="true" /> Send back</button>
      <button type="button" class="arr-btn arr-danger" aria-label="Remove {name}" title="Delete" {disabled} onclick={onremove}><Trash2 size={16} aria-hidden="true" /> Remove</button>
    </div>
  </div>
</ArrangePlate>

<style>
  .set {
    margin: 0;
    padding: 0;
    border: 0;
    min-width: 0;
  }
  .set .arr-h {
    padding: 0;
  }
  .size-pct {
    min-width: 4.5ch;
    color: var(--arr-text);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    text-align: center;
  }
  .tip {
    flex: 1 1 120px;
    margin: 0 0 0 4px;
  }
  .radio {
    margin-right: 8px;
  }
  select.arr-field {
    margin-bottom: 4px;
  }
  select.arr-field option {
    background: var(--arr-raised);
    color: var(--arr-text);
  }
</style>
