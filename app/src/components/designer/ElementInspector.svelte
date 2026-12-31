<script lang="ts">
  /**
   * The panel editor's inspector (docs/plans/specs/v2-panel-designer.md 5.1, right column): for
   * the selected element its signal, "Draw as", label, unit and format, tones, the kind's own
   * fields, "Show when" and its place as numbers; with nothing selected, the panel's name, title,
   * sizes and needs. Every change goes up as a patch (the editor keeps the history); typing in
   * one field is one undo step (`key`).
   */
  import Copy from '@lucide/svelte/icons/copy';
  import Trash2 from '@lucide/svelte/icons/trash-2';
  import Layers from '@lucide/svelte/icons/layers';
  import Plus from '@lucide/svelte/icons/plus';
  import X from '@lucide/svelte/icons/x';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import { Button } from '@/components/ui/button';
  import { Input } from '@/components/ui/input';
  import SignalPicker from './SignalPicker.svelte';
  import ActionPicker from './ActionPicker.svelte';
  import RuleBuilder from './RuleBuilder.svelte';
  import InstrumentFields from './InstrumentFields.svelte';
  import PressFields from './PressFields.svelte';
  import TonesEditor from './TonesEditor.svelte';
  import { ALIGNS, BAR_DIRS, CONTEXTS, FORMATS, FRAME_EDGES, GAUGE_SWEEPS, ICONS, MAX_CASES, MAX_LABEL, MAX_LAMPS, MAX_NAME, MAX_TEAM_ROWS, MAX_TEXT, MAX_UNIT, PAGE_COLS, PAGE_MAX_ROWS, PRESS_KINDS, SIZED_KINDS, SIZES, SPARK_SERIES, TEAM_SIZES, TEXT_ROLES, accepts, isRelabelled, type Element, type ElementKind, type Panel } from '@/lib/designer/panel';
  import { KIND_LABEL, elementName, kindsFor, type LayerRef } from '@/lib/designer/editor';
  import { kindWords, mapKeysFor, signalWords } from '@/lib/designer/catalog';
  import { MAX_MAP } from '@/lib/designer/panel';
  import { defOf, isPluginId } from '@/lib/designer/pluginValues';
  import { PC_NOTE, isPcId } from '@/lib/designer/pcValues';
  import { SERVER_NOTE, isServerId } from '@/lib/designer/serverValues';
  import { DANGEROUS_ACTIONS, SEATS } from '@/lib/designer/panel';
  import { SEAT_WORDS, outsideWords, withContext, withEmpty, withSeat } from '@/lib/designer/seat';
  import type { Rule } from '@/lib/designer/rules';
  import { TEAM_ABSENT } from '@/lib/designer/team';
  import { partNeeds } from '@/lib/stores/partNeeds.svelte';
  import { humanName } from '@/lib/telemetry';
  import { JUMP_STYLES } from '@/lib/designer/jumpView';
  import { LOOK_MAKERS, type LookMakerId } from '@/lib/designer/makers';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';
  import type { FollowPage } from '@/lib/followPage';

  let {
    panel,
    layer,
    el,
    index,
    values,
    onpatch,
    onpanel,
    onkind,
    onplace,
    onenter,
    onremove,
    onduplicate,
    readonly = false,
  }: {
    panel: Panel;
    layer: LayerRef;
    el: Element | null;
    index: number | null;
    values: TelemetrySignals | null;
    onpatch: (patch: Record<string, unknown>, key?: string) => void;
    onpanel: (patch: Partial<Panel>, key?: string) => void;
    onkind: (k: ElementKind) => void;
    onplace: (x: number, y: number, w: number, h: number) => void;
    onenter: (branch: number | 'else') => void;
    onremove: () => void;
    onduplicate: () => void;
    readonly?: boolean;
  } = $props();

  void partNeeds.ensure();
  /** This version has no relay: the team parts can be placed and stay empty. */
  const relayGone = $derived(!!partNeeds.met.absent?.includes('relay'));

  const uid = $props.id();
  const sel = 'border-input bg-background h-8 w-full rounded-md border px-2 text-[12.5px] outline-none focus-visible:ring-2 focus-visible:ring-ring/50 disabled:opacity-60';
  let signalFor = $state<null | { key: 'signal' | 'state' | 'item'; item?: number }>(null);
  let actionOpen = $state(false);

  const def = $derived(el && 'signal' in el && el.signal ? defOf(el.signal) : undefined);
  const drawAs = $derived(def ? kindsFor(def) : []);
  const FORMAT_WORDS: Record<string, string> = { int: 'Whole number', '1dp': 'One decimal', percent: 'Percent', distance: 'Distance', speed: 'Speed', heading: 'Heading', duration: 'Duration', clock: 'Clock', credits_delta: 'Credits change', text: 'Text as sent' };
  const ROLE_WORDS: Record<string, string> = { title: 'Title', label: 'Label', note: 'Note' };
  const CONTEXT_WORDS: Record<FollowPage, string> = { foot: 'On foot', ship: 'In a ship', ground: 'Ground vehicle', quantum: 'Quantum travel', mining: 'Mining', salvage: 'Salvage' };

  const pickFilter = $derived.by(() => {
    const k = signalFor?.key;
    if (k === 'state') return (d: NonNullable<typeof def>) => accepts('button_state', d);
    if (k === 'item') return (d: NonNullable<typeof def>) => accepts('lamp_item', d);
    const kind = el?.kind;
    if (!kind || kind === 'placeholder' || kind === 'text' || kind === 'frame' || kind === 'button' || kind === 'stack' || kind === 'lamps') return () => true;
    return (d: NonNullable<typeof def>) => accepts(kind === 'lamp' ? 'lamp_item' : kind, d);
  });
  const pickCurrent = $derived(!el || !signalFor ? null : signalFor.key === 'state' && el.kind === 'button' ? (el.state ?? null) : signalFor.key === 'item' && el.kind === 'lamps' ? (el.items[signalFor.item ?? 0]?.signal ?? null) : 'signal' in el ? el.signal : null);

  function picked(id: string) {
    const f = signalFor;
    signalFor = null;
    if (!el || !f) return;
    if (f.key === 'state') onpatch({ state: id });
    else if (f.key === 'item' && el.kind === 'lamps') {
      const items = [...el.items];
      if (f.item === undefined || f.item >= items.length) items.push({ signal: id });
      else items[f.item] = { ...items[f.item]!, signal: id };
      onpatch({ items });
    } else onpatch({ signal: id });
  }

  const txt = (v: string, max: number) => (v.trim() === '' ? undefined : v.slice(0, max));
  const int = (v: string, lo: number, hi: number, fallback: number) => {
    const n = Math.round(Number(v));
    return Number.isFinite(n) ? Math.max(lo, Math.min(hi, n)) : fallback;
  };
  const numOr = (v: string, lo: number, hi: number) => {
    if (v.trim() === '') return undefined;
    const n = Number(v);
    return Number.isFinite(n) ? Math.max(lo, Math.min(hi, n)) : undefined;
  };
