<script lang="ts">
  /**
   * The app's global keys (docs/plans/specs/hotkeys.md): the switch, a row for each action, and the
   * command line for a desktop shortcut or a Stream Deck. On Windows and X11 a row's key is chosen
   * here; on Wayland the desktop holds the keys and its own window changes them.
   */
  import Keyboard from '@lucide/svelte/icons/keyboard';
  import RotateCw from '@lucide/svelte/icons/rotate-cw';
  import * as Card from '@/components/ui/card';
  import { Button } from '@/components/ui/button';
  import SwitchRow from '@/components/common/SwitchRow.svelte';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import type { HotkeyAction } from '@/lib/contract/hotkeys';
  import { HOTKEY_LABELS, hotkeysLine, pressedKey } from '@/lib/hotkeys';
  import { onWindows } from '@/lib/platform';
  import { hotkeys } from '@/lib/stores/hotkeys.svelte';

  let { command, toDesktop = '' }: { command: string; toDesktop?: string } = $props();

  hotkeys.ensure();
  const s = $derived(hotkeys.status);
  const line = $derived(s ? hotkeysLine(s) : null);
  const portal = $derived(s?.route === 'portal');

  /** The row that waits for a key. */
  let picking = $state<HotkeyAction | null>(null);
  let why = $state<string | null>(null);

  function pick(a: HotkeyAction) {
    why = null;
    picking = picking === a ? null : a;
  }
  function onkeydown(e: KeyboardEvent, a: HotkeyAction) {
    if (picking !== a) return;
    // Tab leaves, as from any button.
    if (e.key === 'Tab') return void (picking = null);
    e.preventDefault();
    e.stopPropagation();
    if (e.key === 'Escape') return void (picking = null);
    const p = pressedKey(e);
    why = p.kind === 'bad' ? p.why : null;
    if (p.kind !== 'key') return;
    picking = null;
    void hotkeys.set({ keys: { [a]: p.key } });
  }

  let copied = $state(false);
  let copyFailed = $state(false);
  let copyTimer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => () => clearTimeout(copyTimer));
  async function copyCommand() {
    copyFailed = false;
    try {
      await navigator.clipboard.writeText(command);
    } catch {
      copyFailed = true;
      return;
    }
    copied = true;
    clearTimeout(copyTimer);
    copyTimer = setTimeout(() => (copied = false), 2000);
  }

  const ROW = 'pointer-coarse:min-h-11';
  const uid = $props.id();
</script>

