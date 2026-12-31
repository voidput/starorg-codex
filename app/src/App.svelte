<script lang="ts">
  import { jumpToSection } from '@/lib/scroll';
  import { categoryOfSection } from '@/lib/settings';
  import { revealSetting, settingsNav } from '@/lib/settingsNav.svelte';
  /**
   * App frame (spec 9.3): sidebar, header with channel switcher / status / Apply, footer bar,
   * toasts, command palette (Ctrl/Cmd+K), Alt+0..9 screen shortcuts, Ctrl+= / Ctrl+- / Ctrl+0
   * interface size, skip link. The setup wizard
   * takes the full window on first run.
   */
  import { type Component, onMount, tick, untrack } from 'svelte';
  import * as Tooltip from '@/components/ui/tooltip';
  import Sidebar from '@/components/shell/Sidebar.svelte';
  import TopBar from '@/components/shell/TopBar.svelte';
  import FlowStrip from '@/components/shell/FlowStrip.svelte';
  import { flow } from '@/lib/designer/flow.svelte';
  import AppHeader from '@/components/shell/AppHeader.svelte';
  import FooterBar from '@/components/shell/FooterBar.svelte';
  import Toaster from '@/components/shell/Toaster.svelte';
  import CommandPalette from '@/components/shell/CommandPalette.svelte';
  import HomeScreen from '@/components/screens/HomeScreen.svelte';
  import SettingsScreen from '@/components/screens/SettingsScreen.svelte';
  import EnhancementsScreen from '@/components/screens/EnhancementsScreen.svelte';
  import StringsScreen from '@/components/screens/StringsScreen.svelte';
  import PatchesScreen from '@/components/screens/PatchesScreen.svelte';
  import BlueprintsScreen from '@/components/screens/BlueprintsScreen.svelte';
  import ShipsScreen from '@/components/screens/ShipsScreen.svelte';
  import BackupsHub from '@/components/screens/BackupsHub.svelte';
  import SettingsRestoreDialog from '@/components/backups/SettingsRestoreDialog.svelte';
  import ActivityScreen from '@/components/screens/ActivityScreen.svelte';
  import ShopsScreen from '@/components/screens/ShopsScreen.svelte';
  import CommoditiesScreen from '@/components/screens/CommoditiesScreen.svelte';
  import LootScreen from '@/components/screens/LootScreen.svelte';
  import WikeloScreen from '@/components/screens/WikeloScreen.svelte';
  import TimersScreen from '@/components/screens/TimersScreen.svelte';
  import SetupWizard from '@/components/wizard/SetupWizard.svelte';
  import UnsavedDialog from '@/components/common/UnsavedDialog.svelte';
  import SwitchAskDialog from '@/components/shell/SwitchAskDialog.svelte';
  import PluginLinkDialog from '@/components/settings/plugins/PluginLinkDialog.svelte';
  import { pluginLinksApi } from '@/lib/contract/pluginlinks';
  import { watchPluginLinks } from '@/lib/pluginLinks';
  import { pluginLink } from '@/lib/stores/pluginLink.svelte';
  import ReplaceDialog from '@/components/common/ReplaceDialog.svelte';
  import RelayJoinDialog from '@/components/settings/RelayJoinDialog.svelte';
  import RelayWizard from '@/components/settings/RelayWizard.svelte';
  import RelayStartDialog from '@/components/settings/RelayStartDialog.svelte';
  import RelaySlotDialogs from '@/components/telemetry/RelaySlotDialogs.svelte';
  import RelaySlotNotice from '@/components/telemetry/RelaySlotNotice.svelte';
  import FullEmpty from '@/components/common/FullEmpty.svelte';
  import { Button } from '@/components/ui/button';
  import Wand from '@lucide/svelte/icons/wand-sparkles';
  import { findNav, flatItems, groupOf, sidebarGroups, isCockpitScreen, isShareScreen, isCommoditiesScreen, isDevScreen, isTelemetryScreen, navItems, type NavOff, type ScreenId } from '@/lib/nav';
  import ExplorerScreen from '@/components/screens/ExplorerScreen.svelte';
  import DatasetsScreen from '@/components/screens/DatasetsScreen.svelte';
  import DiffScreen from '@/components/screens/DiffScreen.svelte';
  import FilesScreen from '@/components/screens/FilesScreen.svelte';
  import TelemetryScreen from '@/components/screens/TelemetryScreen.svelte';
  import SharingScreen from '@/components/screens/SharingScreen.svelte';
  import DevicesScreen from '@/components/screens/DevicesScreen.svelte';
  import JoysticksScreen from '@/components/screens/JoysticksScreen.svelte';
  import NavScreen from '@/components/screens/NavScreen.svelte';
  import TradeLogScreen from '@/components/screens/TradeLogScreen.svelte';
  import DesignerScreen from '@/components/screens/DesignerScreen.svelte';
  import CockpitViewScreen from '@/components/screens/CockpitViewScreen.svelte';
  import { telemetry } from '@/lib/stores/telemetry.svelte';
  import { telemetryAlerts } from '@/lib/stores/telemetryAlerts.svelte';
  import '@/lib/stores/contractMap.svelte';
  import { onSwitchAsk } from '@/lib/stores/appSwitches.svelte';
  import { switchAsks } from '@/lib/stores/switchAsk.svelte';
  import '@/lib/stores/logbook.svelte';
  import { app } from '@/lib/stores/app.svelte';
  import { keepFocus } from '@/lib/focusKeeper';
  import { whatsNew } from '@/lib/stores/whatsNew.svelte';
  import { setupOffer } from '@/lib/stores/setupOffer.svelte';
  import { patchReposAtStart } from '@/lib/patchReposNotice';
  import UpdateBanner from '@/components/shell/UpdateBanner.svelte';
  import { updates } from '@/lib/stores/update.svelte';
  import { relay } from '@/lib/stores/relay.svelte';
  import { seeTeam } from '@/lib/designer/team';
  import { team } from '@/lib/stores/team.svelte';
  import { pluginPackages } from '@/lib/stores/pluginPackages.svelte';
  import { relaySlot } from '@/lib/stores/relaySlot.svelte';
  import { share } from '@/lib/stores/shareState.svelte';
  import { gameOverlay } from '@/lib/stores/gameOverlay.svelte';
  import { hotkeys } from '@/lib/stores/hotkeys.svelte';
  import GameOverlayScreen from '@/components/screens/GameOverlayScreen.svelte';
  import SharePage from '@/components/screens/SharePage.svelte';
  import { drafts } from '@/lib/stores/designDrafts.svelte';
  import CockpitsScreen from '@/components/screens/CockpitsScreen.svelte';
  import { plugins } from '@/lib/stores/plugins.svelte';
  import { TEXT as DAYLIGHT } from '@/lib/daylight';
  import { TEXT as TRADES } from '@/lib/tradelog';
  import { JOYSTICKS_PLUGIN, NAV_PLUGIN, TRADE_LOG_PLUGIN, VIRPIL_PLUGIN } from '@/lib/plugins';
  import PluginOff from '@/components/common/PluginOff.svelte';
  import TelemetryOff from '@/components/telemetry/TelemetryOff.svelte';
  import { refinery } from '@/lib/stores/refinery.svelte';
  import { zoomKey, zoomTarget } from '@/lib/uiscale';
  import { useMakerTheme } from '@/lib/makerThemeApply.svelte';
  import { useDisplayAutoOpen } from '@/lib/stores/displayAutoOpen.svelte';
  import { api } from '@/lib/contract/client';
  import { openApi } from '@/lib/contract/open';
  import { watchFleetLinks } from '@/lib/fleetlink';
  import { watchOpenLinks } from '@/lib/openlink';
  import FleetLinkWaiting from '@/components/ships/FleetLinkWaiting.svelte';

  // Appearance > Ship maker on Auto: the accent and cockpit frames follow the ship's maker.
  useMakerTheme();

  const params = new URLSearchParams(window.location.search);
  let palette = $state(false);
  let main = $state<HTMLElement | null>(null);
  const devOn = $derived(!!app.settings?.advanced.developer_mode);
  /** Null until Live telemetry's state is read: nothing of it is drawn before. */
  const telemetryOn = $derived(telemetry.status ? telemetry.enabled : null);
  const devicesPhase = $derived(plugins.phase(VIRPIL_PLUGIN));
  const joysticksPhase = $derived(plugins.phase(JOYSTICKS_PLUGIN));
  const navPhase = $derived(plugins.phase(NAV_PLUGIN));
  const tradesPhase = $derived(plugins.phase(TRADE_LOG_PLUGIN));
  const parts = $derived({ devices: devicesPhase === 'on', joysticks: joysticksPhase === 'on', nav: navPhase === 'on', trades: tradesPhase === 'on', without: share.without });
  /** Off, or not read yet: the sidebar says neither of the other. */
  const navOff = $derived<NavOff>({
    off: [...share.off, ...(gameOverlay.status && !gameOverlay.on ? (['game-overlay'] as const) : [])],
    unread: [...share.unread, ...(gameOverlay.status ? [] : (['game-overlay'] as const))],
  });
  /**
   * With Developer mode off the Dev screens are not rendered; their routes fall back to Home. A
   * page of the live data while Live telemetry is off says so instead (TelemetryOff.svelte); the Designer
   * works without it.
   */
  const screen = $derived<ScreenId>(isDevScreen(app.screen) && !devOn ? 'home' : app.screen);
  // UI redesign mock: the top bar lists the groups; the sidebar the pages of the open one.
  const topGroups = $derived(sidebarGroups(devOn, telemetryOn, parts, navOff, screen));
  const groupPages = $derived(flatItems(topGroups.filter((g) => g.items.some((i) => i.id === (screen === 'tele-view' ? 'tele-screens' : screen) || i.children?.some((c) => c.id === screen)))).length);
  const page = $derived(findNav(screen));
  /** Screens that work on one channel's files (Backups does it itself) show "Set up <channel>" instead of an error. */
  const needsSetup = $derived(!!app.channel && !app.channel.set_up && ['enhancements', 'strings', 'patches', 'blueprints', 'ships'].includes(app.screen));

  function go(s: ScreenId) {
    app.go(s);
  }
  /**
   * A Settings section asked for by another screen: a card goes to the top with its title
   * focused; a row inside a card (or a headerless card's section) is scrolled to, flashed and
   * its control focused, following its fallbacks when it is not shown. False when nothing fits.
   */
  async function showSettingsSection(section: string): Promise<boolean> {
    const el = document.getElementById(section);
    if (el?.dataset.slot === 'card') return jumpToSection(section, 'instant');
    return revealSetting(categoryOfSection(section) ?? settingsNav.cat, section);
  }

  // Every navigation (sidebar, palette, Alt+n, links inside screens) moves focus to <main>, or
  // to a Settings section when one was asked for (footer Privacy -> Network settings).
  $effect(() => {
    if (app.navSeq === 0) return;
    void tick().then(async () => {
      const section = app.settingsSection;
      app.settingsSection = null;
      if (section && app.screen === 'settings' && (await showSettingsSection(section))) return;
      main?.focus();
      main?.scrollTo({ top: 0 });
    });
  });

  /** A dialog or sheet is open, or the user is typing: screen shortcuts stay quiet. */
  function shortcutsOff(e: KeyboardEvent): boolean {
    if (app.wizard || document.querySelector('[data-slot=dialog-content][data-state=open]')) return true;
    const t = e.target as HTMLElement | null;
    return !!t?.closest('input, textarea, select, [contenteditable=true]');
  }

  function onKey(e: KeyboardEvent) {
    // Interface size: Ctrl+= / Ctrl+- step, Ctrl+0 resets (Settings → Appearance).
    const zk = zoomKey(e);
    if (zk) {
      e.preventDefault();
      void app.setUiScale((cur) => zoomTarget(cur, zk));
      return;
    }
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') {
      if (app.wizard) return;
      e.preventDefault();
      palette = !palette;
      return;
    }
    if (e.altKey && !e.ctrlKey && !e.metaKey && /^[0-9]$/.test(e.key) && !shortcutsOff(e)) {
      const n = navItems(devOn, telemetryOn, parts).find((i) => i.key === e.key);
      if (n) {
        e.preventDefault();
        go(n.id);
      }
    }
  }

  // The keyboard's place, after a button that takes itself away.
  onMount(() => keepFocus(() => main));
  // The team parts say when See my team is off; this window alone may read the relay's status.
  $effect(() => {
    team.see = seeTeam(relay.status);
  });
  // A starorg-codex://relay/join link the OS handed over (at start or later) opens its confirm
  // dialog; nothing is saved before the user confirms.
  onMount(() => relay.startJoinLinks());
  // Where the relay is a plugin to install: what 2.0 to 2.2 left on this PC, asked once each.
  onMount(() => relaySlot.start());
  /** The review of a package: Add-ons, the relay's page and a join link open it. Loaded with the first one. */
  let PluginReview = $state.raw<Component | null>(null);
  $effect(() => {
    if (pluginPackages.review && !PluginReview) void import('@/components/settings/plugins/PluginReviewDialog.svelte').then((m) => (PluginReview = m.default));
  });
  // "Reconnect to the last room?" after a start or the game's return: on the Live telemetry page
  // a notice, elsewhere a toast. Nothing joins a room before the user answers.
  onMount(() => relay.startAsk(() => app.screen === 'telemetry'));
  // A starorg-codex://open/<screen>?q= link (at start or later): that screen with its search
  // filled in. Only navigates; nothing is applied or saved.
  onMount(() => watchOpenLinks({ pendingLink: () => openApi.pendingLink(), onOpenLink: (cb) => api.onOpenLink(cb) }, (l) => app.openLink(l)));
  // A starorg-codex://fleet/import?ships= link: the Ships screen's import box with the list in it.
  // Nothing is checked or imported before the user does it.
  onMount(() => watchFleetLinks({ pendingFleetLink: () => openApi.pendingFleetLink(), onFleetLink: (cb) => api.onFleetLink(cb) }, (l) => app.openFleetLink(l)));
  // A starorg-codex://plugin/<id>/<link> link: a question, or nothing. No plugin hears of it before
  // the user's yes.
  onMount(() => watchPluginLinks({ pending: () => pluginLinksApi.pending(), onPluginLink: (cb) => api.onPluginLink(cb) }, (l) => pluginLink.take(l)));
  onMount(() => app.watchStatus());
  // Cockpits > Display settings "Open the display when the game starts": on each status read above.
  useDisplayAutoOpen();
  // Refinery orders (Mining tab): Game.log refinery notices mark orders READY on any screen.
  onMount(() => drafts.start());
  // A cockpit's app switch that asks first (Rust brought this window to the front). Nothing was
  // changed yet, and closing the question changes nothing.
  onMount(() => onSwitchAsk((a) => void switchAsks.open(a)));
  onMount(() => refinery.watch());
  // Alert sounds: speech voices warmed, and the audio kept running while a stream runs with
  // sound chosen (a tap or key, focus, visibility, a device change), as the display window does.
  onMount(() => telemetryAlerts.followInMain());
  // The audio runs while a stream (or replay) does, and rests otherwise (idle in the tray).
  $effect(() => telemetryAlerts.setStreamActive(!!(telemetry.status?.streaming || telemetry.status?.replay)));

  onMount(() => {
    void app.init().then(() => {
      whatsNew.start(app.overview?.first_run ?? null);
      setupOffer.start(app.overview?.first_run ?? null);
      if (params.has('wizard')) app.openWizard();
      // The start-up update check: Rust asks only with the switch on, at most once per 24 h.
      void updates.init();
      // Whether Live telemetry is on (the sidebar shows its screen): config.toml and USER.cfg reads.
      void telemetry.load();
      // Which plugins are on: pages and the sidebar ask it.
      void plugins.ensure();
      share.ensure();
      gameOverlay.ensure();
      hotkeys.ensure();
      // Patch repos: the one-time notice, then a background check of the repos that are due.
      patchReposAtStart();
    });
  });

  // All of setup opened, from anywhere: the offer on Home has done its work.
  $effect(() => {
    if (app.wizard && !app.wizardOnly) untrack(() => setupOffer.close());
  });
  /** Setup closed: the control that opened it has the keyboard again, or the page when it is gone. */
  function closeSetup() {
    const from = app.wizardFrom;
    app.wizard = false;
    app.wizardOnly = null;
    app.wizardFrom = null;
    void app.refresh();
    void tick().then(() => {
      const back = from?.isConnected && from !== document.body ? from : null;
      back?.focus();
      if (!back || document.activeElement !== back) main?.focus();
    });
  }
