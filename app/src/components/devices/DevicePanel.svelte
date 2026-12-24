<script lang="ts">
  /**
   * One device of one channel on the Devices screen (the screen keys it by both, so an open
   * editor never outlives its device) (devices spec section 12, tasks D14 to D17): its state and
   * what to do about it, the driver's cards, its lights as dots in the descriptor's groups (an
   * unmapped model: one row by address), and for the light picked: its bindings in priority
   * order, Test (white for 2 s), Bind (the picker), Customise (the rule editor) and Remove.
   * Options: the user's name, what the lights show while the game is closed, and whether replays
   * and the test generator may light it. Every dot says its state in words too.
   */
  import { untrack } from 'svelte';
  import * as Card from '@/components/ui/card';
  import { Button } from '@/components/ui/button';
  import { Input } from '@/components/ui/input';
  import { Checkbox } from '@/components/ui/checkbox';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import ConfirmButton from '@/components/common/ConfirmButton.svelte';
  import Choice from './Choice.svelte';
  import DeviceCards from './DeviceCards.svelte';
  import SignalPicker from './SignalPicker.svelte';
  import RuleEditor from './RuleEditor.svelte';
  import LayoutShare from './LayoutShare.svelte';
  import { devicesApi, type BindingInput, type DeviceBinding, type DeviceBindings, type DeviceDetail, type DeviceIdle, type DevicesStatus, type SignalInfo } from '@/lib/contract/devices';
  import type { ChannelRef } from '@/lib/contract/types';
  import { toContractError } from '@/lib/contract/client';
  import {
    acceptFor,
    acceptsTests,
    bindingsOf,
    blinkText,
    canRetry,
    deviceName,
    deviceText,
    dotView,
    IDLE_OPTIONS,
    layoutRows,
    lightsWork,
    NOT_CONFIRMED,
    showText,
    signalName,
    skipText,
    stateChip,
    TEXT,
    whenText,
  } from '@/lib/devices';
  import { cn } from '@/lib/utils';

  let {
    channel,
    device,
    status,
    signals,
    rev,
    onchanged,
  }: { channel: ChannelRef; device: string; status: DevicesStatus; signals: SignalInfo[]; rev: number; onchanged: () => void } = $props();

  let detail = $state<DeviceDetail | null>(null);
  let bindings = $state<DeviceBindings | null>(null);
  let error = $state<string | null>(null);
  let busy = $state(false);
  let picked = $state<string | null>(null);
  let pickerOpen = $state(false);
  let editorOpen = $state(false);
  let editing = $state<DeviceBinding | null>(null);
  let label = $state('');
  let idle = $state<DeviceIdle>('release');
  let tests = $state(false);

  const key = $derived(`${channel.install}/${channel.channel}|${device}|${rev}`);
  let seq = 0;

  async function load(k: string) {
    const mine = ++seq;
    try {
      const [d, b] = await Promise.all([devicesApi.outputs(channel, device), devicesApi.bindings(channel, device)]);
      if (mine !== seq || k !== key) return;
      detail = d;
      bindings = b;
      error = null;
    } catch (e) {
      if (mine === seq) error = toContractError(e).message;
    }
  }

  // Read again when the device, the channel or the list's revision changes (a primitive key).
  $effect(() => {
    const k = key;
    untrack(() => void load(k));
  });

  // The options form starts from what is saved, when another device opens.
  const optionsKey = $derived(detail ? `${detail.device.id}|${detail.options.label ?? ''}|${detail.options.idle}|${detail.options.accept.join(',')}` : '');
  $effect(() => {
    if (!optionsKey) return;
    untrack(() => {
      if (!detail) return;
      label = detail.options.label ?? '';
      idle = detail.options.idle;
      tests = acceptsTests(detail.options.accept);
    });
  });

  const rows = $derived(detail ? layoutRows(detail) : []);
  const works = $derived(!!detail && lightsWork(detail.device));
  const chip = $derived(detail ? stateChip(detail.device) : null);
  // A light under Test shows white for 2 s: read again when that ends.
  const anyTesting = $derived(!!detail?.outputs.some((o) => o.testing));
  $effect(() => {
    if (!anyTesting) return;
    const t = setTimeout(() => void load(key), 2100);
    return () => clearTimeout(t);
  });
  const output = $derived(detail && picked ? (detail.outputs.find((o) => o.id === picked) ?? null) : null);
  const onOutput = $derived(bindings && picked ? bindingsOf(bindings.bindings, picked) : []);
  const readOnly = $derived(!!detail?.read_only || !!bindings?.read_only);
  // A connected device with no lights (a model not supported yet) has nothing to click.
  const text = $derived(detail ? (detail.device.state === 'connected' && !detail.outputs.length ? null : deviceText(detail.device, status, detail.linux_rule)) : null);
  const sigOf = (id: string) => signals.find((s) => s.id === id);

  async function run(what: string, f: () => Promise<unknown>) {
    busy = true;
    error = null;
    try {
      await f();
      onchanged();
      await load(key);
    } catch (e) {
      error = `${what}: ${toContractError(e).message}`;
    } finally {
      busy = false;
    }
  }

  const bind = (signal: string) =>
    run('Could not bind the light', async () => {
      if (!picked) return;
      bindings = await devicesApi.save(channel, device, { output: picked, signal });
      pickerOpen = false;
    });

  const saveEdited = (input: BindingInput) =>
    run('Could not save the rules', async () => {
      if (!editing) return;
      bindings = await devicesApi.save(channel, device, input, editing);
      editorOpen = false;
    });

  const remove = (b: DeviceBinding) => run('Could not remove the binding', () => devicesApi.remove(channel, device, b));
  const test = () => run('Could not test the light', async () => (picked ? devicesApi.test(device, picked) : null));
  const retry = () => run('Could not try again', () => devicesApi.retry(channel, device));
  const forget = () => run('Could not forget the device', () => devicesApi.forget(channel, device));
  const saveOptions = () =>
    run('Could not save the options', async () => {
      detail = await devicesApi.options(channel, device, { label: label.trim() || null, idle, accept: acceptFor(tests) });
    });

  function customise(b: DeviceBinding) {
    editing = b;
    editorOpen = true;
  }
