<script lang="ts">
  /**
   * The port notice (docs/plans/specs/telemetry-port-discovery.md, owner decision 2026-12-20):
   * the game's Game.log names a port other than the one chosen in Settings, and the user has not
   * said which counts. Until they do, the app dials the log's port (so things still connect).
   * [Use <log>] saves the log's port to Settings and reconnects; [Keep <settings>] keeps the
   * Settings port over the log while the log names this port (a game that moves to another port
   * asks again). Only while the game's process is seen (a Game.log left behind by a closed game
   * never offers its port). Never shown for 2942 to 2945 or 50051 in Settings: 2942 is the
   * game's default the app used to save by itself, 2942 to 2945 the game's own ports (tried
   * anyway), 50051 this app's earlier default.
   */
  import Info from '@lucide/svelte/icons/info';
  import { Button } from '@/components/ui/button';
  import { telemetryApi, type TelemetryPortChoice } from '@/lib/contract/telemetry';
  import { toContractError } from '@/lib/contract/client';
  import { telemetry } from '@/lib/stores/telemetry.svelte';
  import { portNoticeText } from '@/lib/telemetry';

  const notice = $derived(telemetry.status?.discovery?.port_notice ?? null);
  let busy = $state(false);
  let error = $state<string | null>(null);

  // A new link state: the dialling facts (and the notice) may have changed. Primitive dependency.
  const linkState = $derived(telemetry.link.state);
  $effect(() => {
    if (linkState === 'disabled') return;
    void telemetry.load();
  });

  async function choose(choice: TelemetryPortChoice, logPort: number) {
    busy = true;
    error = null;
    try {
      await telemetryApi.portChoice({ choice, log_port: logPort });
      await telemetry.load();
    } catch (e) {
      error = toContractError(e).message;
    } finally {
      busy = false;
    }
  }
</script>

{#if notice}
  {@const t = portNoticeText(notice)}
  <section aria-labelledby="tele-port-notice" class="border-info/40 bg-info/5 grid max-w-[90ch] gap-2 rounded-lg border px-3 py-2.5 text-[12.5px]" data-port-notice>
    <div class="flex items-start gap-2">
      <Info class="text-info mt-0.5 size-4 shrink-0" aria-hidden="true" />
      <div class="grid gap-0.5">
        <h2 id="tele-port-notice" class="font-medium">{t.title}</h2>
        <p class="text-muted-foreground">{t.detail}</p>
      </div>
    </div>
    <div class="flex flex-wrap gap-2 pl-6">
      <Button size="sm" disabled={busy} onclick={() => void choose('use_log', notice.log_port)}>{t.use}</Button>
      <Button size="sm" variant="outline" disabled={busy} onclick={() => void choose('keep_settings', notice.log_port)}>{t.keep}</Button>
    </div>
    {#if error}<p class="text-destructive pl-6" role="alert">{error}</p>{/if}
  </section>
{/if}
