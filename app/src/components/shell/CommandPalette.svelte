<script lang="ts">
  /**
   * Ctrl/Cmd+K command palette (spec 9.3): go to a screen, switch channel, apply, re-run setup,
   * make the interface larger or smaller (Settings → Appearance → Interface size).
   * Apply is listed only when writing is allowed (not while the game runs or a job runs).
   * With Developer mode on (addendum 7.8): "Find record…" searches the explorer for the typed
   * text, "Open record by GUID" opens a pasted GUID. Any typed text also offers "Where to buy …":
   * the Shops screen's item search with that text.
   */
  import * as Dialog from '@/components/ui/dialog';
  import { Input } from '@/components/ui/input';
  import { flatItems, fullLabel, navGroups, type ScreenId } from '@/lib/nav';
  import { app } from '@/lib/stores/app.svelte';
  import { dev } from '@/lib/stores/dev.svelte';
  import { telemetry } from '@/lib/stores/telemetry.svelte';
  import { isGuidLike } from '@/lib/devnav';
  import { whereToBuyLabel } from '@/lib/shops';
  import { shopsState } from '@/lib/stores/shops.svelte';
  import { cn } from '@/lib/utils';
  import { share } from '@/lib/stores/shareState.svelte';
  import { plugins } from '@/lib/stores/plugins.svelte';
  import { JOYSTICKS_PLUGIN, NAV_PLUGIN, VIRPIL_PLUGIN } from '@/lib/plugins';
  import { zoomTarget } from '@/lib/uiscale';

  let { open = $bindable(false), go }: { open: boolean; go: (s: ScreenId) => void } = $props();
  let q = $state('');
  let sel = $state(0);

  interface Cmd {
    id: string;
    label: string;
    hint: string;
    run: () => void;
  }
  const devOn = $derived(!!app.settings?.advanced.developer_mode);
  // The typed text is captured now: running a command clears the input first.
  const devCmds = $derived.by<Cmd[]>(() => {
    const typed = q.trim();
    return devOn
      ? [
          { id: 'dev-find', label: typed ? `Find record “${typed}”` : 'Find record…', hint: 'Explorer', run: () => dev.findRecord(typed, () => go('explorer')) },
          ...(isGuidLike(typed) ? [{ id: 'dev-guid', label: `Open record ${typed}`, hint: 'Explorer', run: () => dev.openRecord(typed, () => go('explorer')) }] : [{ id: 'dev-guid', label: 'Open record by GUID', hint: 'Paste a GUID', run: () => dev.findRecord('', () => go('explorer')) }]),
        ]
      : [];
  });
  // Like the dev commands, it takes the typed text (captured now) and always shows with some.
  const shopCmds = $derived.by<Cmd[]>(() => {
    const typed = q.trim();
    const label = whereToBuyLabel(typed);
    return label ? [{ id: 'shop-item', label, hint: 'Shops', run: () => shopsState.findItem(typed, () => go('shops')) }] : [];
  });
  const cmds = $derived<Cmd[]>([
    // Hint: the shortcut, else the badge, else the sidebar group (only Dev screens read "Developer").
    ...navGroups(devOn, telemetry.status ? telemetry.enabled : null, { devices: plugins.phase(VIRPIL_PLUGIN) === 'on', joysticks: plugins.phase(JOYSTICKS_PLUGIN) === 'on', nav: plugins.phase(NAV_PLUGIN) === 'on', without: share.without }).flatMap((g) =>
      // A page under another carries that one's name ("Sharing: Team relay").
      flatItems([g]).map((n) => ({ id: `go-${n.id}`, label: `Go to ${fullLabel(n)}`, hint: n.key ? `Alt+${n.key}` : (n.badge ?? (g.label === 'Dev' ? 'Developer' : (g.label ?? 'Screen'))), run: () => go(n.id) })),
    ),
    ...app.channels.map((c) => ({ id: `ch-${c.channel}`, label: `Switch to ${c.channel}`, hint: 'Channel', run: () => app.selectChannel(c.channel) })),
    ...(app.channel?.set_up && !app.blocked ? [{ id: 'apply', label: `Apply to ${app.channel.channel}`, hint: 'Action', run: () => app.requestApply() }] : []),
    // While the game runs: the header's "Apply when game closes" toggle.
    ...(app.channel?.set_up && (app.channel.game_running || app.queued) && !app.busy
      ? [{ id: 'apply-queue', label: app.queued ? `Cancel apply when ${app.channel.channel} closes` : `Apply to ${app.channel.channel} when the game closes`, hint: 'Action', run: () => app.toggleQueue() }]
      : []),
    { id: 'setup', label: 'Run setup again', hint: 'Action', run: () => (app.wizard = true) },
    ...(app.settings
      ? [
          { id: 'scale-up', label: 'Larger interface', hint: 'Ctrl+=', run: () => void app.setUiScale((cur) => zoomTarget(cur, 'in')) },
          { id: 'scale-down', label: 'Smaller interface', hint: 'Ctrl+-', run: () => void app.setUiScale((cur) => zoomTarget(cur, 'out')) },
          { id: 'scale-reset', label: 'Interface size 100%', hint: 'Ctrl+0', run: () => void app.setUiScale((cur) => zoomTarget(cur, 'reset')) },
        ]
      : []),
  ]);
  // The shop and dev commands take the typed text as their argument, so they always show.
  const shown = $derived([...cmds.filter((c) => c.label.toLowerCase().includes(q.trim().toLowerCase())), ...shopCmds, ...devCmds]);
  $effect(() => {
    void q;
    sel = 0;
  });

  function run(c: Cmd | undefined) {
    if (!c) return;
    open = false;
    q = '';
    c.run();
  }
  function key(e: KeyboardEvent) {
    if (e.key === 'ArrowDown') sel = Math.min(shown.length - 1, sel + 1);
    else if (e.key === 'ArrowUp') sel = Math.max(0, sel - 1);
    else if (e.key === 'Enter') run(shown[sel]);
    else return;
    e.preventDefault();
  }
</script>

<Dialog.Root bind:open>
  <Dialog.Content class="top-[20%] translate-y-0 gap-2 p-2 sm:max-w-md" showCloseButton={false}>
    <Dialog.Title class="sr-only">Command palette</Dialog.Title>
    <Input
      bind:value={q}
      placeholder="Type a command or screen"
      aria-label="Command"
      role="combobox"
      aria-expanded="true"
      aria-controls="palette-list"
      aria-activedescendant={shown[sel] ? `pal-${shown[sel]!.id}` : undefined}
      onkeydown={key}
    />
    <ul id="palette-list" role="listbox" class="max-h-72 overflow-y-auto">
      {#each shown as c, i (c.id)}
        <li
          id="pal-{c.id}"
          role="option"
          aria-selected={i === sel}
          class={cn('flex h-8 cursor-pointer items-center justify-between rounded-md px-2', i === sel && 'bg-accent')}
          onpointerenter={() => (sel = i)}
          onclick={() => run(c)}
          onkeydown={() => {}}
        >
          <span>{c.label}</span><span class="text-muted-foreground mono text-[11px]">{c.hint}</span>
        </li>
      {:else}
        <li class="text-muted-foreground px-2 py-4 text-center">No command matches.</li>
      {/each}
    </ul>
  </Dialog.Content>
</Dialog.Root>
