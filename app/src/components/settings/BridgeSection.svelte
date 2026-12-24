<script lang="ts">
  /**
   * The telemetry bridge's own settings, while its plugin is on: Settings > Add-ons > Plugins >
   * Telemetry bridge and Cockpit > Sharing > Programs on this PC (docs/telemetry-bridge.md,
   * docs/plans/specs/sc-telemetry-port.md D5): a loopback HTTP server that serves the live
   * telemetry to programs on this PC (Stream Deck keys, dashboards). Its switch is
   * the plugin's (PluginHead.svelte); the port is saved here. It listens only while Live telemetry is on too, on
   * 127.0.0.1 only, and never moves to another port by itself. The status is read again every
   * two seconds while this card or the Live telemetry page's quick settings are shown (open
   * streams change on their own); the state is shared with them (lib/stores/bridge.svelte.ts).
   *
   * "Key presses" (D7): "Allow key presses from the bridge" (off by default, saved) and the
   * dangerous actions a program may press, each ticked by the user (none by default).
   */
  import { untrack } from 'svelte';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import { Checkbox } from '@/components/ui/checkbox';
  import { Input } from '@/components/ui/input';
  import { Label } from '@/components/ui/label';
  import { Skeleton } from '@/components/ui/skeleton';
  import PluginSection from '@/components/settings/plugins/PluginSection.svelte';
  import SwitchRow from '@/components/common/SwitchRow.svelte';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import { BRIDGE_SECTION, BRIDGE_WARNING, DANGEROUS_HINT, TRIGGERS_WARNING, bridgeView, dangerousLabel, parsePort, streamsText, triggersNote, withApproval } from '@/lib/bridge';
  import { telemetry } from '@/lib/stores/telemetry.svelte';
  import { bridge } from '@/lib/stores/bridge.svelte';

  const uid = $props.id();
  const st = $derived(bridge.st);
  const busy = $derived(bridge.busy);
  const error = $derived(bridge.error);

  // Shared with the Live page's quick settings: one poll while either is shown.
  $effect(() => untrack(() => bridge.watch()));

  // The field shows what is saved until the user edits it; keyed on the saved number.
  let port = $state('');
  const savedPort = $derived(st?.settings.port ?? null);
  $effect(() => {
    if (savedPort !== null) port = String(savedPort);
  });

  const save = (enabled: boolean, p: number) => bridge.save(enabled, p);
  const saveKeys = (allow: boolean, approved: string[]) => bridge.saveKeys(allow, approved);

  function savePort() {
    if (!st) return;
    const r = parsePort(port, telemetry.status?.settings.port ?? null);
    if ('error' in r) {
      bridge.error = r.error;
      return;
    }
    if (r.port !== st.settings.port) void save(st.settings.enabled, r.port);
  }

  const view = $derived(st ? bridgeView(st) : null);
  /** The port is taken or cannot be used: the section that fixes it opens. */
  const connAttention = $derived(st?.state === 'port_in_use' || st?.state === 'failed' || !!error);
  const triggerNote = $derived(st ? triggersNote(st) : null);
</script>

<div class="grid gap-2" id={BRIDGE_SECTION} data-setting-row>
  {#if !st}
    <Skeleton class="h-24 w-full" />
  {:else}
    <PluginSection title="Connection" summary={view ? `${view.label}, port ${st.settings.port}` : `Port ${st.settings.port}`} attention={connAttention}>
      {#if view}
        <div class="grid gap-1 text-[12px]" role="status">
          <div class="flex flex-wrap items-center gap-2">
            <ToneBadge tone={view.tone} label={view.label} />
            <span class="min-w-0 flex-1 [overflow-wrap:anywhere]">{view.sentence}</span>
          </div>
          {#if st.state === 'listening'}<span class="text-muted-foreground">{streamsText(st.streams)}</span>{/if}
        </div>
      {/if}
      <div class="grid gap-1 text-[12px]">
        <div class="flex flex-wrap items-center gap-2">
          <label for="{uid}-port" class="font-medium">Port</label>
          <Input
            id="{uid}-port"
            class="h-7 w-24 font-mono text-[12px]"
            inputmode="numeric"
            bind:value={port}
            aria-invalid={!!error}
            aria-describedby="{uid}-port-hint"
            onblur={savePort}
            onkeydown={(e: KeyboardEvent) => e.key === 'Enter' && savePort()}
            disabled={busy}
          />
        </div>
        <span id="{uid}-port-hint" class="text-muted-foreground">Programs that read the bridge expect {st.default_port}; if you change it, change it in those programs too.</span>
      </div>
    </PluginSection>
    <PluginSection title="What programs can read" summary="On this PC only; never your balance or name">
      <p class="text-warning flex items-start gap-1.5 text-[12px]" role="note"><TriangleAlert class="mt-0.5 size-3.5 shrink-0" aria-hidden="true" /> {BRIDGE_WARNING}</p>
      <div class="text-muted-foreground grid gap-1.5 text-[12px]">
        <p>Served on 127.0.0.1 only, and only while Live telemetry is on: programs on other computers cannot reach it. Programs can read the telemetry but cannot press keys unless you also allow it.</p>
        <p>Your wallet balance, player name and the People list are never served. Everything else the game sends is served as it is, including the mission you track (its text can name another player), your ship's name and the shard.</p>
      </div>
    </PluginSection>
    <PluginSection title="Key presses" summary={st.triggers.allow_triggers ? 'Allowed' : 'Not allowed'} id="bridge-keys">
      <SwitchRow
        id="{uid}-keys"
        label="Allow key presses from the bridge"
        hint="Lets those programs press the game keys the Live telemetry screen offers."
        checked={st.triggers.allow_triggers}
        disabled={busy}
        onchange={(on) => void saveKeys(on, st!.triggers.approved)}
      >
        {#snippet details()}<p>Off by default. Only actions the game lists can be pressed, like the buttons on the Live telemetry screen. Each press is noted in Activity.</p>{/snippet}
      </SwitchRow>
      <p class="text-warning flex items-start gap-1.5 text-[12px]" role="note"><TriangleAlert class="mt-0.5 size-3.5 shrink-0" aria-hidden="true" /> {TRIGGERS_WARNING}</p>
      {#if triggerNote}<p class="text-muted-foreground text-[12px]">{triggerNote}</p>{/if}
      {#if st.triggers.allow_triggers}
        <fieldset class="grid gap-1.5 text-[12px]" aria-describedby="{uid}-danger-hint">
          <legend class="font-medium">Dangerous actions programs may press</legend>
          <span id="{uid}-danger-hint" class="text-muted-foreground">{DANGEROUS_HINT}</span>
          {#each Array.isArray(st.dangerous) ? st.dangerous : [] as action (action)}
            <div class="flex items-start gap-2">
              <Checkbox
                id="{uid}-ok-{action}"
                class="mt-0.5"
                checked={st.triggers.approved.includes(action)}
                disabled={busy}
                onCheckedChange={(v) => void saveKeys(true, withApproval(st!.triggers.approved, action, v === true))}
              />
              <Label for="{uid}-ok-{action}" class="flex flex-wrap items-baseline gap-x-2 font-normal">
                <span>{dangerousLabel(action)}</span>
                <span class="text-muted-foreground font-mono text-[11px] [overflow-wrap:anywhere]">{action}</span>
              </Label>
            </div>
          {/each}
        </fieldset>
      {/if}
    </PluginSection>
  {/if}
  {#if error}<p class="text-destructive text-[12px] [overflow-wrap:anywhere]" role="alert">{error}</p>{/if}
</div>