</script>

{#if detail && chip}
  <section class="grid gap-4" aria-labelledby="device-title">
    <header class="grid gap-1">
      <div class="flex flex-wrap items-center gap-2">
        <h2 id="device-title" class="text-[17px] font-semibold">{deviceName(detail.device)}</h2>
        <ToneBadge tone={chip.tone} label={chip.label} />
        {#if detail.device.model && detail.device.label}<span class="text-muted-foreground text-[12px]">{detail.device.model}</span>{/if}
      </div>
      {#if text}<p class="text-[13px]" role="status">{text}</p>{/if}
      <div class="flex flex-wrap gap-2">
        {#if canRetry(detail.device)}<Button size="sm" variant="outline" class="min-h-11" disabled={busy} onclick={() => void retry()}>Try again</Button>{/if}
        {#if detail.device.state === 'disconnected' && detail.device.remembered && !readOnly}
          <ConfirmButton size="sm" class="min-h-11" confirmLabel="Forget it and its lights?" onconfirm={() => void forget()}>Forget this device</ConfirmButton>
        {/if}
      </div>
    </header>

    <DeviceCards {detail} onchanged={() => (onchanged(), void load(key))} />

    {#if rows.length}
      <Card.Root>
        <Card.Header>
          <Card.Title class="text-[15px]">Lights</Card.Title>
          <Card.Description>{detail.mapped ? 'Pick a light to choose what it shows.' : works ? TEXT.unmapped : TEXT.unmappedNoLights}</Card.Description>
        </Card.Header>
        <Card.Content class="grid gap-3">
          {#each rows as r, i (i)}
            <div class="grid gap-1">
              <h3 class="text-muted-foreground text-[11px] font-semibold tracking-wide uppercase">{r.name}</h3>
              <ul class="flex flex-wrap gap-2" aria-label={r.name}>
                {#each r.outputs as o (o.id)}
                  <li>
                    <button
                      type="button"
                      class={cn(
                        'hover:bg-accent/60 focus-visible:ring-ring/60 relative grid min-h-11 min-w-16 justify-items-center gap-1 rounded-md border px-2 py-1.5 outline-none focus-visible:ring-2',
                        picked === o.id && 'border-primary bg-accent/40',
                      )}
                      aria-pressed={picked === o.id}
                      aria-label="{o.label}: {dotView(o.shown, o.testing).text}{o.bindings ? `, ${o.bindings} binding${o.bindings === 1 ? '' : 's'}` : ', not bound'}"
                      onclick={() => (picked = o.id)}
                    >
                      <span
                        class={cn('block size-6 rounded-full border-2', dotView(o.shown, o.testing).fill === null && 'border-dashed')}
                        style={dotView(o.shown, o.testing).fill ? `background:${dotView(o.shown, o.testing).fill}` : undefined}
                        aria-hidden="true"
                      ></span>
                      <span class="text-[11px]">{o.label}</span>
                      {#if o.bindings > 1}<span class="bg-primary text-primary-foreground absolute -top-1.5 -right-1.5 rounded-full px-1.5 text-[10px]" aria-hidden="true">{o.bindings}</span>{/if}
                    </button>
                  </li>
                {/each}
              </ul>
            </div>
          {/each}
        </Card.Content>
      </Card.Root>
    {/if}

    {#if output}
      <Card.Root>
        <Card.Header>
          <Card.Title class="text-[15px]">{output.label}</Card.Title>
          <Card.Description>{dotView(output.shown, output.testing).text}. {onOutput.length > 1 ? 'The first binding that has something to say decides.' : ''}</Card.Description>
        </Card.Header>
        <Card.Content class="grid gap-3">
          <div class="flex flex-wrap gap-2">
            <Button size="sm" class="min-h-11" disabled={busy || readOnly || !output.bindable} onclick={() => (pickerOpen = true)}>Bind a signal</Button>
            <Button size="sm" variant="outline" class="min-h-11" disabled={busy || !works || detail.device.state !== 'connected' || output.kind === 'image' || output.kind === 'haptic'} onclick={() => void test()}>Test</Button>
          </div>
          {#if !output.bindable}<p class="text-muted-foreground text-[12px]">This output cannot be bound from this screen yet.</p>{/if}
          {#if onOutput.length}
            <ol class="grid gap-2" aria-label="Bindings of {output.label}, first decides">
              {#each onOutput as b (b.index)}
                <li class="grid gap-1.5 rounded-md border px-3 py-2">
                  <div class="flex flex-wrap items-center gap-2">
                    <span class="font-medium">{signalName(b.signal)}</span>
                    <span class="mono text-muted-foreground text-[11px]">{b.signal}</span>
                    {#if !b.verified}<span class="text-warning rounded border px-1.5 text-[11px]">{NOT_CONFIRMED}</span>{/if}
                    {#if !b.enabled}<span class="text-muted-foreground rounded border px-1.5 text-[11px]">Off</span>{/if}
                    <span class="text-muted-foreground ml-auto text-[11px]">Priority {b.effective_priority}{b.priority === null ? ' (default)' : ''}</span>
                  </div>
                  {#if b.skipped}<p class="text-warning text-[12px]">{skipText(b.skipped)}</p>{/if}
                  <ul class="grid gap-0.5 text-[12px]">
                    {#if b.rules}
                      {#each b.rules as r, i (i)}
                        <li class="flex items-center gap-2">
                          <span class="inline-block size-3 rounded-full border" style={r.shown && r.shown !== '#000000' ? `background:${r.shown}` : undefined} aria-hidden="true"></span>
                          {whenText(r.when)}: {showText(r.show)}{r.blink !== 'none' ? `, ${blinkText(r.blink).toLowerCase()}` : ''}
                        </li>
                      {/each}
                    {:else}
                      {#each b.defaults as d, i (i)}
                        <li class="flex items-center gap-2">
                          <span class="inline-block size-3 rounded-full border" style={d.shown ? `background:${d.shown}` : undefined} aria-hidden="true"></span>
                          {d.text}
                        </li>
                      {/each}
                    {/if}
                  </ul>
                  <div class="flex flex-wrap gap-2">
                    <Button size="sm" variant="outline" class="min-h-11" disabled={busy || readOnly || !!b.skipped} onclick={() => customise(b)}>Customise</Button>
                    <Button size="sm" variant="outline" class="min-h-11" disabled={busy || readOnly} onclick={() => void remove(b)}>Remove</Button>
                  </div>
                </li>
              {/each}
            </ol>
          {:else}
            <p class="text-muted-foreground text-[12px]">Not bound: the device shows its own colour here.</p>
          {/if}
        </Card.Content>
      </Card.Root>
    {/if}

    {#if !readOnly}
      <Card.Root>
        <Card.Header>
          <Card.Title class="text-[15px]">Options for this device</Card.Title>
        </Card.Header>
        <Card.Content class="grid gap-3">
          <label class="grid max-w-sm gap-1 text-[12px]">
            <span>Your name for it</span>
            <Input class="min-h-11" bind:value={label} maxlength={64} placeholder={detail.device.model ?? ''} />
          </label>
          <div class="grid gap-1 text-[12px]">
            <span>While the game is closed, the bound lights show</span>
            <Choice options={IDLE_OPTIONS} value={idle} ariaLabel="While the game is closed, the bound lights show" onchange={(v) => (idle = v)} />
          </div>
          <label class="flex min-h-11 items-center gap-2.5 text-[13px]">
            <Checkbox bind:checked={tests} />
            <span>Also follow replays and the test generator</span>
          </label>
          <Button size="sm" class="min-h-11 justify-self-start" disabled={busy} onclick={() => void saveOptions()}>Save options</Button>
        </Card.Content>
      </Card.Root>
    {/if}
    {#if detail.outputs.length || bindings?.bindings.length}
      <LayoutShare {channel} {device} {readOnly} onchanged={() => (onchanged(), void load(key))} />
    {/if}
    {#if error}<p class="text-destructive text-[12px]" role="alert">{error}</p>{/if}
  </section>

  <SignalPicker bind:open={pickerOpen} {signals} light={output?.label ?? 'this light'} {busy} onpick={(id) => void bind(id)} />
  <RuleEditor bind:open={editorOpen} binding={editing} {output} signal={editing ? sigOf(editing.signal) : undefined} {busy} onsave={(i) => void saveEdited(i)} />
{:else if error}
  <p class="text-destructive text-[12px]" role="alert">{error}</p>
{/if}
