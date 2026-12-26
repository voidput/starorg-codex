<script lang="ts">
  /**
   * The consent step (spec 9.4 step 2): nothing writes into a channel that is not ticked here.
   * Plain words first; the file names are behind "Technical details", the user.cfg line only in
   * Developer mode. The language question is two radio cards.
   */
  import Languages from '@lucide/svelte/icons/languages';
  import ShieldAlert from '@lucide/svelte/icons/shield-alert';
  import { foreignBefore, foreignOf } from '@/lib/foreign';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import { Checkbox } from '@/components/ui/checkbox';
  import * as Alert from '@/components/ui/alert';
  import ApplyStatusPill from '@/components/shell/ApplyStatusPill.svelte';
  import type { InstallSummary } from '@/lib/contract/types';
  import type { Draft } from './draft.svelte';
  import RadioCard from './RadioCard.svelte';
  import { buildLabel } from '@/lib/format';
  import { app } from '@/lib/stores/app.svelte';
  import { cn } from '@/lib/utils';

  let { install, draft }: { install: InstallSummary; draft: Draft } = $props();
  // Settings > Look > "Show internal names" (ids, class names, paths, raw codes).
  const internal = $derived(app.internalNames);
  // One name column, wide enough for TECH-PREVIEW without wrapping.
  const nameW = $derived(install.channels.some((c) => c.channel.length > 7) ? 'w-32' : 'w-20');
  /** "german_(germany)" -> "german (germany)". */
  const langName = (v: string | null | undefined) => (v ? v.replace(/_/g, ' ') : 'not English');
</script>

<div class="text-muted-foreground grid gap-1">
  <p>StarOrg Codex changes the game text only in the channels you tick. Channels you leave unticked are never touched.</p>
  <details class="text-[12px]">
    <summary class="w-fit cursor-pointer select-none">Technical details</summary>
    <p class="mt-1">
      Setting up a channel lets StarOrg Codex write <span class="mono">Data/Localization/english/global.ini</span> there and, only when needed, one line in
      <span class="mono">user.cfg</span>. Launch hooks and the command line never touch a channel you do not tick here.
    </p>
  </details>
</div>

<fieldset class="grid gap-2">
  <legend class="eyebrow text-muted-foreground mb-1">Channels in this install</legend>
  {#each install.channels as c (c.channel)}
    {@const choice = draft.channels[c.channel]!}
    {@const id = `ch-${c.channel}`}
    {@const f = foreignOf(c)}
    <div class={cn('bg-card/80 grid gap-2 rounded-lg border p-3', choice.consent && 'border-primary/60')}>
      <div class="flex flex-wrap items-center gap-3">
        <Checkbox {id} checked={choice.consent} disabled={!!c.build_error} onCheckedChange={(v) => (choice.consent = v === true)} aria-describedby="{id}-desc" />
        <label for={id} class={cn('shrink-0 cursor-pointer font-semibold whitespace-nowrap', nameW)}>{c.channel}</label>
        <span id="{id}-desc" class="mono text-muted-foreground flex-1" title={c.build_error ? undefined : `${c.build.branch ?? ''} · ${c.build.version ?? ''}`}>
          {c.build_error ? (internal ? `No build info: ${c.build_error}` : 'The game version could not be read') : buildLabel(c.build)}
        </span>
        {#if c.language === 'other'}
          <span class="text-warning flex items-center gap-1 text-[12px]"><Languages class="size-3.5" aria-hidden="true" /> Language: {langName(c.language_value)}</span>
        {/if}
        <ApplyStatusPill channel={c} />
      </div>
      {#if c.build_error && !internal}
        <details class="text-muted-foreground text-[12px]">
          <summary class="w-fit cursor-pointer select-none">Technical details</summary>
          <p class="mono mt-1 break-words">{c.build_error}</p>
        </details>
      {/if}
      {#if f}
        {@const t = foreignBefore(f)}
        <Alert.Root variant={choice.consent ? 'warning' : 'default'}>
          <ShieldAlert aria-hidden="true" />
          <Alert.Title>{t.title}</Alert.Title>
          <Alert.Description>
            <p>{t.body}</p>
            <p>{t.stop}</p>
          </Alert.Description>
        </Alert.Root>
      {/if}
      {#if choice.consent && c.language === 'other'}
        <fieldset class="border-warning/40 bg-warning/10 grid gap-1.5 rounded-md border p-3">
          <legend class="flex items-center gap-1.5 px-1 font-semibold"><Languages class="text-warning size-4" aria-hidden="true" /> {c.channel} is set to another language</legend>
          <p class="text-muted-foreground">
            The game is set to {langName(c.language_value)}. StarOrg Codex writes English text, which only shows when the game language is English.
            {#if internal}<span class="mono">user.cfg: g_language = {c.language_value}</span>{/if}
          </p>
          <div class="grid gap-2 sm:grid-cols-2">
            <RadioCard name="lang-{c.channel}" value="switch" group={choice.switch_language === true ? 'switch' : null} onselect={() => (choice.switch_language = true)}>
              <span class="pr-6 font-medium">Switch {c.channel} to English</span>
              <span class="text-muted-foreground text-[12px]">The game shows English text, with StarOrg's changes.</span>
            </RadioCard>
            <RadioCard name="lang-{c.channel}" value="skip" group={null} onselect={() => { choice.consent = false; choice.switch_language = null; }}>
              <span class="pr-6 font-medium">Keep the language and skip {c.channel}</span>
              <span class="text-muted-foreground text-[12px]">Nothing changes in {c.channel}.</span>
            </RadioCard>
          </div>
          {#if choice.switch_language === null}
            <p class="text-warning flex items-center gap-1.5 text-[12px]"><TriangleAlert class="size-3.5" aria-hidden="true" /> Choose one to continue.</p>
          {/if}
        </fieldset>
      {/if}
    </div>
  {/each}
</fieldset>