<Card.Root id="hotkeys" aria-labelledby="{uid}-title">
  <Card.Header>
    <Card.Title id="{uid}-title">Global keys</Card.Title>
    <Card.Description>Keys that work while the game is in front. They act on this app only and never press anything in the game.</Card.Description>
  </Card.Header>
  <Card.Content class="grid gap-3 text-[12.5px]">
    {#if s && line}
      {#if s.route}
        <SwitchRow
          id="hotkeys-on"
          label="Use global keys"
          hint={portal ? 'Your desktop asks you to confirm the keys the first time, and keeps them.' : 'Your system gives this app the keys below, and no other key.'}
          checked={s.enabled}
          onchange={(on) => void hotkeys.set({ enabled: on })}
        >
          <div role="status" data-hotkeys-status={s.state}><ToneBadge tone={line.tone} label={line.label} /></div>
        </SwitchRow>
        {#if s.error}
          <div class="flex flex-wrap items-center gap-2" role="alert">
            <p class="text-warning min-w-0 flex-1 basis-64">{s.error}</p>
            <Button size="sm" class={ROW} onclick={() => void hotkeys.set({ enabled: true })}><RotateCw aria-hidden="true" /> Try again</Button>
          </div>
        {/if}
        <ul class="grid gap-3" aria-label="Actions">
          {#each s.rows as r (r.action)}
            {const words = $derived(HOTKEY_LABELS[r.action])}
            {const key = $derived(portal && s.state === 'on' ? r.shown : r.key)}
            <li class="grid gap-1">
              <div class="flex flex-wrap items-center gap-x-3 gap-y-1">
                <div class="min-w-0 flex-1 basis-56">
                  <p class="font-medium">{words.label}</p>
                  <p class="text-muted-foreground">{words.hint}</p>
                </div>
                {#if portal}
                  <kbd class="mono bg-muted/50 rounded-md border px-2 py-1">{key ?? 'No key'}</kbd>
                {:else}
                  <Button
                    size="sm"
                    variant={picking === r.action ? 'default' : 'outline'}
                    class="mono {ROW}"
                    aria-label={picking === r.action ? `Press the new key for ${words.label}. Escape cancels.` : `${words.label}: ${key ?? 'no key'}. Change`}
                    onclick={() => pick(r.action)}
                    onkeydown={(e) => onkeydown(e, r.action)}
                    onblur={() => { if (picking === r.action) picking = null; }}
                  >{picking === r.action ? 'Press a key' : (key ?? 'No key')}</Button>
                  {#if r.key !== null}<Button size="sm" variant="ghost" class={ROW} aria-label="No key for {words.label}" onclick={() => void hotkeys.set({ keys: { [r.action]: '' } })}>Clear</Button>{/if}
                  {#if r.key !== r.default}<Button size="sm" variant="ghost" class={ROW} aria-label="Default key for {words.label}, {r.default}" onclick={() => void hotkeys.set({ keys: { [r.action]: null } })}>Default</Button>{/if}
                {/if}
              </div>
              {#if r.error}<p class="text-warning" role="alert">{r.error}</p>{/if}
            </li>
          {/each}
        </ul>
        {#if why || hotkeys.error}<p class="text-destructive" role="alert">{why ?? hotkeys.error}</p>{/if}
        {#if portal}
          <div class="flex flex-wrap items-center gap-2">
            {#if s.can_configure}<Button size="sm" variant="outline" class={ROW} onclick={() => void hotkeys.configure()}><Keyboard aria-hidden="true" /> Change the keys</Button>{/if}
            <p class="text-muted-foreground min-w-0 flex-1 basis-64">Your desktop holds these keys: change them in its shortcut settings. On KDE: System Settings > Keyboard > Shortcuts > StarOrg Codex.</p>
          </div>
        {/if}
      {:else}
        <p class="text-muted-foreground">This system gives apps no global keys. Bind the command below instead.</p>
      {/if}
    {/if}
    <details class="group" open={!!s && !s.route}>
      <summary class="text-muted-foreground hover:text-foreground focus-visible:ring-ring/60 w-fit cursor-pointer rounded-sm outline-none focus-visible:ring-2 pointer-coarse:min-h-11">A command for a desktop shortcut or a Stream Deck</summary>
      <div class="mt-2 grid gap-2">
        <div class="flex flex-wrap items-center gap-2">
          <code class="mono bg-muted/50 min-w-0 flex-1 basis-64 rounded-md border px-2 py-1.5 select-all [overflow-wrap:anywhere]">{command}</code>
          <Button size="sm" variant="outline" class={ROW} onclick={() => void copyCommand()}>{copied ? 'Copied' : 'Copy'}</Button>
        </div>
        <span class="sr-only" role="status">{copied ? 'Command copied' : ''}</span>
        {#if copyFailed}<p class="text-destructive" role="alert">Could not copy; select the text and copy it yourself.</p>{/if}
        <p class="text-muted-foreground"><span class="mono">show</span> or <span class="mono">hide</span> instead of <span class="mono">toggle</span> does only that. It works while the game runs and the game overlay is on; it never turns the overlay on.</p>
        {#if !onWindows}<p class="text-muted-foreground">On KDE: System Settings > Keyboard > Shortcuts > Add New > Command. {toDesktop}</p>{/if}
      </div>
    </details>
  </Card.Content>
</Card.Root>
