<script lang="ts">
  /**
   * Preferences: a few app settings worth deciding at setup, all existing Settings fields
   * (Network, Appearance). Network switches stay off unless turned on here (docs/privacy.md),
   * except "Download text fixes from patch repositories", which is on by default as in Settings.
   * The Microsoft Store build asks the same update question, worded for the Store (it asks the
   * Microsoft Store through Windows, never GitHub).
   * The theme is previewed at once; nothing is saved until Apply. One short line per switch; the
   * full account of what each request sends is in the Privacy dialog, linked below.
   */
  import Segmented from '@/components/common/Segmented.svelte';
  import SwitchRow from '@/components/common/SwitchRow.svelte';
  import { app } from '@/lib/stores/app.svelte';
  import { updates } from '@/lib/stores/update.svelte';
  import { applyAppearance, defaultAppearance } from '@/lib/theme';
  import { storeManaged } from '@/lib/update';
  import PrivacyDialog from '@/components/shell/PrivacyDialog.svelte';
  import type { Theme } from '@/lib/contract/types';
  import type { Prefs } from './draft.svelte';

  let { prefs }: { prefs: Prefs } = $props();

  const store = $derived(storeManaged(updates.status));
  let privacy = $state(false);
  const themes: { id: Theme; label: string }[] = [
    { id: 'system', label: 'System' },
    { id: 'dark', label: 'Dark' },
    { id: 'light', label: 'Light' },
  ];

  // Live preview of the look (primitive deps); SetupWizard puts the saved look back on leave.
  const theme = $derived(prefs.theme);
  const reduce = $derived(prefs.reduce_effects);
  $effect(() => {
    const base = app.settings?.appearance ?? defaultAppearance();
    applyAppearance({ ...base, theme, reduce_effects: reduce });
  });
</script>

<div class="grid max-w-2xl gap-4">
  <section aria-labelledby="prefs-net" class="grid gap-1">
    <h3 id="prefs-net" class="eyebrow text-muted-foreground">Network</h3>
    {#if store}
      <SwitchRow id="prefs-updates" label="Check for updates automatically" hint="Asks the Microsoft Store, through Windows, at most once a day whether an update is waiting. The Store installs it." checked={prefs.check_updates} onchange={(v) => (prefs.check_updates = v)} />
    {:else}
      <SwitchRow id="prefs-updates" label="Check for updates automatically" hint="Asks github.com at most once a day whether a new version is out." checked={prefs.check_updates} onchange={(v) => (prefs.check_updates = v)} />
    {/if}
    <SwitchRow
      id="prefs-starorg"
      label="Connect StarOrg Tools"
      hint="Sign in to starorg.tools to sync your owned blueprints. Nothing is sent until you sign in."
      checked={prefs.starorg}
      onchange={(v) => (prefs.starorg = v)}
    />
    <SwitchRow
      id="prefs-patch-repos"
      label="Download text fixes from patch repositories"
      hint="Gets new text fixes from github.com. Sends nothing about you or your game."
      checked={prefs.patch_repos ?? true}
      onchange={(v) => (prefs.patch_repos = v)}
    />
    <p class="text-muted-foreground text-[12px]">
      Updates and StarOrg Tools stay off unless you turn them on.
      <button type="button" class="text-primary focus-visible:ring-ring/60 rounded-sm underline-offset-2 outline-none hover:underline focus-visible:ring-2" onclick={() => (privacy = true)}>What each one sends</button>
    </p>
  </section>
  <section aria-labelledby="prefs-look" class="grid gap-2">
    <h3 id="prefs-look" class="eyebrow text-muted-foreground">Appearance</h3>
    <div class="flex flex-wrap items-center gap-3">
      <span class="w-24">Theme</span>
      <Segmented ariaLabel="Theme" options={themes} value={prefs.theme} onchange={(v) => (prefs.theme = v)} />
    </div>
    <SwitchRow
      id="prefs-reduce"
      label="Reduce effects"
      hint="Solid surfaces instead of blur, for a smoother window."
      checked={prefs.reduce_effects}
      onchange={(v) => (prefs.reduce_effects = v)}
    />
  </section>
  <p class="text-muted-foreground text-[12px]">All of these can be changed later in Settings.</p>
</div>
<PrivacyDialog bind:open={privacy} />
