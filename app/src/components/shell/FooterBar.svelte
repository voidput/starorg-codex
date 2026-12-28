<script lang="ts">
  /**
   * Footer bar (spec 9.3): 24 px mono — build, Data.p4k date, cache state, running job, Support, Coffee, Patreon, Privacy, About.
   * Narrow window: the Data.p4k date and cache state are dropped (Home has them), the links keep
   * their icon (the name stays for screen readers and as the tooltip). A running job shows at
   * every width; with none running it names the channels whose Apply waits for the game to close
   * ("Apply when game closes"), else the spot stays empty.
   */
  import { app } from '@/lib/stores/app.svelte';
  import { fmtDate, statusView } from '@/lib/format';
  import ShieldCheck from '@lucide/svelte/icons/shield-check';
  import Info from '@lucide/svelte/icons/info';
  import LifeBuoy from '@lucide/svelte/icons/life-buoy';
  import Coffee from '@lucide/svelte/icons/coffee';
  import Heart from '@lucide/svelte/icons/heart';
  import { LINKS, openLink } from '@/lib/links';
  import PrivacyDialog from './PrivacyDialog.svelte';
  import AboutDialog from './AboutDialog.svelte';

  let privacy = $state(false);
  let about = $state(false);

  const ch = $derived(app.channel);
  const view = $derived(ch ? statusView(ch.status, ch.set_up) : { label: '', tone: 'muted', hint: '' });
  const cache = $derived(ch ? `Game data: ${{ fresh: 'ready', missing: 'not read', stale: 'out of date' }[ch.cache]}` : '');
</script>

<footer class="bg-sidebar text-muted-foreground statusbar mono flex h-6 shrink-0 items-center gap-4 overflow-hidden border-t px-3 text-[11px] whitespace-nowrap max-md:gap-3">
  {#if ch}
    <!-- UI redesign mock: the state of the channel in one sentence, first. -->
    <span class="status-lead min-w-0 truncate" data-tone={view.tone}><span class="status-dot" aria-hidden="true"></span>{ch.channel}: {view.hint}</span>
    <span class="max-lg:hidden min-w-0 truncate" title={`${ch.channel} ${ch.build.version ?? 'unknown build'}`}>{ch.channel} {ch.build.version ?? 'unknown build'}</span>
    <span class="max-lg:hidden">Data.p4k {fmtDate(ch.p4k_time)}</span>
    <span class="max-md:hidden">{cache}</span>
  {:else}
    <span>{app.overview ? `v${app.overview.app_version}` : 'StarOrg Codex'}</span>
  {/if}
  <span class="flex-1"></span>
  <span role="status" aria-live="polite" class="min-w-0 truncate">
    {#if app.job}{app.job.label} ({app.job.step}/{app.job.steps}){:else if app.queuedKeys.length}Apply queued: {app.queuedKeys.map((k) => k.slice(k.indexOf('/') + 1)).join(', ')} (when the game closes){/if}
  </span>
  <button
    type="button"
    class="hover:text-foreground focus-visible:ring-ring/60 flex items-center gap-1 rounded-sm outline-none focus-visible:ring-2"
    title={LINKS.support.title}
    onclick={() => openLink('support')}
  >
    <LifeBuoy class="size-3" aria-hidden="true" /> <span class="max-md:sr-only">{LINKS.support.short}</span>
  </button>
  <button
    type="button"
    class="hover:text-foreground focus-visible:ring-ring/60 flex items-center gap-1 rounded-sm outline-none focus-visible:ring-2"
    title={LINKS.donate.title}
    aria-label={LINKS.donate.label}
    onclick={() => openLink('donate')}
  >
    <Coffee class="size-3" aria-hidden="true" /> <span class="max-md:sr-only">{LINKS.donate.short}</span>
  </button>
  <button
    type="button"
    class="hover:text-foreground focus-visible:ring-ring/60 flex items-center gap-1 rounded-sm outline-none focus-visible:ring-2"
    title={LINKS.patreon.title}
    aria-label={LINKS.patreon.label}
    onclick={() => openLink('patreon')}
  >
    <Heart class="size-3" aria-hidden="true" /> <span class="max-md:sr-only">{LINKS.patreon.short}</span>
  </button>
  <button
    type="button"
    class="hover:text-foreground focus-visible:ring-ring/60 flex items-center gap-1 rounded-sm outline-none focus-visible:ring-2"
    title="Privacy"
    onclick={() => (privacy = true)}
  >
    <ShieldCheck class="size-3" aria-hidden="true" /> <span class="max-md:sr-only">Privacy</span>
  </button>
  <button
    type="button"
    class="hover:text-foreground focus-visible:ring-ring/60 flex items-center gap-1 rounded-sm outline-none focus-visible:ring-2"
    title="About"
    onclick={() => (about = true)}
  >
    <Info class="size-3" aria-hidden="true" /> <span class="max-md:sr-only">About</span>
  </button>
</footer>
<PrivacyDialog bind:open={privacy} />
<AboutDialog bind:open={about} />
