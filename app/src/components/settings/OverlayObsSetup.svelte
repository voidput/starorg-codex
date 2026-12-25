<script lang="ts">
  /**
   * Putting one overlay into OBS (docs/telemetry-overlay.md "Add it in OBS"), under the selected
   * overlay on the Stream overlay (OBS) card:
   *
   * - **Add to OBS**: the app creates the Browser Source in OBS's current scene over OBS's own
   *   WebSocket server on 127.0.0.1 (src/overlay/obs.rs), or updates this overlay's own source
   *   ("StarOrg Codex: <overlay name>", found again by its address). The password is typed here for the one call; "Remember the
   *   password on this PC" keeps it in the app's secret store (the OS keyring), never in
   *   config.toml, and it never comes back to this window.
   * - **By hand**: the numbered steps, with Copy address and Copy size, the exact width and
   *   height, the "Control audio via OBS" tick that matches this overlay's sound switch, and
   *   where OBS's WebSocket setting is.
   */
  import { onMount } from 'svelte';
  import { Button } from '@/components/ui/button';
  import { Input } from '@/components/ui/input';
  import { Label } from '@/components/ui/label';
  import { Switch } from '@/components/ui/switch';
  import { obsPortValue, obsSourceName } from '@/lib/overlayCard';
  import { overlay } from '@/lib/stores/overlay.svelte';

  /** What is put into OBS: a preset or custom overlay (its `OverlayViewInfo`), or a panel overlay source of the designer. */
  type ObsTarget = { id: string; name: string; url: string; cosmetics: { w: number; h: number }; sound: { play: boolean }; widgets: { alerts: boolean } };
  let { view, overlayOn, where = 'above' }: { view: ObsTarget; overlayOn: boolean; /** Where its switch is. */ where?: string } = $props();

  onMount(() => void overlay.loadObs());

  let port = $state('');
  let password = $state('');
  let remember = $state(false);
  let filled = false;
  let copied = $state<string | null>(null);
  $effect(() => {
    const o = overlay.obs;
    if (!o || filled) return;
    filled = true;
    port = String(o.port);
    remember = o.password_saved;
  });

  const plays = $derived(view.sound.play && view.widgets.alerts);
  const portNumber = $derived(obsPortValue(port));

  async function add() {
    if (portNumber === null) return;
    const typed = password;
    // The typed value is not kept in the window after the call, taken or refused.
    password = '';
    await overlay.addToObs({ id: view.id, port: portNumber, password: typed || null, remember });
  }
  // Another overlay picked: the typed password and the last result go.
  let shownId: string | null = null;
  $effect(() => {
    const id = view.id;
    if (shownId === null || id === shownId) {
      shownId = id;
      return;
    }
    shownId = id;
    password = '';
    overlay.obsResult = null;
  });
  async function copy(what: string, text: string) {
    if (!(await overlay.copy(text))) return;
    copied = what;
    setTimeout(() => (copied === what ? (copied = null) : null), 2000);
  }
</script>

