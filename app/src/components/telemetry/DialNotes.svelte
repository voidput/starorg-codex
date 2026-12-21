<script lang="ts">
  /**
   * Under the waiting hero: where the page dials and why, the launcher port variable, what the
   * game's Game.log says, and (when the game refused the passphrase, or one is held) a
   * password field for the passphrase the game shows under Options > Comms. Text only. The
   * typed value goes to the app once and the field is emptied; the app keeps it in memory
   * until Stop and never shows it again (`docs/plans/specs/telemetry-port-discovery.md`).
   * "Remember on this PC" (opt-in, the same switch as in Settings) keeps a typed one in the
   * system keyring, or a private file in the app folder when there is none; Forget drops this
   * channel's typed and remembered one.
   */
  import { Button } from '@/components/ui/button';
  import { Input } from '@/components/ui/input';
  import { Switch } from '@/components/ui/switch';
  import { Label } from '@/components/ui/label';
  import { telemetryApi } from '@/lib/contract/telemetry';
  import { toContractError } from '@/lib/contract/client';
  import { telemetry } from '@/lib/stores/telemetry.svelte';
  import { dialLines, passphraseMemoryText } from '@/lib/telemetry';

  const d = $derived(telemetry.status?.discovery ?? null);
  const lines = $derived(dialLines(d));
  const refused = $derived(telemetry.link.state === 'passphrase_refused' || telemetry.link.state === 'no_passphrase_yet');
  // Kept while a refusal stands (until a connection works or Stop), so the field never unmounts
  // between retries while the user types.
  const showEntry = $derived(refused || !!d?.typed || (Array.isArray(d?.refused_tried) && telemetry.link.state !== 'connected'));
  const memory = $derived(telemetry.status?.passphrase_memory ?? null);
  const remember = $derived(!!memory?.remember);
  const held = $derived(!!d?.typed || !!d?.remembered);
  let draft = $state('');
  let error = $state<string | null>(null);
  let busy = $state(false);

  // A new link state: read the dialling facts again (they change with it). Primitive dependency.
  const linkState = $derived(telemetry.link.state);
  $effect(() => {
    if (linkState === 'disabled') return;
    void telemetry.load();
  });

  // While nothing answers, the notes (what Game.log says, the launcher variable) can change
  // without a new link state: read them again now and then.
  const quietLink = $derived(linkState === 'game_not_running' || linkState === 'unreachable');
  $effect(() => {
    if (!quietLink) return;
    const t = setInterval(() => void telemetry.load(), 15_000);
    return () => clearInterval(t);
  });

  async function setRemember(on: boolean) {
    busy = true;
    error = null;
    try {
      await telemetryApi.rememberPassphrase(on);
      await telemetry.load();
    } catch (e) {
      // What is kept may have changed all the same: show what is saved now.
      await telemetry.load();
      error = toContractError(e).message;
    } finally {
      busy = false;
    }
  }

  async function send(value: string | null) {
    busy = true;
    error = null;
    try {
      await telemetryApi.passphrase(value);
      await telemetry.load();
    } catch (e) {
      error = toContractError(e).message;
    } finally {
      // Never kept in the page.
      draft = '';
      busy = false;
    }
  }
</script>

{#if lines.length || d?.external_warning || showEntry}
  <div class="grid max-w-prose gap-1 text-[12px]">
    {#if d?.external_warning}<p class="text-warning font-medium" role="alert">{d.external_warning}</p>{/if}
    {#each lines as l, i (i)}
      <p class="text-muted-foreground">{l}</p>
    {/each}
    {#if showEntry}
      <form
        class="mt-1 flex flex-wrap items-center gap-2"
        onsubmit={(e) => {
          e.preventDefault();
          if (draft.trim()) void send(draft);
        }}
      >
        <label class="sr-only" for="tele-passphrase">Telemetry passphrase</label>
        <Input id="tele-passphrase" type="password" class="mono h-7 w-56 text-[12px]" bind:value={draft} placeholder={d?.typed ? 'Typed one held; type to replace' : d?.remembered ? 'Remembered one held; type to replace' : 'Passphrase from Options > Comms'} spellcheck={false} autocomplete="off" aria-describedby="tele-passphrase-hint" />
        <Button type="submit" variant="outline" size="sm" disabled={busy || !draft.trim()}>Use</Button>
        {#if held}<Button type="button" variant="ghost" size="sm" disabled={busy} onclick={() => send(null)}>Forget</Button>{/if}
      </form>
      <div class="flex items-center gap-2">
        <Switch id="tele-passphrase-remember" size="sm" checked={remember} disabled={busy} onCheckedChange={(v) => void setRemember(v)} aria-describedby="tele-passphrase-hint" />
        <Label for="tele-passphrase-remember" class="text-[12px] font-normal">Remember passphrase on this PC</Label>
      </div>
      <p id="tele-passphrase-hint" class="text-muted-foreground">
        {#if remember}
          {passphraseMemoryText(memory)} Never shown or logged; Forget, or switching this off, removes it.
        {:else}
          Kept in memory for this app session only, never saved or shown; Stop forgets it.
        {/if}
      </p>
      {#if error}<p class="text-destructive" role="alert">{error}</p>{/if}
    {/if}
  </div>
{/if}
