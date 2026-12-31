<script lang="ts">
  /** Live telemetry: what it reads, the one line it needs in the game's USER.cfg (shown, with its file), the channel, and whether buttons may act in the game. */
  import RefreshCw from '@lucide/svelte/icons/refresh-cw';
  import { Button } from '@/components/ui/button';
  import PathText from '@/components/common/PathText.svelte';
  import SelectField from '@/components/common/SelectField.svelte';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import type { Draft } from './draft.svelte';
  import { NO_TELEMETRY_CHANNEL, teleMode, teleOffered, teleTarget, telKey, type Facts } from './features';
  import RadioCard from './RadioCard.svelte';

  let { draft, facts, onlook, looking }: { draft: Draft; facts: Facts; /** Look for the game again. */ onlook: () => void; looking: boolean } = $props();

  const offered = $derived(teleOffered(draft, facts));
  const target = $derived(teleTarget(draft, facts));
  const several = $derived(new Set(offered.map((c) => c.install)).size > 1);
  const options = $derived(offered.map((c) => ({ id: telKey(c), label: several ? `${c.channel} (${c.user_cfg.replace(/[\\/][^\\/]*$/, '')})` : c.channel })));
  const mode = $derived(teleMode(draft, facts));
  const MODES = [
    { id: 'metrics', label: 'Metrics', hint: 'Read only: health, ship, fuel and shields while you play.' },
    { id: 'actions', label: 'Metrics + actions', hint: 'Also buttons that press game inputs for you (lights, landing gear, shields…), only those the game itself lists.' },
  ] as const;
</script>

<div class="grid max-w-3xl gap-4">
  <p>It reads your ship, health, shields and fuel from the game on this PC (127.0.0.1). Nothing leaves this PC unless you share it, for example with a phone or tablet you pair.</p>
  {#if !facts.tele}
    <p class="text-muted-foreground" role="status">Reading your channels…</p>
  {:else if !target}
    <div class="bg-muted/20 grid justify-items-start gap-2 rounded-lg border border-dashed p-4">
      <p class="font-medium">{NO_TELEMETRY_CHANNEL}</p>
      <Button variant="outline" size="sm" onclick={onlook} disabled={looking}><RefreshCw class={looking ? 'animate-spin' : ''} aria-hidden="true" /> Look again</Button>
    </div>
  {:else}
    {#if options.length > 1}
      <div class="flex flex-wrap items-center gap-x-3 gap-y-1.5">
        <label for="tele-channel" class="font-medium">Channel</label>
        <SelectField id="tele-channel" ariaLabel="Channel for Live telemetry" {options} value={telKey(target)} onchange={(v) => (draft.telemetry.channel = v)} />
      </div>
    {/if}
    <section class="bg-card/80 grid gap-2 rounded-lg border p-3" aria-labelledby="tele-line">
      <h3 id="tele-line" class="font-semibold">One line in USER.cfg</h3>
      <p class="text-muted-foreground">The game only answers when one line is in its USER.cfg. Setup adds it to {target.channel} and takes it out again when you turn Live telemetry off. Other lines stay as they are.</p>
      <code class="bg-background mono block overflow-x-auto rounded-md border px-2 py-1.5 text-[12px] break-all whitespace-pre-wrap">{target.line.line}</code>
      <div class="flex flex-wrap items-center gap-x-3 gap-y-1">
        {#if target.line.state === 'set'}<ToneBadge tone="success" label="In USER.cfg" />
        {:else if target.line.state === 'other'}<p class="text-warning">USER.cfg has another value for this line. Setup leaves it; you decide in Settings &gt; Add-ons &gt; Live telemetry.</p>
        {:else}<ToneBadge tone="info" label="Will be added" />{/if}
        <span class="min-w-0 text-[12px]"><PathText path={target.user_cfg} /></span>
      </div>
      <p class="text-muted-foreground text-[12.5px]">If the game is running, restart it afterwards: it reads USER.cfg at start.</p>
    </section>
    <fieldset class="grid gap-2">
      <legend class="mb-2 font-semibold">What it may do</legend>
      <div class="grid gap-2 sm:grid-cols-2">
        {#each MODES as m (m.id)}
          <RadioCard name="tele-mode" value={m.id} group={mode} onselect={(v) => (draft.telemetry.mode = v === 'actions' ? 'actions' : 'metrics')}>
            <span class="pr-6 font-medium">{m.label}</span>
            <span class="text-muted-foreground text-[12.5px]">{m.hint}</span>
          </RadioCard>
        {/each}
      </div>
    </fieldset>
  {/if}
</div>