</script>

{#snippet field(id: string, label: string, hint: string | null = null)}
  <label for={id} class="text-[12px] font-medium">{label}{#if hint}<span class="text-muted-foreground font-normal"> · {hint}</span>{/if}</label>
{/snippet}

{#snippet textInput(key: string, label: string, value: string | undefined, max: number, hint: string | null = null)}
  <div class="grid gap-1">
    {@render field(`${uid}-${key}`, label, hint)}
    <Input id="{uid}-{key}" value={value ?? ''} maxlength={max} disabled={readonly} oninput={(e) => onpatch({ [key]: txt(e.currentTarget.value, max) }, `${index}.${key}`)} />
  </div>
{/snippet}

{#snippet pickSelect(key: string, label: string, value: string | number | undefined, options: readonly (string | number)[], words: Record<string, string> | null = null, none = 'Default')}
  <div class="grid gap-1">
    {@render field(`${uid}-${key}`, label)}
    <select id="{uid}-{key}" class={sel} disabled={readonly} value={value === undefined ? '' : String(value)} onchange={(e) => onpatch({ [key]: e.currentTarget.value === '' ? undefined : typeof options[0] === 'number' ? Number(e.currentTarget.value) : e.currentTarget.value })}>
      <option value="">{none}</option>
      {#each options as o (o)}<option value={String(o)}>{words?.[String(o)] ?? o}</option>{/each}
    </select>
  </div>
{/snippet}

{#snippet mapEditor(map: Record<string, string> | undefined)}
  {#if def && mapKeysFor(def).length}
    <fieldset class="grid gap-1">
      <legend class="mb-1 text-[12px] font-medium">Words for each state <span class="text-muted-foreground font-normal">empty: as the game says it</span></legend>
      {#each mapKeysFor(def).slice(0, MAX_MAP) as k (k)}
        <div class="grid grid-cols-[7rem_1fr] items-center gap-2">
          <label for="{uid}-map-{k}" class="mono text-muted-foreground truncate text-[11.5px]">{k === 'true' ? 'yes' : k === 'false' ? 'no' : k}</label>
          <Input
            id="{uid}-map-{k}"
            class="h-8"
            maxlength={MAX_LABEL}
            disabled={readonly}
            value={map?.[k] ?? ''}
            oninput={(e) => {
              const next: Record<string, string> = { ...(map ?? {}) };
              const v = txt(e.currentTarget.value, MAX_LABEL);
              if (v) next[k] = v;
              else delete next[k];
              onpatch({ map: Object.keys(next).length ? next : undefined }, `${index}.map.${k}`);
            }}
          />
        </div>
      {/each}
    </fieldset>
  {/if}
{/snippet}

{#snippet signalButton(id: string | undefined, label: string, key: 'signal' | 'state', clearable = false)}
  <div class="grid gap-1">
    <span class="text-[12px] font-medium" id="{uid}-{key}-l">{label}</span>
    <div class="flex items-center gap-1.5">
      <Button variant="outline" size="sm" class="min-w-0 flex-1 justify-start" aria-describedby="{uid}-{key}-l" disabled={readonly} onclick={() => (signalFor = { key })}>
        <span class="truncate">{id ? signalWords(id) : 'Pick a signal…'}</span>
      </Button>
      {#if clearable && id}<Button size="icon-sm" variant="ghost" aria-label="Clear {label.toLowerCase()}" disabled={readonly} onclick={() => onpatch({ [key]: undefined })}><X aria-hidden="true" /></Button>{/if}
    </div>
    {#if id}<span class="mono text-muted-foreground text-[11px]">{id}{defOf(id) ? ` · ${kindWords(defOf(id)!)}` : isPluginId(id) ? ' · plugin not installed' : ' · needs a newer version'}</span>{/if}
    {#if id && isServerId(id)}<p class="text-muted-foreground text-[11.5px]">{SERVER_NOTE}.</p>
    {:else if id && isPcId(id)}<p class="text-muted-foreground text-[11.5px]">{PC_NOTE}. A stream, the game overlay, a phone and the relay read "Not shown here".</p>{/if}
  </div>
{/snippet}

<div class="grid gap-3 p-3">
  {#if el && index !== null}
    <div class="flex items-start justify-between gap-2">
      <div class="min-w-0">
        <h3 class="text-[14px] font-semibold">{KIND_LABEL[el.kind]}</h3>
        <p class="text-muted-foreground truncate text-[12px]">{elementName(el)}</p>
      </div>
      {#if !readonly}
        <div class="flex shrink-0 gap-1">
          <Button size="icon-sm" variant="ghost" aria-label="Duplicate this element" onclick={onduplicate}><Copy aria-hidden="true" /></Button>
          <Button size="icon-sm" variant="ghost" aria-label="Remove this element" onclick={onremove}><Trash2 aria-hidden="true" /></Button>
        </div>
      {/if}
    </div>

    {#if el.kind === 'placeholder'}
      <p class="text-muted-foreground text-[12.5px]">A <span class="mono">{el.wanted}</span> element needs a newer version of the app. It keeps its place; its other fields are not kept by this version.</p>
    {:else}
      {#if 'signal' in el}
        {@render signalButton(el.signal || undefined, 'Signal', 'signal')}
        {#if drawAs.length > 1}
          <div class="grid gap-1">
            {@render field(`${uid}-kind`, 'Draw as')}
            <select id="{uid}-kind" class={sel} disabled={readonly} value={el.kind} onchange={(e) => onkind(e.currentTarget.value as ElementKind)}>
              {#each drawAs as k (k)}<option value={k}>{KIND_LABEL[k]}</option>{/each}
            </select>
          </div>
        {/if}
      {/if}

      {#if el.kind === 'readout'}
        {@render textInput('label', 'Label', el.label, MAX_LABEL)}
        <div class="grid grid-cols-2 gap-2">
          {@render textInput('unit', 'Unit', el.unit, MAX_UNIT)}
          {@render pickSelect('format', 'Format', el.format, FORMATS, FORMAT_WORDS)}
        </div>
        <div class="grid grid-cols-2 gap-2">
          {@render pickSelect('align', 'Align', el.align, ALIGNS)}
          {@render pickSelect('icon', 'Icon', el.icon, ICONS, null, 'None')}
        </div>
        <fieldset class="grid gap-1"><legend class="mb-1 text-[12px] font-medium">Tones</legend><TonesEditor tones={el.tones} {def} onchange={(t) => onpatch({ tones: t })} /></fieldset>
        {@render mapEditor(el.map)}
      {:else if el.kind === 'text'}
        <div class="grid gap-1">
          {@render field(`${uid}-text`, 'Words', `${MAX_TEXT} at most`)}
          <textarea id="{uid}-text" class="border-input bg-background min-h-16 rounded-md border px-2 py-1.5 text-[13px] outline-none focus-visible:ring-2 focus-visible:ring-ring/50" maxlength={MAX_TEXT} disabled={readonly} value={el.text} oninput={(e) => onpatch({ text: e.currentTarget.value.slice(0, MAX_TEXT) }, `${index}.text`)}></textarea>
        </div>
        <div class="grid grid-cols-2 gap-2">
          {@render pickSelect('role', 'Role', el.role, TEXT_ROLES, ROLE_WORDS)}
          {@render pickSelect('align', 'Align', el.align, ALIGNS)}
        </div>
      {:else if el.kind === 'bar' || el.kind === 'gauge'}
        {@render textInput('label', 'Label', el.label, MAX_LABEL)}
        {#if el.kind === 'bar'}{@render pickSelect('dir', 'Direction', el.dir, BAR_DIRS)}{:else}{@render pickSelect('sweep', 'Sweep (degrees)', el.sweep, GAUGE_SWEEPS)}{/if}
        <label class="flex items-center gap-2 text-[12.5px]">
          <input type="checkbox" class="size-4" disabled={readonly} checked={!!el.bipolar} onchange={(e) => onpatch({ bipolar: e.currentTarget.checked || undefined })} />
          Center zero (bipolar)
        </label>
        {#if !el.bipolar}
          <label class="flex items-center gap-2 text-[12.5px]"><input type="checkbox" class="size-4" disabled={readonly} checked={!!el.hit} aria-describedby="{uid}-hit" onchange={(e) => onpatch({ hit: e.currentTarget.checked || undefined })} /> Flash on a hit</label>
          <p id="{uid}-hit" class="text-muted-foreground pl-6 text-[11.5px]">For the hull and the shields: what a hit takes shows red and fades. The hull under 25 % blinks 3 times.</p>
        {/if}
        <fieldset class="grid gap-1"><legend class="mb-1 text-[12px] font-medium">Tones</legend><TonesEditor tones={el.tones} {def} onchange={(t) => onpatch({ tones: t })} /></fieldset>
      {:else if el.kind === 'tape'}
        <div class="grid grid-cols-2 gap-2">
          <div class="grid gap-1">{@render field(`${uid}-step`, 'Step')}<Input id="{uid}-step" type="number" min="0.1" max="10000" step="any" disabled={readonly} value={el.step ?? ''} onchange={(e) => onpatch({ step: numOr(e.currentTarget.value, 0.1, 10_000) })} /></div>
          <div class="grid gap-1">{@render field(`${uid}-span`, 'Span')}<Input id="{uid}-span" type="number" min="1" max="100000" step="any" disabled={readonly} value={el.span ?? ''} onchange={(e) => onpatch({ span: numOr(e.currentTarget.value, 1, 100_000) })} /></div>
        </div>
      {:else if el.kind === 'lamp'}
        {@render textInput('label', 'Label', el.label, MAX_LABEL)}
        {@render pickSelect('icon', 'Icon', el.icon, ICONS, null, 'None')}
        {@render mapEditor(el.map)}
      {:else if el.kind === 'lamps'}
        <fieldset class="grid gap-1.5">
          <legend class="mb-1 text-[12px] font-medium">Lamps ({el.items.length} of {MAX_LAMPS})</legend>
          {#each el.items as it, i (i)}
            <div class="flex items-center gap-1.5">
              <Button variant="outline" size="sm" class="min-w-0 flex-1 justify-start" disabled={readonly} onclick={() => (signalFor = { key: 'item', item: i })}><span class="truncate">{signalWords(it.signal)}</span></Button>
              <label class="sr-only" for="{uid}-it-{i}">Label of lamp {i + 1}</label>
              <Input id="{uid}-it-{i}" class="h-8 w-24" placeholder="Label" maxlength={MAX_LABEL} disabled={readonly} value={it.label ?? ''} oninput={(e) => onpatch({ items: el.items.map((x, k) => (k === i ? { ...x, label: txt(e.currentTarget.value, MAX_LABEL) } : x)) }, `${index}.items.${i}`)} />
              <Button size="icon-sm" variant="ghost" aria-label="Remove lamp {i + 1}" disabled={readonly} onclick={() => onpatch({ items: el.items.filter((_, k) => k !== i) })}><X aria-hidden="true" /></Button>
            </div>
            <details class="pl-2">
              <summary class="text-muted-foreground cursor-pointer text-[12px]">Press: {[it.press?.tap ? humanName(it.press.tap) : '', it.press?.hold ? `hold for ${humanName(it.press.hold)}` : ''].filter(Boolean).join(', ') || 'none'}<span class="sr-only"> (lamp {i + 1})</span></summary>
              <div class="pt-1.5 pb-2"><PressFields press={it.press} name={it.label ?? signalWords(it.signal)} {values} {readonly} onchange={(p, key) => onpatch({ items: el.items.map((x, k) => { if (k !== i) return x; const { press: _p, ...rest } = x; return p ? { ...rest, press: p } : rest; }) }, key && `${index}.items.${i}.${key}`)} /></div>
            </details>
          {/each}
          <div><Button size="sm" variant="ghost" disabled={readonly || el.items.length >= MAX_LAMPS} onclick={() => (signalFor = { key: 'item', item: el.items.length })}><Plus aria-hidden="true" /> Lamp</Button></div>
        </fieldset>
        <div class="grid gap-1">{@render field(`${uid}-cols`, 'Columns', '1 to 8')}<Input id="{uid}-cols" type="number" min="1" max="8" disabled={readonly} value={el.columns ?? ''} onchange={(e) => onpatch({ columns: e.currentTarget.value === '' ? undefined : int(e.currentTarget.value, 1, 8, 1) })} /></div>
      {:else if el.kind === 'shield'}
        <label class="flex items-center gap-2 text-[12.5px]"><input type="checkbox" class="size-4" disabled={readonly} checked={!!el.total} onchange={(e) => onpatch({ total: e.currentTarget.checked || undefined })} /> Also show the total</label>
        <label class="flex items-center gap-2 text-[12.5px]"><input type="checkbox" class="size-4" disabled={readonly} checked={el.recharge !== false} aria-describedby="{uid}-recharge" onchange={(e) => onpatch({ recharge: e.currentTarget.checked ? undefined : false })} /> Show when each face recharges</label>
        <p id="{uid}-recharge" class="text-muted-foreground pl-6 text-[11.5px]">After a hit: the seconds until that face starts to recharge. "19+" is at least that long, for a face shot down to nothing; "~19" is an estimate, "..." waits for it to start. Worked out from this game build's data and what was measured since the app started. A part too small for the numbers leaves them out.</p>
      {:else if el.kind === 'spark'}
        <div class="grid gap-1">{@render field(`${uid}-win`, 'Window (seconds)', '10 to 3600')}<Input id="{uid}-win" type="number" min="10" max="3600" disabled={readonly} value={el.window_s ?? ''} onchange={(e) => onpatch({ window_s: e.currentTarget.value === '' ? undefined : int(e.currentTarget.value, 10, 3600, 60) })} /></div>
        <p class="text-muted-foreground text-[11.5px]">A history line draws the series the graphs keep: {Object.keys(SPARK_SERIES).map(signalWords).join(', ')}.</p>
      {:else if el.kind === 'timer'}
        {@render textInput('label', 'Label', el.label, MAX_LABEL)}
        {@render textInput('done_text', 'Words when done', el.done_text, MAX_LABEL)}
      {:else if el.kind === 'list'}
        <div class="grid gap-1">{@render field(`${uid}-rows`, 'Rows', '1 to 12')}<Input id="{uid}-rows" type="number" min="1" max="12" disabled={readonly} value={el.rows ?? ''} onchange={(e) => onpatch({ rows: e.currentTarget.value === '' ? undefined : int(e.currentTarget.value, 1, 12, 4) })} /></div>
      {:else if el.kind === 'guns'}
        <div class="grid gap-1">{@render field(`${uid}-rows`, 'Rows', '1 to 8, empty: as many as fit')}<Input id="{uid}-rows" type="number" min="1" max="8" disabled={readonly} value={el.rows ?? ''} onchange={(e) => onpatch({ rows: e.currentTarget.value === '' ? undefined : int(e.currentTarget.value, 1, 8, 4) })} /></div>
        <label class="flex items-center gap-2 text-[12.5px]"><input type="checkbox" disabled={readonly} checked={el.fill === true} onchange={(e) => onpatch({ fill: e.currentTarget.checked || undefined })} /> Fill the box: large rows, evenly spread</label>
      {:else if el.kind === 'timers'}
        <div class="grid gap-1">{@render field(`${uid}-rows`, 'Rows', '1 to 7, empty: as many as fit')}<Input id="{uid}-rows" type="number" min="1" max="7" disabled={readonly} value={el.rows ?? ''} onchange={(e) => onpatch({ rows: e.currentTarget.value === '' ? undefined : int(e.currentTarget.value, 1, 7, 4) })} /></div>
        <label class="flex items-center gap-2 text-[12.5px]"><input type="checkbox" disabled={readonly} checked={el.started === true} onchange={(e) => onpatch({ started: e.currentTarget.checked || undefined })} /> Only the timers you started, no hangars</label>
        <p class="text-muted-foreground text-[11.5px]">The executive hangars and the timers you start on Game data > Timers, the first to change first. They run from this PC's clock, also with Live telemetry off. A timer you added yourself shows as "Own countdown" with its length, never by the name you gave it. Over the game a part with nothing to show draws nothing.</p>
      {:else if el.kind === 'daylight'}
        <p class="text-muted-foreground text-[11.5px]">Light or night at the destination you picked on the Navigation page, how long it lasts and the next hours as a bar. It needs no /showlocation, but where you go is your own choice: it reads "Position is hidden" until you allow this screen in Settings > Add-ons > Plugins > Navigation, like the heading strip. A stream overlay never gets it. Worked out for a level horizon, so take the times as "about".</p>
      {:else if el.kind === 'body'}
        <p class="text-muted-foreground text-[11.5px]">Shows the injuries Game.log last reported, part by part, with their tier (T1 severe, T2 moderate, T3 minor). Last reported, not live: the game writes no line when you heal, so a part stays marked until 30 minutes after its notice. It needs "Read Game.log events" in Settings > Add-ons > Live telemetry.</p>
      {:else if el.kind === 'qt_floor'}
        <p class="text-muted-foreground text-[11.5px]">How high to climb before quantum travel can start at the place you are: the lowest altitude in SCM; in NAV the metres still to climb with a bar, or "QT clear". An estimate from this game build's data: press Read game data (Ships or Commodities) once for each build. {PC_NOTE}. A stream, the game overlay, a phone and the relay read "Not shown here".</p>
      {:else if el.kind === 'jump_view'}
        {@render pickSelect('style', 'Portal shape', el.style === 'auto' ? undefined : el.style, JUMP_STYLES.filter((s) => s !== 'auto'), { ring: 'Plain ring', ...Object.fromEntries(Object.entries(LOOK_MAKERS).map(([id, m]) => [id, m.name])) as Record<LookMakerId, string> }, 'The look\'s ship maker')}
        <p class="text-muted-foreground text-[11.5px]">A quantum jump as a picture, from the drive's own readings: the portal drawn as the drive calibrates, closed when ready, the tunnel with the time left, the arrival. A ship maker look draws its maker's portal, any other look a plain ring. It moves only while the drive calibrates or travels, and stands still over the game, on a stream, in a look without motion and with reduced motion: then it is a still picture with the same words.</p>
      {:else if el.kind === 'nav_strip' || el.kind === 'nav_radar'}
        {#if el.kind === 'nav_strip'}
          <label class="flex items-center gap-2 text-[12.5px]"><input type="checkbox" disabled={readonly} checked={el.plain === true} onchange={(e) => onpatch({ plain: e.currentTarget.checked || undefined })} /> Words only, no heading scale</label>
        {/if}
        <p class="text-muted-foreground text-[11.5px]">Shows where you are and where you go, from the plugin Navigation. It reads "Position is hidden" until you turn on Navigation and allow this screen in Settings > Add-ons > Plugins > Navigation (the cockpit, paired devices and the game overlay each have a switch: over the game it is Show my position over the game, and until then the part shows nothing there). A stream overlay never gets it.</p>
      {:else if el.kind === 'button'}
        <div class="grid gap-1">
          <span class="text-[12px] font-medium" id="{uid}-act-l">Action</span>
          <Button variant="outline" size="sm" class="justify-start" aria-describedby="{uid}-act-l" disabled={readonly} onclick={() => (actionOpen = true)}>{el.action ? humanName(el.action) : 'Pick an action…'}</Button>
          {#if el.action}<span class="mono text-muted-foreground text-[11px]">{el.action}</span>{/if}
          {#if DANGEROUS_ACTIONS.includes(el.action)}<p class="text-destructive flex items-center gap-1 text-[12px]"><TriangleAlert class="size-3.5" aria-hidden="true" /> Dangerous: it asks every time, naming {humanName(el.action)}.</p>{/if}
        </div>
        {@render textInput('label', 'Label', el.label, MAX_LABEL, 'your own words')}
        {#if el.action && isRelabelled(el.label, el.action)}<p class="text-warning text-[12px]">Shows "{el.label}" but presses {humanName(el.action)}. Others see both when you share it.</p>{/if}
        {@render pickSelect('icon', 'Icon', el.icon, ICONS, null, 'None')}
        {#if !el.states?.length}{@render signalButton(el.state, 'State shown on it', 'state', true)}{/if}
        <InstrumentFields {el} {values} {onpatch} {readonly} />
        <p class="text-muted-foreground text-[11.5px]">Buttons press nothing while you design. On a screen they go through Allow game actions, as every button does.</p>
      {:else if el.kind === 'stack'}
        <fieldset class="grid gap-2">
          <legend class="mb-1 text-[12px] font-medium">Cases: the first whose rule holds shows ({el.cases.length} of {MAX_CASES})</legend>
          {#each el.cases as c, i (i)}
            <div class="grid gap-1.5 rounded-md border p-2">
              <div class="flex items-center justify-between gap-2">
                <span class="text-[12.5px] font-semibold">Case {i + 1} · {c.elements.length} {c.elements.length === 1 ? "element" : "elements"}</span>
                <div class="flex gap-1">
                  <Button size="sm" variant="outline" onclick={() => onenter(i)}><Layers aria-hidden="true" /> Edit elements</Button>
                  <Button size="icon-sm" variant="ghost" aria-label="Remove case {i + 1}" disabled={readonly || el.cases.length <= 1} onclick={() => onpatch({ cases: el.cases.filter((_, k) => k !== i) })}><X aria-hidden="true" /></Button>
                </div>
              </div>
              <RuleBuilder label="Case {i + 1} shows when" rule={c.when} {values} onchange={(r: Rule | undefined) => onpatch({ cases: el.cases.map((x, k) => (k === i ? { ...x, when: r ?? x.when } : x)) })} />
            </div>
          {/each}
          <div class="flex flex-wrap gap-1.5">
            <Button size="sm" variant="ghost" disabled={readonly || el.cases.length >= MAX_CASES} onclick={() => onpatch({ cases: [...el.cases, { when: { signal: 'control.gear', is: 'UP' }, elements: [] }] })}><Plus aria-hidden="true" /> Case</Button>
            <Button size="sm" variant="outline" onclick={() => onenter('else')}><Layers aria-hidden="true" /> Edit "otherwise" ({el.else?.length ?? 0})</Button>
          </div>
        </fieldset>
      {:else if el.kind === 'party' || el.kind === 'fleet' || el.kind === 'target' || el.kind === 'help' || el.kind === 'squad'}
        {@render textInput('label', 'Label', el.label, MAX_LABEL)}
        {#if el.kind === 'party' || el.kind === 'fleet'}{@render pickSelect('size', 'Size', el.size, TEAM_SIZES, { full: 'Full: two lines each', compact: 'Compact: one line each', strip: 'Strip: a chip each' })}{/if}
        {#if el.kind !== 'target' && el.kind !== 'squad'}<div class="grid gap-1">{@render field(`${uid}-max`, 'At most', `1 to ${MAX_TEAM_ROWS}, empty: as many as fit`)}<Input id="{uid}-max" type="number" min="1" max={MAX_TEAM_ROWS} disabled={readonly} value={el.max ?? ''} onchange={(e) => onpatch({ max: e.currentTarget.value === '' ? undefined : int(e.currentTarget.value, 1, MAX_TEAM_ROWS, 5) })} /></div>{/if}
        <label class="flex items-center gap-2 text-[12.5px]"><input type="checkbox" disabled={readonly} checked={el.hide_empty === true} onchange={(e) => onpatch({ hide_empty: e.currentTarget.checked || undefined })} /> Draw nothing while there is nothing to show (always so over the game and on a stream)</label>
        {#if el.kind === 'party'}
          <div class="grid gap-0.5">
            <label class="flex items-center gap-2 text-[12.5px]"><input type="checkbox" disabled={readonly} checked={el.hide_me === true} aria-describedby="{uid}-hide-me" onchange={(e) => onpatch({ hide_me: e.currentTarget.checked || undefined })} /> Leave me out of the list</label>
            <p id="{uid}-hide-me" class="text-muted-foreground pl-6 text-[11.5px]">You are not listed; only your teammates.</p>
          </div>
          <fieldset class="grid gap-1.5" aria-describedby="{uid}-squads">
            <legend class="text-[12.5px] font-medium">Squads</legend>
            <p id="{uid}-squads" class="text-muted-foreground text-[11.5px]">When the room has squads (set on the relay's page). A strip has no headings: its chips go by squad.</p>
            <label class="flex items-center gap-2 text-[12.5px]"><input type="checkbox" disabled={readonly} checked={el.squads !== false} onchange={(e) => onpatch({ squads: e.currentTarget.checked ? undefined : false })} /> Group by squad</label>
            <label class="flex items-center gap-2 text-[12.5px]"><input type="checkbox" disabled={readonly || el.squads === false || el.my_squad_only === true} checked={el.my_squad_first !== false} aria-describedby="{uid}-mine-first" onchange={(e) => onpatch({ my_squad_first: e.currentTarget.checked ? undefined : false })} /> My squad first</label>
            <p id="{uid}-mine-first" class="text-muted-foreground pl-6 text-[11.5px]">Your squad at the top; when rows run short, the other squads fold to one line each.</p>
            <label class="flex items-center gap-2 text-[12.5px]"><input type="checkbox" disabled={readonly || el.squads === false} checked={el.my_squad_only === true} aria-describedby="{uid}-mine-only" onchange={(e) => onpatch({ my_squad_only: e.currentTarget.checked || undefined })} /> My squad only</label>
            <p id="{uid}-mine-only" class="text-muted-foreground pl-6 text-[11.5px]">Only your squad's members. In no squad, the part says so.</p>
          </fieldset>
        {/if}
        {#if relayGone}<p class="text-muted-foreground text-[11.5px]">{TEAM_ABSENT}. The part stays in your design and says so. Drawn here with a made-up team.</p>{:else}<p class="text-muted-foreground text-[11.5px]">Shows your room while "See my team" is on (Live telemetry, Relay settings). Never on a paired device; on a stream only with that source's Teammates switch on.{#if el.kind === 'help'} The key sends the name of your place to the room, only when you press it.{/if}</p>{/if}
      {:else if el.kind !== 'frame' && el.kind !== 'compass'}
        <InstrumentFields {el} {values} {onpatch} {readonly} />
      {:else if el.kind === 'frame'}
        {@render pickSelect('edge', 'Edge', el.edge, FRAME_EDGES)}
      {/if}
      {#if 'at' in el && SIZED_KINDS.includes(el.kind as ElementKind)}
        {@render pickSelect('size', 'Text size', 'size' in el ? el.size : undefined, SIZES, { m: "The look's", l: 'Large', xl: 'Very large' })}
      {/if}

      {#if PRESS_KINDS.includes(el.kind as ElementKind)}
        {#key index}<div class="border-t pt-3"><PressFields press={'press' in el ? el.press : undefined} {values} {readonly} onchange={(p, key) => onpatch({ press: p }, key && `${index}.${key}`)} /></div>{/key}
      {/if}

      <fieldset class="grid gap-1 border-t pt-3">
        <legend class="mb-1 text-[12px] font-medium">Show when</legend>
        <RuleBuilder label="Show this element when" rule={el.show} {values} onchange={(r: Rule | undefined) => onpatch({ show: r })} />
      </fieldset>
    {/if}

    <fieldset class="grid grid-cols-4 gap-1.5 border-t pt-3">
      <legend class="mb-1 text-[12px] font-medium">Place and size (cells of 24)</legend>
      {#each [['x', 'Column', 0, el.at[0]], ['y', 'Row', 0, el.at[1]], ['w', 'Width', 1, el.at[2]], ['h', 'Height', 1, el.at[3]]] as const as [k, l, lo, v] (k)}
        <div class="grid gap-0.5">
          <label for="{uid}-at-{k}" class="text-muted-foreground text-[11px]">{l}</label>
          <Input
            id="{uid}-at-{k}"
            type="number"
            min={lo}
            max={24}
            disabled={readonly}
            value={k === 'x' || k === 'y' ? v + 1 : v}
            onchange={(e) => {
              const n = int(e.currentTarget.value, k === 'x' || k === 'y' ? 1 : 1, 24, 1);
              const at = [...el.at];
              const pos = { x: 0, y: 1, w: 2, h: 3 }[k];
              at[pos] = k === 'x' || k === 'y' ? n - 1 : n;
              onplace(at[0]!, at[1]!, at[2]!, at[3]!);
            }}
          />
        </div>
      {/each}
    </fieldset>
  {:else}
    <h3 class="text-[14px] font-semibold">Panel</h3>
    <div class="grid gap-1">
      {@render field(`${uid}-name`, 'Name', `${MAX_NAME} at most`)}
      <Input id="{uid}-name" value={panel.name} maxlength={MAX_NAME} disabled={readonly} oninput={(e) => onpanel({ name: e.currentTarget.value.slice(0, MAX_NAME) || 'Panel' }, 'panel.name')} />
    </div>
    <div class="grid gap-1">
      {@render field(`${uid}-title`, 'Title on the panel', 'empty: the name')}
      <Input id="{uid}-title" value={panel.title ?? ''} maxlength={MAX_NAME} disabled={readonly} oninput={(e) => onpanel({ title: txt(e.currentTarget.value, MAX_NAME) }, 'panel.title')} />
    </div>
    <fieldset class="grid gap-1.5">
      <legend class="mb-1 text-[12px] font-medium">Size on a page (columns of 24, rows)</legend>
      {#each [['default', 'Default'], ['min', 'Smallest'], ['max', 'Largest']] as const as [k, l] (k)}
        <div class="grid grid-cols-[5.5rem_1fr_1fr] items-center gap-1.5">
          <span class="text-muted-foreground text-[12px]">{l}</span>
          <label class="sr-only" for="{uid}-sz-{k}-w">{l} width</label>
          <Input id="{uid}-sz-{k}-w" type="number" min="1" max={PAGE_COLS} disabled={readonly} value={panel.size[k][0]} onchange={(e) => onpanel({ size: { ...panel.size, [k]: [int(e.currentTarget.value, 1, PAGE_COLS, panel.size[k][0]), panel.size[k][1]] } })} />
          <label class="sr-only" for="{uid}-sz-{k}-h">{l} height</label>
          <Input id="{uid}-sz-{k}-h" type="number" min="1" max={PAGE_MAX_ROWS} disabled={readonly} value={panel.size[k][1]} onchange={(e) => onpanel({ size: { ...panel.size, [k]: [panel.size[k][0], int(e.currentTarget.value, 1, PAGE_MAX_ROWS, panel.size[k][1])] } })} />
        </div>
      {/each}
    </fieldset>
    <fieldset class="grid gap-1.5">
      <legend class="mb-1 text-[12px] font-medium">Shown only while</legend>
      <div class="grid grid-cols-2 gap-1">
        {#each CONTEXTS as c (c)}
          <label class="flex items-center gap-2 text-[12.5px]">
            <input
              type="checkbox"
              class="size-4"
              disabled={readonly}
              checked={panel.needs?.context.includes(c) ?? false}
              onchange={(e) => onpanel({ needs: withContext(panel.needs, c, e.currentTarget.checked) })}
            />
            {CONTEXT_WORDS[c]}
          </label>
        {/each}
      </div>
      {#if !panel.needs}<p class="text-muted-foreground text-[11.5px]">None ticked: always shown.</p>{/if}
      <span class="mt-1 text-[12px] font-medium">And only from the seat</span>
      <div class="grid grid-cols-3 gap-1">
        {#each SEATS as s (s)}
          <label class="flex items-center gap-2 text-[12.5px]">
            <input
              type="checkbox"
              class="size-4"
              disabled={readonly}
              checked={panel.needs?.seat?.includes(s) ?? false}
              onchange={(e) => onpanel({ needs: withSeat(panel.needs, s, e.currentTarget.checked) })}
            />
            {SEAT_WORDS[s]}
          </label>
        {/each}
      </div>
      <p class="text-muted-foreground text-[11.5px]">None ticked: any seat. Ticking one with no activity ticks those in a vehicle. Until the game says your seat, the panel shows.</p>
      {#if panel.needs}
        <div class="grid gap-1">
          {@render field(`${uid}-empty`, 'Words shown otherwise')}
          <Input id="{uid}-empty" value={panel.needs.empty ?? ''} placeholder={outsideWords({ ...panel.needs, empty: undefined })} maxlength={MAX_NAME} disabled={readonly} oninput={(e) => onpanel({ needs: withEmpty(panel.needs!, txt(e.currentTarget.value, MAX_NAME) ?? '') }, 'panel.empty')} />
        </div>
      {/if}
    </fieldset>
    <p class="text-muted-foreground text-[12px]">Select an element on the canvas or in the list to edit it. {layer.stack ? 'You are inside a switch case.' : ''}</p>
  {/if}
</div>

<SignalPicker bind:open={() => signalFor !== null, (v) => !v && (signalFor = null)} title={signalFor?.key === 'state' ? 'State shown on the button' : 'Pick a signal'} filter={pickFilter} current={pickCurrent} {values} onpick={picked} />
<ActionPicker bind:open={actionOpen} current={el?.kind === 'button' ? el.action : ''} onpick={(a) => onpatch({ action: a })} />
