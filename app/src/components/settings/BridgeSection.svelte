<script lang="ts">
  /**
   * Settings -> Experimental -> Telemetry bridge (docs/telemetry-bridge.md,
   * docs/plans/specs/sc-telemetry-port.md D5): a loopback HTTP server that serves the live
   * telemetry to programs on this PC (Stream Deck keys, the Edge Dash plugin). Off by default;
   * the switch and port are saved. It listens only while Live telemetry is on too, on
   * 127.0.0.1 only, and never moves to another port by itself. The status is read again every
   * two seconds while this card is shown (open streams change on their own).
   *
   * Below it (D7): "Allow key presses from the bridge" (off by default, saved) and the
   * dangerous actions a program may press, each ticked by the user (none by default).
   */
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import { Checkbox } from '@/components/ui/checkbox';
  import { Input } from '@/components/ui/input';
  import { Label } from '@/components/ui/label';
  import { Skeleton } from '@/components/ui/skeleton';
  import SwitchRow from '@/components/common/SwitchRow.svelte';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import { toContractError } from '@/lib/contract/client';
  import { telemetryApi, type TelemetryBridgeStatus } from '@/lib/contract/telemetry';
  import { BRIDGE_SECTION, BRIDGE_WARNING, DANGEROUS_HINT, TRIGGERS_WARNING, bridgeView, dangerousLabel, parsePort, streamsText, triggersNote, withApproval } from '@/lib/bridge';
  import { telemetry } from '@/lib/stores/telemetry.svelte';
  import { toast } from '@/lib/stores/toast.svelte';

  const uid = $props.id();
  let st = $state<TelemetryBridgeStatus | null>(null);
  let busy = $state(false);
  let error = $state<string | null>(null);

  $effect(() => {
    let stale = false;
    const read = () =>
      telemetryApi
        .bridgeStatus()
        .then((s) => {
          if (!stale) st = s;
        })
        .catch((e) => {
          if (!stale) error = toContractError(e).message;
        });
    void read();
    const id = setInterval(() => void read(), 2000);
    return () => {
      stale = true;
      clearInterval(id);
    };
  });

  // The field shows what is saved until the user edits it; keyed on the saved number.
  let port = $state('');
  const savedPort = $derived(st?.settings.port ?? null);
  $effect(() => {
    if (savedPort !== null) port = String(savedPort);
  });

  async function save(enabled: boolean, p: number) {
    busy = true;
    error = null;
    try {
      const was = st?.settings.enabled ?? false;
      st = await telemetryApi.configureBridge({ enabled, port: p });
      if (enabled !== was) toast('success', enabled ? 'Telemetry bridge on' : 'Telemetry bridge off', enabled ? `Programs on this PC can read the telemetry at 127.0.0.1:${p} while Live telemetry is on.` : 'Nothing is served any more.');
    } catch (e) {
      error = toContractError(e).message;
    } finally {
      busy = false;
    }
  }

  async function saveKeys(allow: boolean, approved: string[]) {
    busy = true;
    error = null;
    try {
      const was = st?.triggers.allow_triggers ?? false;
      st = await telemetryApi.bridgeTriggers({ allow_triggers: allow, approved });
      if (allow !== was) toast(allow ? 'warning' : 'success', allow ? 'Key presses from the bridge on' : 'Key presses from the bridge off', allow ? 'Programs on this PC can now press game keys through the bridge.' : 'Programs can only read the telemetry now.');
    } catch (e) {
      error = toContractError(e).message;
    } finally {
      busy = false;
    }
  }

  function savePort() {
    if (!st) return;
    const r = parsePort(port, telemetry.status?.settings.port ?? null);
    if ('error' in r) {
      error = r.error;
      return;
    }
    if (r.port !== st.settings.port) void save(st.settings.enabled, r.port);
  }

  const view = $derived(st ? bridgeView(st) : null);
  const triggerNote = $derived(st ? triggersNote(st) : null);
</script>

<section class="grid gap-2 border-t pt-3" id={BRIDGE_SECTION} aria-labelledby="{uid}-title">
  <div class="grid gap-0.5">
    <h3 id="{uid}-title" class="text-[13px] font-medium">Telemetry bridge</h3>
    <p class="text-muted-foreground text-xs">For Stream Deck keys and dashboards on this PC, while Live telemetry is on.</p>
  </div>
  {#if !st}
    <Skeleton class="h-12 w-full" />
  {:else}
    <SwitchRow
      id="{uid}-enabled"
      label="Serve telemetry to programs on this PC"
      hint="Programs on other computers cannot reach it."
      checked={st.settings.enabled}
      disabled={busy}
      onchange={(on) => void save(on, st!.settings.port)}
    >
      {#snippet details()}
        <p>Served on 127.0.0.1 only, and only while Live telemetry is on. Off until you turn it on; your choice is kept for the next start. Programs can read the telemetry but cannot press keys unless you also allow it below.</p>
        <p>Your wallet balance, player name and the People list are never served. Everything else the game sends is served as it is, including the mission you track (its text can name another player), your ship's name and the shard.</p>
      {/snippet}
    </SwitchRow>
    {#if st.settings.enabled}<p class="text-warning flex items-start gap-1.5 text-[12px]" role="note"><TriangleAlert class="mt-0.5 size-3.5 shrink-0" aria-hidden="true" /> {BRIDGE_WARNING}</p>{/if}
    <div class="grid gap-1.5 pl-[42px]">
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
      {#if st.triggers.allow_triggers}<p class="text-warning flex items-start gap-1.5 text-[12px]" role="note"><TriangleAlert class="mt-0.5 size-3.5 shrink-0" aria-hidden="true" /> {TRIGGERS_WARNING}</p>{/if}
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
    </div>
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
    {#if view}
      <div class="grid gap-1 text-[12px]" role="status">
        <div class="flex flex-wrap items-center gap-2">
          <ToneBadge tone={view.tone} label={view.label} />
          <span class="min-w-0 flex-1 [overflow-wrap:anywhere]">{view.sentence}</span>
        </div>
        {#if st.state === 'listening'}<span class="text-muted-foreground">{streamsText(st.streams)}</span>{/if}
      </div>
    {/if}
    {#if error}<p class="text-destructive text-[12px] [overflow-wrap:anywhere]" role="alert">{error}</p>{/if}
  {/if}
</section>