</script>

<svelte:window onkeydown={onKey} />

<Tooltip.Provider>
  <a href="#main" class="bg-primary text-primary-foreground sr-only z-50 rounded px-3 py-1 focus:not-sr-only focus:fixed focus:top-2 focus:left-2">Skip to content</a>
  <div class="flex h-full flex-col" inert={app.wizard}>
    <TopBar groups={topGroups} current={screen === 'tele-view' ? 'tele-screens' : screen} ongo={(s) => go(s)} onsearch={() => (palette = true)} waiting={drafts.waiting} />
    <div class="relative flex min-h-0 flex-1">
      {#if groupPages > 1}<Sidebar scoped bind:current={() => (screen === 'tele-view' ? 'tele-screens' : screen), (s) => go(s)} version={app.overview?.app_version ?? ''} dev={devOn} telemetry={telemetryOn} {parts} off={navOff} waiting={drafts.waiting} />{/if}
      <div class="flex min-w-0 flex-1 flex-col">
        <AppHeader {page} />
        <main id="main" bind:this={main} tabindex="-1" aria-labelledby="page-title" class="min-h-0 flex-1 overflow-y-auto px-3 py-4 outline-none sm:px-6 sm:py-5">
          <UpdateBanner />
          <RelaySlotNotice />
          {#if groupOf(screen === 'tele-view' ? 'tele-screens' : screen) === 'screens' && screen !== 'tele-view' && !flow.live}<FlowStrip {screen} ongo={(s) => go(s)} />{/if}
          {#if needsSetup && app.channel}
            {#if app.screen === 'ships'}<FleetLinkWaiting />{/if}
            <FullEmpty icon={Wand} title={`${app.channel.channel} is not set up`}>
              Set up {app.channel.channel} to see its {page.label.toLowerCase()}. Setup asks before anything is written to the game.
              {#snippet actions()}<Button onclick={() => app.setUpText()}><Wand aria-hidden="true" /> Set up {app.channel?.channel}</Button>{/snippet}
            </FullEmpty>
          {:else if screen === 'home'}
            <HomeScreen />
          {:else if screen === 'enhancements'}
            <EnhancementsScreen />
          {:else if screen === 'strings'}
            <StringsScreen />
          {:else if screen === 'patches'}
            <PatchesScreen />
          {:else if screen === 'blueprints'}
            <BlueprintsScreen />
          {:else if screen === 'ships'}
            <ShipsScreen />
          {:else if screen === 'shops'}
            <ShopsScreen />
          {:else if isCommoditiesScreen(screen)}
            <CommoditiesScreen tab={screen} />
          {:else if screen === 'loot'}
            <LootScreen />
          {:else if screen === 'wikelo'}
            <WikeloScreen />
          {:else if screen === 'timers'}
            <TimersScreen />
          {:else if screen === 'nav'}
            {#if navPhase === 'off' || navPhase === 'unavailable'}
              <PluginOff plugin={NAV_PLUGIN} name="Navigation" text={DAYLIGHT.off} />
            {:else if navPhase !== 'loading'}
              <NavScreen />
            {/if}
          {:else if screen === 'trades'}
            {#if tradesPhase === 'off' || tradesPhase === 'unavailable'}
              <PluginOff plugin={TRADE_LOG_PLUGIN} name="Trade log" text={TRADES.off} />
            {:else if tradesPhase !== 'loading'}
              <TradeLogScreen />
            {/if}
          {:else if isCockpitScreen(screen) && telemetryOn === false && screen !== 'tele-designer'}
            <TelemetryOff {screen} />
          {:else if isTelemetryScreen(screen)}
            <!-- Live telemetry and Missions & stats: one block, so switching between them keeps the screen (and its stream) mounted. -->
            {#if telemetry.status}<TelemetryScreen page={screen === 'telemetry' ? 'live' : 'missions'} />{/if}
          {:else if screen === 'tele-sharing'}
            {#if telemetry.status}<SharingScreen />{/if}
          {:else if isShareScreen(screen)}
            {#if telemetry.status}{#key screen}<SharePage {screen} />{/key}{/if}
          {:else if screen === 'game-overlay'}
            {#if telemetry.status}<GameOverlayScreen />{/if}
          {:else if screen === 'tele-screens'}
            {#if telemetry.status}<CockpitsScreen />{/if}
          {:else if screen === 'devices'}
            {#if devicesPhase === 'off' || devicesPhase === 'unavailable'}
              <PluginOff plugin={VIRPIL_PLUGIN} name="Virpil LEDs" text="Your devices and their lights show here while it is on." />
            {:else if devicesPhase !== 'loading'}
              <DevicesScreen />
            {/if}
          {:else if screen === 'joysticks'}
            {#if joysticksPhase === 'off' || joysticksPhase === 'unavailable'}
              <PluginOff plugin={JOYSTICKS_PLUGIN} name="Joystick slots" text="Which stick is in which slot shows here while it is on." />
            {:else if joysticksPhase !== 'loading'}
              <JoysticksScreen />
            {/if}
          {:else if screen === 'tele-designer'}
            {#if telemetry.status}<DesignerScreen />{/if}
          {:else if screen === 'tele-view'}
            {#if telemetry.status}<CockpitViewScreen />{/if}
          {:else if screen === 'backups'}
            <BackupsHub />
          {:else if screen === 'activity'}
            <ActivityScreen />
          {:else if screen === 'explorer'}
            <ExplorerScreen />
          {:else if screen === 'datasets'}
            <DatasetsScreen />
          {:else if screen === 'diff'}
            <DiffScreen />
          {:else if screen === 'files'}
            <FilesScreen />
          {:else}
            <SettingsScreen />
          {/if}
        </main>
      </div>
    </div>
    <FooterBar />
  </div>
  {#if app.wizard}
    <SetupWizard onclose={closeSetup} />
  {/if}
  {#if !app.wizard}<CommandPalette bind:open={palette} go={(s) => go(s)} />{/if}
  <UnsavedDialog />
  <ReplaceDialog />
  <SwitchAskDialog />
  <SettingsRestoreDialog />
  <PluginLinkDialog />
  <!-- Only in a build with the relay (relay.available). -->
  {#if relay.available}
    <RelayJoinDialog />
    <RelayWizard />
    <RelayStartDialog />
  {/if}
  {#if relaySlot.facts?.slot}<RelaySlotDialogs />{/if}
  {#if PluginReview}<PluginReview />{/if}
  <Toaster />
  <span class="sr-only" aria-live="polite">{app.scaleNote}</span>
</Tooltip.Provider>