<section class="grid gap-2 rounded-lg border p-3" aria-labelledby="overlay-obs-title">
  <h3 id="overlay-obs-title" class="text-[14px] font-semibold">Add {view.name} to OBS</h3>
  <p class="text-muted-foreground">
    Add to OBS makes a Browser Source named "{obsSourceName(view.id, view.name)}" in the scene OBS shows now, with this overlay's address and size{plays ? ' and Control audio via OBS ticked' : ''}. Each overlay has its own source: pressed again, the app updates this overlay's source (found by its address, whatever it is called in OBS) and never changes another overlay's. It needs OBS 28 or newer with its WebSocket server on: in OBS, <b>Tools</b> &gt; <b>WebSocket Server Settings</b> &gt; <b>Enable WebSocket server</b>. The app only talks to OBS on this PC (127.0.0.1).
  </p>
  <form
    class="flex flex-wrap items-end gap-2"
    onsubmit={(e) => {
      e.preventDefault();
      void add();
    }}
  >
    <label class="grid gap-1 text-[12px]" for="overlay-obs-port">WebSocket port <Input id="overlay-obs-port" class="mono h-8 w-24" bind:value={port} inputmode="numeric" /></label>
    <label class="grid gap-1 text-[12px]" for="overlay-obs-password">
      Password
      <Input id="overlay-obs-password" type="password" class="mono h-8 w-56" bind:value={password} placeholder={overlay.obs?.password_saved && remember ? 'Remembered; type to replace' : 'Empty if OBS has none'} spellcheck={false} autocomplete="off" aria-describedby="overlay-obs-password-hint" />
    </label>
    <Button type="submit" size="sm" disabled={overlay.obsBusy || portNumber === null}>{overlay.obsBusy ? 'Adding...' : 'Add to OBS'}</Button>
  </form>
  {#if portNumber === null && port.trim() !== ''}<p class="text-warning">The port is a number from 1 to 65535 (OBS's default is 4455).</p>{/if}
  <div class="flex flex-wrap items-center gap-2">
    <Switch id="overlay-obs-remember" size="sm" checked={remember} disabled={overlay.obsBusy} onCheckedChange={(v) => (remember = v)} aria-describedby="overlay-obs-password-hint" />
    <Label for="overlay-obs-remember" class="text-[12px] font-normal">Remember the password on this PC</Label>
    {#if overlay.obs?.password_saved}<Button type="button" size="sm" variant="ghost" disabled={overlay.obsBusy} onclick={() => void overlay.forgetObsPassword().then(() => (remember = false))}>Forget password</Button>{/if}
  </div>
  <p id="overlay-obs-password-hint" class="text-muted-foreground">
    The password is in OBS under Tools &gt; WebSocket Server Settings &gt; Show Connect Info. Leave it empty if OBS has none. {remember ? 'Kept in this PC\'s secure store once OBS takes it, never in the settings file; Forget password, or switching this off and adding again, removes it.' : 'Used for this one connection only and not kept.'}
  </p>
  {#if overlay.obsResult}<p class={overlay.obsResult.ok ? 'text-success' : 'text-destructive'} role={overlay.obsResult.ok ? 'status' : 'alert'}>{overlay.obsResult.text}</p>{/if}
  {#if !overlayOn}<p class="text-muted-foreground">Stream overlay is off: the source stays empty until you turn it on {where}.</p>{/if}

  <details class="grid gap-1">
    <summary class="cursor-pointer font-medium">Or add it by hand</summary>
    <ol class="grid list-decimal gap-1.5 pl-5">
      <li>In OBS, under <b>Sources</b>, click <b>+</b> and pick <b>Browser</b>. Name it, for example "{view.name}", and click <b>OK</b>.</li>
      <li>
        Leave <b>Local file</b> unticked. Paste this address into <b>URL</b>:
        <span class="mono break-all">{view.url}</span>
        <Button type="button" size="sm" variant="outline" onclick={() => void copy('url', view.url)}>{copied === 'url' ? 'Copied' : 'Copy address'}</Button>
      </li>
      <li>
        Set <b>Width</b> to <span class="mono">{view.cosmetics.w}</span> and <b>Height</b> to <span class="mono">{view.cosmetics.h}</span>.
        <Button type="button" size="sm" variant="outline" onclick={() => void copy('size', `${view.cosmetics.w}x${view.cosmetics.h}`)}>{copied === 'size' ? 'Copied' : 'Copy size'}</Button>
      </li>
      {#if plays}
        <li>Tick <b>Control audio via OBS</b>, so OBS mixes this overlay's alert sounds into your stream. Its level is then in OBS's Audio Mixer.</li>
      {:else}
        <li>Leave <b>Control audio via OBS</b> unticked: this overlay plays no sound.{view.widgets.alerts ? ' Tick it if you turn on "Play alert sounds in the overlay".' : ''}</li>
      {/if}
      <li>Leave <b>Custom CSS</b> as OBS fills it in. The page has a transparent background.</li>
      <li>Recommended: tick <b>Shutdown source when not visible</b> and <b>Refresh browser when scene becomes active</b>. With <b>Use custom frame rate</b>, set 30.</li>
      <li>Set <b>Page permissions</b> to <b>No access to OBS Studio</b>, then click <b>OK</b>.</li>
    </ol>
    <p class="text-muted-foreground">Add to OBS uses OBS's WebSocket server. Turn it on in OBS under Tools &gt; WebSocket Server Settings &gt; Enable WebSocket server; the port and password are there too (Show Connect Info).</p>
  </details>
</section>
