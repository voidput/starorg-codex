// Headless renders of every v1 screen and the main states (mock backend, ?state=ready), at
// 1280x800, the default window 1200x780 and 1024x700, dark and light. Never opens a window.
const { chromium } = require(process.env.PLAYWRIGHT_CORE || 'playwright-core');
const OUT = (process.env.RENDER_DIR || require('path').resolve(__dirname, '../../.tmp/renders')) + '/m3-screens';
const BASE = (process.env.BASE_URL || 'http://127.0.0.1:4317/') + '';
const only = process.argv[2] ? new RegExp(process.argv[2]) : null;
require('fs').mkdirSync(OUT, { recursive: true });

// Settings opens on its first category; the update card lives under Online and privacy.
const openOnline = (p) => p.locator('[data-cat="online"]').click();

/** Scroll <main> (not the document) so Settings -> Network is at the top. */
const toNetwork = () => {
  const m = document.getElementById('main');
  m.scrollTop += document.getElementById('network').getBoundingClientRect().top - m.getBoundingClientRect().top - 12;
};

/** A plugin's own page (Settings > Add-ons > Plugins > it), with these of its closed sections opened. */
const openPlugin = async (p, id, ...sections) => {
  await p.evaluate(() => localStorage.setItem('starorg:settings-tree', JSON.stringify(['addons', 'addons/plugins', 'addons/plugins/tools.starorg.telemetry'])));
  await p.reload();
  await p.locator('[data-cat="addons"]').click();
  // Narrow, the tree hides its plugins; the link in the plugin's row opens the same page.
  await p.locator(`[data-tree-node="addons/plugins/${id}"]:visible, [data-plugin="${id}"] button[aria-label^="Settings of"]`).first().click();
  await p.locator(`#main [data-plugin="${id}"]`).waitFor();
  for (const name of sections) await p.locator('[data-plugin-section] > h3 > button', { hasText: name }).first().click();
};
const TELEMETRY = 'tools.starorg.telemetry';

/** Scroll <main> so `el` is at the top. */
const scrollTo = (el) =>
  el.evaluate((e) => {
    const m = document.getElementById('main');
    m.scrollTop += e.getBoundingClientRect().top - m.getBoundingClientRect().top - 12;
  });

/** New code while a device asks: aria-disabled (still focusable), its visible reason linked by
 *  aria-describedby, and a press changes nothing. */
const newCodeWaits = async (scope) => {
  const b = scope.locator('[data-new-code]');
  if ((await b.getAttribute('aria-disabled')) !== 'true') throw new Error('New code is not marked unavailable');
  if ((await b.getAttribute('disabled')) !== null) throw new Error('New code is natively disabled (out of keyboard reach)');
  const hint = await b.getAttribute('aria-describedby');
  const text = hint ? await scope.locator(`[id="${hint}"]`).textContent() : '';
  if (!/answer the device first/.test(text ?? '')) throw new Error(`New code's reason is not linked: ${hint} ${text}`);
  const code = await scope.locator('[data-pairing] .mono.font-semibold').textContent();
  // Playwright counts aria-disabled as disabled: a forced click, as a user's would land.
  await b.click({ force: true });
  await scope.page().waitForTimeout(300);
  // Still reachable by keyboard.
  await b.focus();
  if (!(await b.evaluate((el) => el === document.activeElement))) throw new Error('New code cannot take focus');
  if ((await scope.locator('[data-pairing] .mono.font-semibold').textContent()) !== code) throw new Error('New code replaced the window while a device waits');
};

/** New code with nobody asking: a new code and the countdown from 2:00. */
const newCodeRenews = async (scope) => {
  await scope.getByRole('img', { name: 'QR code for pairing; scan with the device camera' }).waitFor();
  const code = await scope.locator('[data-pairing] .mono.font-semibold').textContent();
  const b = scope.locator('[data-new-code]');
  if ((await b.getAttribute('aria-disabled')) === 'true') throw new Error('New code unavailable with nobody asking');
  await b.click();
  await scope.getByText(/Closes in (2:00|1:59)/).waitFor();
  const next = await scope.locator('[data-pairing] .mono.font-semibold').textContent();
  if (next === code) throw new Error(`New code kept the code ${code}`);
};

/** The window runs out: "Code expired" as a status, no QR, New code there. */
const codeExpires = async (scope) => {
  const block = scope.locator('[data-pairing-expired="expired"]');
  await block.waitFor({ timeout: 6000 });
  if (!/^Code expired\./.test((await block.getByRole('status').textContent()) ?? '')) throw new Error('no "Code expired" status');
  if (await scope.getByRole('img', { name: 'QR code for pairing; scan with the device camera' }).count()) throw new Error('a dead QR under Code expired');
  await block.locator('[data-new-code]').waitFor();
};

/** A display set in the storage: display 1 with Flight fullscreen on the touch panel, 2 with the
 *  classic pages, 3 with a screen that is gone on a monitor that is not there. */
const DESK_SET = {
  v: 1,
  sets: [{ id: 'set-1', name: 'Flight desk', entries: [
    { kind: 'window', screen: 'builtin-design-flight', screen_name: 'Flight', monitor: { name: 'MOCK-EDGE', x: 0, y: 1440, width: 2560, height: 720 }, mode: 'fullscreen' },
    { kind: 'window', screen: null, screen_name: null, monitor: { name: 'MOCK-MAIN', x: 0, y: 0, width: 2560, height: 1440 }, mode: 'borderless' },
    { kind: 'window', screen: 'gone', screen_name: 'Old desk', monitor: { name: 'MOCK-OTHER', x: 9000, y: 0, width: 1920, height: 1080 }, mode: 'fullscreen' },
  ] }],
};
/** The page again with the set saved. */
const withSet = async (p, sets = DESK_SET) => {
  await p.evaluate((v) => localStorage.setItem('starorg.telemetry.displaySets', v), JSON.stringify(sets));
  await p.reload();
  await p.waitForSelector('#page-title');
};
/** The mock's paired devices (`&lan=on`: a tablet that is online, a phone with its screens off) and one that is gone. */
const DEVICE_SET = {
  v: 1,
  sets: [{ id: 'set-1', name: 'Whole desk', entries: [
    { kind: 'window', screen: 'builtin-design-flight', screen_name: 'Flight', monitor: null, mode: 'windowed' },
    { kind: 'device', device: '0011223344556677', device_name: 'Test tablet', screen: 'builtin-design-combat', screen_name: 'Combat' },
    { kind: 'device', device: '8899aabbccddeeff', device_name: 'Test phone', screen: 'builtin-design-flight', screen_name: 'Flight' },
  ] }, { id: 'set-2', name: 'Tablets', entries: [
    { kind: 'device', device: '0011223344556677', device_name: 'Test tablet', screen: 'builtin-design-flight', screen_name: 'Flight' },
  ] }],
};
/** The next shot starts with no display open, no set and the displays' first state. */
const forgetDisplays = (p) => p.evaluate(() => {
  for (const k of Object.keys(localStorage)) if (/^starorg\.telemetry\.display(Sets|\.|$)|^starorg\.cockpit\.display/.test(k)) localStorage.removeItem(k);
});
const openSet = async (p) => {
  await p.getByRole('list', { name: 'Saved sets' }).getByRole('button', { name: 'Open Flight desk', exact: true }).click();
  await p.getByRole('list', { name: 'Open displays' }).getByRole('listitem').nth(2).waitFor();
};
const closeDisplays = async (p) => {
  for (const x of p.context().pages()) if (x !== p) await x.close();
  await forgetDisplays(p);
};

const shots = [
  ['home', 'home', async (p) => p.getByRole('heading', { name: 'LIVE' }).waitFor()],
  ['home-hotfix-stale', 'home', async (p) => {
    await p.getByRole('heading', { name: 'LIVE' }).waitFor();
    // Other channels' rows switch with "Switch to <channel>"; HOTFIX's box asks to re-apply for its new build.
    await p.getByRole('button', { name: 'Switch to HOTFIX' }).click();
    await p.getByRole('heading', { name: 'HOTFIX' }).waitFor();
    await p.locator('[data-testid="home-action"][data-kind="stale"]').getByText(/^Re-apply: the game updated to build /).waitFor();
  }],
  ['privacy', 'home', async (p) => {
    await p.getByRole('heading', { name: 'LIVE' }).waitFor();
    await p.getByRole('button', { name: 'Privacy' }).click();
    await p.getByText('Local MCP server').waitFor();
  }],
  ['enhancements', 'enhancements', async (p) => p.getByText('Header line').waitFor()],
  ['enhancements-tags', 'enhancements', async (p) => {
    await p.getByRole('tab', { name: /Name tags/ }).click();
    await p.getByText('Tag Builder').waitFor();
  }],
  ['enhancements-missions', 'enhancements', async (p) => {
    await p.getByRole('tab', { name: /Missions/ }).click();
    await p.getByText('Mission titles').waitFor();
  }],
  // Colour settings (missions) with [Owned] in EM4 and [Missing] on, scrolled to the Colours card.
  ['enhancements-colours', 'enhancements', async (p) => {
    // Blueprint markers and their colours have their own tab (addendum §12).
    await p.getByRole('tab', { name: /^Blueprints/ }).click();
    await p.getByText('[Owned] and [Missing]').waitFor();
    await p.getByRole('switch', { name: /with \[Missing\]/ }).click();
    await p.getByRole('combobox', { name: '[Owned] colour: colour' }).click();
    await p.getByRole('option', { name: 'Blue (EM4)' }).click();
    await p.getByRole('combobox', { name: '[Missing] colour: colour' }).click();
    await p.getByRole('option', { name: 'EM2 (untested)' }).click();
    await p.getByText('Blueprint list', { exact: true }).scrollIntoViewIfNeeded();
  }],
  ['enhancements-colour-test', 'enhancements', async (p) => {
    await p.getByText('Header line').waitFor();
    await p.getByRole('switch', { name: /colour test line/ }).click();
    await p.getByText('Our guess, not the game').scrollIntoViewIfNeeded();
  }],
  ['strings', 'strings', async (p) => p.locator('[data-row="0"]').getByRole('gridcell').first().waitFor()],
  ['strings-filtered', 'strings', async (p) => {
    await p.locator('[data-row="0"]').getByRole('gridcell').first().waitFor();
    await p.getByRole('button', { name: /^Edited/ }).click();
    await p.getByText(/^2 of /).waitFor();
  }],
  // Strings groups (addendum 8.5): tree open with a selection, rail, manufacturer mode, the
  // approximate state while the game data is read, and the narrow popover (below 1,000 px).
  ['strings-groups', 'strings', async (p) => {
    await p.locator('[data-row="0"]').getByRole('gridcell').first().waitFor();
    const tree = p.getByRole('tree', { name: 'Groups' });
    await tree.getByRole('treeitem', { name: /^Ship components,/ }).locator('button').click();
    await tree.getByRole('treeitem', { name: /^Coolers,/ }).click();
    await tree.getByRole('treeitem', { name: /^Shields,/ }).click({ modifiers: ['Control'] });
    await p.getByRole('button', { name: 'Remove filter Shields' }).waitFor();
  }],
  ['strings-groups-rail', 'strings', async (p) => {
    await p.locator('[data-row="0"]').getByRole('gridcell').first().waitFor();
    await p.getByRole('button', { name: 'Hide groups' }).click();
    await p.getByRole('button', { name: 'Show groups' }).waitFor();
  }],
  ['strings-groups-manufacturer', 'strings', async (p) => {
    await p.locator('[data-row="0"]').getByRole('gridcell').first().waitFor();
    await p.getByRole('combobox', { name: 'Group by' }).click();
    await p.getByRole('option', { name: 'Group by: Manufacturer' }).click();
    await p.getByRole('treeitem', { name: /^Beta Works,/ }).click();
    await p.getByRole('button', { name: 'Remove filter Beta Works' }).waitFor();
  }],
  ['strings-groups-approximate', 'strings', async (p) => {
    await p.getByText('Approximate groups – reading game data…').waitFor();
  }, '&groups=approximate&groupsread=slow'],
  ['strings-groups-narrow', 'strings', async (p) => {
    await p.locator('[data-row="0"]').getByRole('gridcell').first().waitFor();
    await p.getByRole('button', { name: /^Groups/ }).click();
    await p.getByRole('dialog', { name: 'Groups' }).getByRole('treeitem', { name: /^Armor,/ }).click();
    await p.getByRole('button', { name: 'Remove filter Armor' }).waitFor();
  }],
  ['strings-detail-rejected', 'strings', async (p) => {
    await p.getByRole('searchbox', { name: 'Search names, keys and text' }).fill('Cooler_S2_00001');
    await p.getByText(/^1 of /).waitFor();
    await p.locator('[data-row="0"]').click();
    const ta = p.locator('#sd-value');
    await ta.waitFor();
    await ta.fill('My cooler ~ open');
    await p.getByRole('button', { name: 'Save edit' }).click();
    await p.getByText(/Not saved: /).waitFor();
  }],
  ['patches', 'patches', async (p) => p.getByText('Cargo grid typo').waitFor()],
  ['patches-detail', 'patches', async (p) => {
    await p.getByRole('button', { name: 'Details of Moved description key' }).click();
    await p.getByText('Stock text now').first().waitFor();
  }],
  ['blueprints', 'blueprints', async (p) => p.getByText('Synthetic Armor Core').waitFor()],
  ['blueprints-import-report', 'blueprints', async (p) => {
    // Import lives in the finder's "Ownership tools" menu.
    await p.getByRole('button', { name: 'Ownership tools' }).click();
    await p.getByRole('menuitem', { name: /^Import from / }).click();
    await p.getByRole('button', { name: 'Choose file and check' }).click();
    await p.getByText('Will be added to').waitFor();
  }],
  // The StarOrg Tools card is under "Ownership sources", hidden until opened from the same menu.
  ['blueprints-starorg-connected', 'blueprints', async (p) => {
    await p.getByRole('button', { name: 'Ownership tools' }).click();
    await p.getByRole('menuitem', { name: /^Ownership sources/ }).click();
    await p.getByText(/Signed in as/).waitFor();
  }, '&starorg=1'],
  ['ships', 'ships', async (p) => p.getByRole('listbox', { name: 'My ships, in order' }).waitFor(), '&fleet=grouped'],
  ['ships-empty', 'ships', async (p) => p.getByText('Make your own ship list').waitFor()],
  ['backups', 'backups', async (p) => p.getByRole('heading', { name: 'Timeline of LIVE' }).waitFor()],
  // The file from before StarOrg Codex (another tool's, older build): its button reads "Restore it".
  ['backups-foreign-restore', 'backups', async (p) => {
    await p.getByRole('button').filter({ hasText: /^Restore it$/ }).click();
    await p.getByRole('dialog').getByText('Made for another game build').waitFor();
  }],
  // The post-exit hook line, in plain words.
  ['activity', 'activity', async (p) => p.getByText(/After the game closed: 2 new blueprints/).waitFor()],
  ['activity-diagnostics', 'activity', async (p) => {
    await p.getByRole('button', { name: 'Export diagnostics' }).click();
    await p.getByText(/personal values replaced/).waitFor();
  }],
  ['settings', 'settings', async (p) => p.getByText('Default channel').waitFor()],
  // States (mock URL switches; see mock.ts).
  // Home's "what to do now" box (data-kind from lib/home.ts) for each state.
  // Re-apply boxes: what changed, one list line each (the core's words).
  ['home-stale-app', 'home', async (p) => p.locator('[data-testid="home-action"][data-kind="stale"]').getByText('Re-apply: this version writes new text').waitFor(), '&stale=app'],
  ['home-stale-game', 'home', async (p) => p.locator('[data-testid="home-action"][data-kind="stale"]').getByText(/^Re-apply: the game updated to build /).waitFor(), '&stale=game'],
  ['home-stale-settings', 'home', async (p) => p.locator('[data-testid="home-action"][data-kind="stale"]').getByText('Re-apply to use your changes').waitFor(), '&stale=settings'],
  ['home-running', 'home', async (p) => p.locator('[data-testid="home-action"][data-kind="running"]').getByText(/Star Citizen is running on LIVE/).waitFor(), '&running=LIVE'],
  ['home-interrupted', 'home', async (p) => p.getByText('The last apply did not finish').waitFor(), '&interrupted=LIVE'],
  ['home-builderr', 'home', async (p) => p.locator('[data-testid="home-action"][data-kind="build-error"]').getByText('Could not read the game version').waitFor(), '&builderr=LIVE'],
  ['home-foreign', 'home', async (p) => p.locator('[data-testid="home-action"][data-kind="foreign"]').waitFor(), '&foreign=LIVE'],
  ['home-foreign-remove', 'home', async (p) => {
    await p.locator('[data-testid="home-action"][data-kind="foreign"]').waitFor();
    await p.getByRole('button', { name: 'Remove changes' }).click();
    await p.getByRole('dialog').getByText(/file will be removed/).waitFor();
  }, '&foreign=LIVE'],
  ['home-noinstall', 'home', async (p) => p.getByText('No Star Citizen install found').first().waitFor(), '&installs=0'],
  ['home-error', 'home', async (p) => p.getByText('Could not read your game channels').waitFor(), '&fail=overview'],
  ['home-applying', 'home', async (p) => {
    await p.getByRole('heading', { name: 'LIVE' }).waitFor();
    await p.getByRole('button', { name: /^Apply to LIVE/ }).click();
    await p.getByRole('button', { name: /^Stop:/ }).waitFor();
  }, '&delay=3000'],
  ['home-channels5', 'home', async (p) => p.getByRole('combobox', { name: 'Channel' }).waitFor(), '&channels=5'],
  ['home-collapsed-amber-black', 'home', async (p) => p.getByRole('heading', { name: 'LIVE' }).waitFor(), '&accent=amber&palette=black', true],
  // No backups on LIVE: the timeline still lists its applies ("No backups yet" shows only with no
  // history at all), so the check is the count and no Restore anywhere.
  ['backups-empty', 'backups', async (p) => {
    await p.getByRole('radio', { name: 'Backups 0' }).waitFor();
    const n = await p.getByRole('button', { name: /^Restore the backup/ }).count();
    if (n) throw new Error(`${n} Restore buttons with no backups`);
  }, '&nobackups=LIVE'],
  ['backups-running', 'backups', async (p) => p.getByText(/Game running: close it/).first().waitFor(), '&running=LIVE'],
  ['activity-empty', 'activity', async (p) => p.locator('#page-title').waitFor(), '&log=empty'],
  ['strings-ptu-not-set-up', 'strings', async (p) => {
    await p.getByRole('radio', { name: /PTU/ }).click();
    await p.getByText('PTU is not set up').waitFor();
  }],
  ['enhancements-general', 'enhancements', async (p) => p.getByText('Header line').waitFor()],
  ['enhancements-ships', 'enhancements', async (p) => {
    await p.getByRole('tab', { name: /^Ships/ }).click();
    await p.getByText('Boost speeds').waitFor();
  }],
  ['enhancements-unsaved-leave', 'enhancements', async (p) => {
    await p.getByRole('tab', { name: /^Ships/ }).click();
    await p.getByLabel('Boost speeds').click();
    await p.getByRole('radio', { name: /HOTFIX/ }).click();
    await p.getByRole('heading', { name: 'Save your changes first?' }).waitFor();
  }],
  ['patches-add', 'patches', async (p) => {
    await p.getByRole('button', { name: 'Add patch' }).click();
    await p.locator('#np-title').fill('Sample label fix');
    await p.locator('#np-key').fill('ui_SYN_Label_00007');
    await p.locator('#np-value').fill('Sign 7');
    await p.getByRole('button', { name: 'Add patch' }).last().click();
    await p.getByRole('button', { name: 'Export Sample label fix' }).click();
    await p.getByText('op = "set"').waitFor();
  }],
  ['settings-starorg-hooks', 'settings', async (p) => {
    await p.getByText('Default channel').waitFor();
    await openOnline(p);
    await p.locator('#starorg').scrollIntoViewIfNeeded();
    await p.evaluate(() => document.getElementById('starorg').scrollIntoView({ block: 'start' }));
    await p.getByText('Characters to push').waitFor();
  }, '&starorg=1'],
  // Update check (docs/updates.md; mock-update.ts switches).
  ['home-update-available', 'home', async (p) => p.getByText('StarOrg Codex 0.2.0 is available').waitFor(), '&update=available'],
  ['home-update-notes', 'home', async (p) => p.getByText('core: keep the user.cfg order when re-applying').waitFor(), '&update=available&notes=1'],
  ['settings-updates', 'settings', async (p) => {
    await openOnline(p);
    await p.getByText('0.2.0 is available (this is 0.1.0).').waitFor();
    await p.evaluate(toNetwork);
  }, '&update=available'],
  ['settings-updates-store', 'settings', async (p) => {
    await openOnline(p);
    await p.getByText('Updates come from the Microsoft Store.').waitFor();
    await p.evaluate(toNetwork);
  }, '&update=store'],
  // Store build, the Store said an update is waiting: banner and Settings line, no version.
  ['home-update-store', 'home', async (p) => p.getByText('An update is waiting in the Microsoft Store.').first().waitFor(), '&update=store-waiting'],
  ['settings-updates-store-waiting', 'settings', async (p) => {
    await openOnline(p);
    await p.getByRole('button', { name: 'Open Microsoft Store' }).first().waitFor();
    await p.evaluate(toNetwork);
  }, '&update=store-waiting'],
  ['settings-updates-failed', 'settings', async (p) => {
    await openOnline(p);
    await p.getByText(/^Can't see releases for someone\/private-fork/).waitFor();
    await p.evaluate(toNetwork);
  }, '&update=failed'],
  ['settings-updates-off', 'settings', async (p) => {
    await openOnline(p);
    await p.getByText('Check for updates').waitFor();
    await p.evaluate(toNetwork);
  }],
  // Alert sounds (docs/plans/specs/alert-sounds.md): the Sounds part, its lists open.
  ['settings-telemetry-sounds', 'settings', async (p) => {
    await openPlugin(p, TELEMETRY, 'Alerts and sounds');
    await p.locator('[data-telemetry-sounds]').waitFor();
    await p.locator('[data-event-sounds] summary').click();
    await p.locator('[data-sound-library] summary').click();
    await p.getByText(/WAV · 300 ms/).first().waitFor();
    await p.evaluate(() => {
      const m = document.getElementById('main');
      m.scrollTop += document.querySelector('[data-telemetry-sounds]').getBoundingClientRect().top - m.getBoundingClientRect().top - 12;
    });
  }, '&telemetry=gamelog&alerts=sound'],
  ['settings-telemetry-sounds-rules', 'settings', async (p) => {
    await openPlugin(p, TELEMETRY, 'Alerts and sounds');
    await p.locator('[data-telemetry-sounds]').waitFor();
    await p.getByText(/^Rules \(/).click();
    await p.locator('#snd-g_load').waitFor();
    await p.evaluate(() => {
      const m = document.getElementById('main');
      const el = document.getElementById('snd-g_load') || document.querySelector('[data-telemetry-sounds]');
      m.scrollTop += el.getBoundingClientRect().top - m.getBoundingClientRect().top - 200;
    });
    // A rule's fields stay inside its card: the page's own overflow check does not see that.
    const out = await p.getByRole('list', { name: 'Alert rules' }).getByRole('listitem').evaluateAll((all) => all.filter((li) => [...li.querySelectorAll('*')].some((x) => x.getBoundingClientRect().right > li.getBoundingClientRect().right + 0.5)).length);
    if (out) throw new Error(`${out} rules stick out of their card`);
  }, '&telemetry=gamelog&alerts=sound'],
  // Port notice (docs/plans/specs/telemetry-port-discovery.md): Settings says 2950, the pretend log 2942.
  ['telemetry-port-notice', 'telemetry', async (p) => {
    await p.locator('[data-port-notice]').waitFor();
  }, '&telemetry=on&port=notice'],
  ['settings-telemetry-remember', 'settings', async (p) => {
    await openPlugin(p, TELEMETRY, 'Connection');
    await p.locator('#tele-remember').waitFor();
    await p.evaluate(() => {
      const m = document.getElementById('main');
      m.scrollTop += document.getElementById('tele-remember').getBoundingClientRect().top - m.getBoundingClientRect().top - 200;
    });
  }, '&telemetry=on&port=notice'],
  // LAN view's card (docs/plans/specs/telemetry-lan-view.md) with a pairing window
  // open: the QR code (black on white in both themes) above the URL text. `?lan=pairing` only.
  ['settings-lan-pairing', 'settings', async (p) => {
    await p.locator('[data-cat="telemetry"]').click();
    const card = p.getByRole('region', { name: 'LAN view', exact: true });
    await card.getByRole('img', { name: 'QR code for pairing; scan with the device camera' }).waitFor();
    await card.evaluate((el) => {
      const m = document.getElementById('main');
      m.scrollTop += el.getBoundingClientRect().top - m.getBoundingClientRect().top - 12;
    });
  }, '&lan=pairing'],
  // Settings tree (docs/plans/specs/settings-tree.md): the rail, Live telemetry's own page off
  // and on, search into the branch. Narrow chips come from the 1000x700 size.
  ['settings-tree', 'settings', async (p) => {
    await p.getByText('Default channel').waitFor();
  }],
  ['settings-tree-telemetry-off', 'settings', async (p) => {
    await openPlugin(p, TELEMETRY);
    await p.locator(`[id="plugin-${TELEMETRY}"]`).waitFor();
  }],
  ['settings-tree-telemetry', 'settings', async (p) => {
    await openPlugin(p, TELEMETRY, 'Alerts and sounds');
    await p.locator('[data-telemetry-sounds]').waitFor();
    await p.waitForTimeout(400);
  }, '&telemetry=gamelog&alerts=sound'],
  ['settings-tree-search', 'settings', async (p) => {
    await p.getByRole('searchbox', { name: 'Find a setting' }).fill('volume');
    await p.getByText(/Add-ons > Live telemetry/).first().waitFor();
  }, '&telemetry=on&alerts=sound'],
  // LAN view listening (`&lan=on`): its rail child and its card at the end of the branch.
  ['settings-tree-lan', 'settings', async (p) => {
    await p.locator('[data-cat="telemetry"]').click();
    await p.locator('#lan-view').waitFor();
    await p.locator('[data-node="telemetry/lan"]:visible').first().click();
    await p.waitForTimeout(400);
  }, '&telemetry=on&lan=on'],
  // Live telemetry page: the quick settings drawer, and only one drawer at a time.
  ['telemetry-quick', 'telemetry', async (p) => {
    await p.getByRole('button', { name: 'Telemetry settings' }).click();
    await p.locator('[data-quick-settings]').getByText('Volume').waitFor();
  }, '&telemetry=on&alerts=sound'],
  ['telemetry-quick-relay-exclusive', 'telemetry', async (p) => {
    await p.getByRole('button', { name: 'Telemetry settings' }).click();
    await p.locator('[data-quick-settings]').waitFor();
    // Over the page (narrow) the quick drawer is modal: the relay button is reached by a click event.
    await p.getByRole('button', { name: /^Relay settings/ }).dispatchEvent('click');
    await p.locator('[data-quick-settings]').waitFor({ state: 'detached' });
  }, '&telemetry=on&alerts=sound&relay=ready'],
  // The live data's pages (docs/plans/specs/cockpit-group.md): the sidebar expanded and as icons, and
  // each page. Run with SIZES=1280x800,1000x700 for the two sizes the spec asks for.
  ['cockpit-live', 'telemetry', async (p) => {
    await p.getByRole('tab', { name: /^Now/ }).waitFor();
    await p.getByRole('navigation', { name: 'Screens' }).getByRole('list', { name: 'Live', exact: true }).waitFor();
  }, '&telemetry=missions'],
  ['cockpit-live-collapsed', 'telemetry', async (p) => {
    await p.getByRole('tab', { name: /^Now/ }).waitFor();
    await p.getByRole('button', { name: /^Sharing, and the pages/ }).click();
    await p.getByRole('menuitem', { name: 'Team relay' }).waitFor();
  }, '&telemetry=missions', true],
  // Cockpit buttons (docs/plans/specs/telemetry-interactive-cockpit.md, stage 1.5) on the Live
  // page: ready, a hold in progress, armed, disabled with the reason said once (game actions
  // off), and the setting off (today's chips, no button). A prep step throws when a check fails.
  ['cockpit-buttons', 'telemetry', async (p) => {
    await p.locator('[data-cockpit-btn="shields"]').first().waitFor();
    await p.waitForTimeout(1500);
    const inert = await p.locator('[data-cockpit-btn][aria-disabled="true"]').count();
    if (inert) throw new Error(`${inert} cockpit buttons inert while ready`);
    if ((await p.locator('[data-cockpit-btn="power"].lens').getAttribute('aria-pressed')) !== null) throw new Error('PWR claims a state');
  }, '&telemetry=triggers'],
  ['cockpit-buttons-hold', 'telemetry', async (p) => {
    const b = p.locator('[data-cockpit-btn="radar"].lens');
    await b.waitFor();
    await p.waitForTimeout(1500);
    const r = await b.boundingBox();
    await p.mouse.move(r.x + r.width / 2, r.y + r.height / 2);
    await p.mouse.down();
    await p.waitForTimeout(1200);
    if (!(await b.locator('.cb-ring').count())) throw new Error('no ring while held');
  }, '&telemetry=triggers'],
  ['cockpit-buttons-armed', 'telemetry', async (p) => {
    const b = p.locator('[data-cockpit-btn="power"].lens');
    await b.waitFor();
    await p.waitForTimeout(1500);
    const r = await b.boundingBox();
    await p.mouse.move(r.x + r.width / 2, r.y + r.height / 2);
    await p.mouse.down();
    await p.waitForTimeout(1200);
    if (!/RELEASE/.test((await b.textContent()) ?? '')) throw new Error('PWR held 1 s is not armed');
  }, '&telemetry=triggers'],
  ['cockpit-buttons-disabled', 'telemetry', async (p) => {
    await p.locator('[data-cockpit-btn="shields"]').first().waitFor();
    await p.waitForTimeout(1500);
    const live = await p.locator('[data-cockpit-btn]:not([aria-disabled="true"])').count();
    if (live) throw new Error(`${live} cockpit buttons pressable with game actions off`);
    if (!/Buttons off: choose "Metrics \+ actions"/.test((await p.locator('[aria-label="Cockpit"] [id$="-reason"]').textContent()) ?? '')) throw new Error('no reason line');
  }, '&telemetry=missions'],
  ['cockpit-buttons-off', 'telemetry', async (p) => {
    await p.evaluate(() => localStorage.setItem('starorg.telemetry.display.cockpitButtons', '0'));
    await p.reload();
    await p.locator('[aria-label="Cockpit lights"]').waitFor();
    await p.waitForTimeout(800);
    const n = await p.locator('[data-cockpit-btn]').count();
    await p.evaluate(() => localStorage.removeItem('starorg.telemetry.display.cockpitButtons'));
    if (n) throw new Error(`${n} cockpit buttons with the setting off`);
  }, '&telemetry=triggers'],
  ['cockpit-missions', 'tele-missions', async (p) => {
    await p.getByRole('tab', { name: /^Missions/ }).waitFor();
    await p.waitForTimeout(400);
  }, '&telemetry=missions'],
  ['cockpit-missions-stats', 'tele-missions', async (p) => {
    await p.getByRole('tab', { name: /^Stats/ }).click();
    await p.waitForTimeout(400);
  }, '&telemetry=missions'],
  // Sharing: its three rows (Stream overlay is an entry of its own in the sidebar); then each way of sharing on its own page.
  ['cockpit-sharing', 'tele-sharing', async (p) => {
    const rows = p.getByRole('list', { name: 'Ways of sharing' }).getByRole('listitem');
    await rows.first().waitFor();
    const names = await rows.getByRole('heading').allInnerTexts();
    if (names.join() !== 'Programs on this PC,Team relay,Phone or tablet') throw new Error(`ways of sharing: ${names.join()}`);
  }, '&telemetry=on&plugins=on&lan=on&overlay=on&relay=sharing'],
  ['cockpit-share-bridge', 'share-bridge', async (p) => p.getByRole('button', { name: /^Key presses/ }).waitFor(), '&plugins=on'],
  ['cockpit-share-bridge-off', 'share-bridge', async (p) => p.getByText('Telemetry bridge is off.').waitFor(), '&plugins=mix'],
  ['cockpit-share-relay', 'share-relay', async (p) => p.getByRole('button', { name: 'Stop sharing' }).waitFor(), '&plugins=on&relay=sharing'],
  ['cockpit-share-relay-team', 'share-relay', async (p) => {
    await p.getByRole('switch', { name: 'See my team' }).click();
    await p.locator('[data-relay-team] [role=status]').getByText(/./).first().waitFor();
  }, '&plugins=on&relay=on'],
  ['cockpit-share-relay-off', 'share-relay', async (p) => p.getByText('Telemetry relay is off.').waitFor(), '&plugins=mix&relay=off'],
  // A build without the relay (every shipped one since 2.3): no row, no way of sharing, no page, and the team parts say why.
  ['relay-absent-plugins', 'settings', async (p) => {
    await p.locator('[data-cat="addons"]').click();
    await p.locator('[data-tree-node="addons/plugins"]:visible').first().click();
    await p.locator('#main [data-plugin]').first().waitFor();
    if (await p.locator('[data-plugin="tools.starorg.relay"], [data-tree-node*="starorg.relay"]').count()) throw new Error('the Plugins list has a relay row');
    if (/relay/i.test(await p.locator('#main').innerText())) throw new Error('the Plugins list names the relay');
  }, '&telemetry=on&plugins=on&relay=unavailable'],
  ['relay-absent-sharing', 'tele-sharing', async (p) => {
    await p.locator('#main').getByText('Programs on this PC').first().waitFor();
    if (/relay/i.test(await p.locator('body').innerText())) throw new Error('Sharing names the relay');
  }, '&telemetry=on&plugins=on&lan=on&overlay=on&relay=unavailable'],
  ['relay-absent-old-page', 'share-relay', async (p) => {
    await p.locator('#main').getByText('Programs on this PC').first().waitFor();
    if (/relay/i.test(await p.locator('body').innerText())) throw new Error('an old link to Team relay names the relay');
  }, '&telemetry=on&plugins=on&relay=unavailable&relaylink=1'],
  ['relay-absent-palette', 'home', async (p) => {
    await p.keyboard.press('Control+k');
    await p.getByRole('combobox').first().fill('relay');
    await p.waitForTimeout(300);
    if (/telemetry relay|team relay/i.test(await p.getByRole('dialog').innerText())) throw new Error('the palette offers the relay');
  }, '&telemetry=on&plugins=on&relay=unavailable'],
  ['relay-absent-team-cockpit', 'tele-screens', async (p) => {
    const note = p.locator('[data-relay-absent]');
    await note.first().waitFor();
    if ((await note.count()) !== 1) throw new Error(`${await note.count()} cockpits say it`);
    await note.scrollIntoViewIfNeeded();
  }, '&telemetry=on&plugins=on&relay=unavailable'],
  ['cockpit-share-lan-off', 'share-lan', async (p) => p.locator('#lan-on').waitFor(), '&plugins=on'],
  ['cockpit-share-overlay-off', 'share-overlay', async (p) => p.locator('#overlay-on').waitFor(), '&plugins=on'],
  ['cockpit-screens', 'tele-screens', async (p) => p.getByRole('list', { name: 'Your cockpits' }).getByRole('button', { name: /^Open .* on…$/ }).first().waitFor(), '&plugins=on&designer=demo'],
  ['cockpit-telemetry-off', 'telemetry', async (p) => p.getByText('Live telemetry is off.').waitFor(), '&plugins=off'],
  ['whats-new', 'home', async (p) => p.getByRole('heading', { name: 'What is new in 2.0' }).waitFor(), '&whatsnew=1'],
  ['cockpit-sharing-overlay', 'share-overlay', async (p) => {
    const card = p.locator('#stream-overlay');
    const look = card.getByRole('group', { name: 'Style' });
    await look.waitFor();
    await card.evaluate((el) => {
      const m = document.getElementById('main');
      m.scrollTop += el.getBoundingClientRect().top - m.getBoundingClientRect().top - 12;
    });
  }, '&telemetry=on&overlay=on'],
  // The overlay's alert sound switch with its notes, and Add to OBS with the by-hand steps open.
  ['cockpit-sharing-overlay-obs', 'share-overlay', async (p) => {
    const card = p.locator('#stream-overlay');
    await card.getByRole('button', { name: /Alert pop-ups/ }).first().click();
    const sound = card.getByRole('switch', { name: 'Play alert sounds in the overlay' });
    await sound.waitFor();
    await sound.click();
    await card.locator('[data-overlay-sound-notes]').waitFor();
    await card.getByText('Or add it by hand').click();
    const obs = card.getByRole('region', { name: /to OBS$/ });
    await obs.evaluate((el) => {
      const m = document.getElementById('main');
      m.scrollTop += el.getBoundingClientRect().top - m.getBoundingClientRect().top - 12;
    });
  }, '&telemetry=on&overlay=on'],
  ['cockpit-sharing-lan', 'share-lan', async (p) => {
    const card = p.getByRole('region', { name: 'Phone or tablet', exact: true });
    await card.getByRole('img', { name: 'QR code for pairing; scan with the device camera' }).waitFor();
    await card.evaluate((el) => {
      const m = document.getElementById('main');
      m.scrollTop += el.getBoundingClientRect().top - m.getBoundingClientRect().top - 12;
    });
  }, '&telemetry=on&lan=pairing'],
  // The paired devices on Sharing (stage 5): name, online or last seen, Rename, Remove, the
  // "Allow actions" switch (one device allowed in the demo), and the question before turning it on.
  ['cockpit-sharing-devices', 'share-lan', async (p) => {
    const list = p.locator('[data-lan-devices]');
    await list.getByRole('switch').first().waitFor();
    await list.evaluate((el) => {
      const m = document.getElementById('main');
      m.scrollTop += el.getBoundingClientRect().top - m.getBoundingClientRect().top - 12;
    });
  }, '&telemetry=on&lan=pairing'],
  ['cockpit-sharing-allow-actions', 'share-lan', async (p) => {
    const list = p.locator('[data-lan-devices]');
    await list.getByRole('switch', { checked: false }).first().click();
    await p.getByRole('dialog').getByText(/^Allow actions from/).waitFor();
  }, '&telemetry=on&lan=pairing'],
  // "Pair a device" (docs/plans/specs/telemetry-lan-view.md): the drawer on the Live telemetry
  // page and on Sharing, with a window open (and a device asking), and with LAN view off (its
  // "Turn on LAN view", then the window it opens). The privacy note says paired devices see the data.
  ['telemetry-pair', 'telemetry', async (p) => {
    await p.getByRole('button', { name: 'Pair a device' }).click();
    await p.locator('[data-pair-drawer]').getByRole('img', { name: 'QR code for pairing; scan with the device camera' }).waitFor();
    await p.getByText('LAN view is on: paired devices on your network can view the live data').waitFor();
  }, '&telemetry=on&lan=pairing'],
  ['telemetry-pair-off', 'telemetry', async (p) => {
    await p.getByRole('button', { name: 'Pair a device' }).click();
    await p.locator('[data-pair-drawer]').getByRole('button', { name: 'Turn on LAN view' }).waitFor();
  }, '&telemetry=on&lan=disabled'],
  ['telemetry-pair-turned-on', 'telemetry', async (p) => {
    await p.getByRole('button', { name: 'Pair a device' }).click();
    await p.locator('[data-pair-drawer]').getByRole('button', { name: 'Turn on LAN view' }).click();
    await p.locator('[data-pair-drawer]').getByText(/Closes in/).waitFor();
  }, '&telemetry=on&lan=disabled'],
  ['cockpit-sharing-pair', 'share-lan', async (p) => {
    await p.getByRole('button', { name: 'Pair a device' }).first().click();
    await p.locator('[data-pair-drawer]').getByRole('img', { name: 'QR code for pairing; scan with the device camera' }).waitFor();
  }, '&telemetry=on&lan=pairing'],
  // The pairing panel's New code (drawer and LAN view card; docs/plans/specs/telemetry-lan-view.md,
  // "Pairing refusals"). With a device asking (`&lan=pairing`): not pressable, still focusable,
  // its reason shown and linked. With no device (`&lan=expiring`, a window that runs out 3 s
  // after load): pressed, a new code and the countdown from 2:00. Run out: "Code expired", no QR,
  // no second "Show a pairing code"; New code brings the QR back. `&lan=expired`: the card after
  // the window ran out.
  ['telemetry-pair-new-code-waits', 'telemetry', async (p) => {
    await p.getByRole('button', { name: 'Pair a device' }).click();
    const d = p.locator('[data-pair-drawer]');
    await d.getByRole('img', { name: 'QR code for pairing; scan with the device camera' }).waitFor();
    await newCodeWaits(d);
  }, '&telemetry=on&lan=pairing'],
  ['telemetry-pair-new-code', 'telemetry', async (p) => {
    await p.getByRole('button', { name: 'Pair a device' }).click();
    await newCodeRenews(p.locator('[data-pair-drawer]'));
  }, '&telemetry=on&lan=expiring'],
  ['telemetry-pair-expired', 'telemetry', async (p) => {
    await p.getByRole('button', { name: 'Pair a device' }).click();
    const d = p.locator('[data-pair-drawer]');
    await codeExpires(d);
    if (await d.getByRole('button', { name: 'Show a pairing code' }).count()) throw new Error('a second "Show a pairing code" under Code expired');
  }, '&telemetry=on&lan=expiring'],
  ['telemetry-pair-expired-renewed', 'telemetry', async (p) => {
    await p.getByRole('button', { name: 'Pair a device' }).click();
    const d = p.locator('[data-pair-drawer]');
    await codeExpires(d);
    await d.locator('[data-new-code]').click();
    await d.getByRole('img', { name: 'QR code for pairing; scan with the device camera' }).waitFor();
    await d.getByText(/Closes in (2:00|1:59)/).waitFor();
  }, '&telemetry=on&lan=expiring'],
  ['settings-lan-new-code-waits', 'settings', async (p) => {
    await p.locator('[data-cat="telemetry"]').click();
    const card = p.getByRole('region', { name: 'LAN view', exact: true });
    await card.getByRole('img', { name: 'QR code for pairing; scan with the device camera' }).waitFor();
    await newCodeWaits(card);
    await scrollTo(card);
  }, '&lan=pairing'],
  ['settings-lan-new-code', 'settings', async (p) => {
    await p.locator('[data-cat="telemetry"]').click();
    const card = p.getByRole('region', { name: 'LAN view', exact: true });
    await newCodeRenews(card);
    await scrollTo(card);
  }, '&lan=expiring'],
  ['settings-lan-expired', 'settings', async (p) => {
    await p.locator('[data-cat="telemetry"]').click();
    const card = p.getByRole('region', { name: 'LAN view', exact: true });
    await card.locator('[data-pairing-expired="expired"]').waitFor();
    if (await card.getByRole('img', { name: 'QR code for pairing; scan with the device camera' }).count()) throw new Error('a dead QR under Code expired');
    await scrollTo(card);
  }, '&lan=expired'],
  ['settings-lan-expired-closed', 'settings', async (p) => {
    await p.locator('[data-cat="telemetry"]').click();
    const card = p.getByRole('region', { name: 'LAN view', exact: true });
    await card.locator('[data-pairing-expired]').getByRole('button', { name: 'Close' }).click();
    await card.locator('[data-pairing-expired]').waitFor({ state: 'detached' });
    await scrollTo(card);
  }, '&lan=expired'],
  ['settings-rail-lan', 'settings', async (p) => {
    await p.getByText(/paired devices on your network \(LAN view\)/).first().waitFor({ state: 'attached' });
  }, '&telemetry=on&lan=on'],
  ['cockpit-display', 'tele-display', async (p) => {
    await p.getByRole('combobox', { name: 'Monitor the display opens on' }).waitFor();
  }, '&telemetry=on'],
  // Display sets and several displays (lib/displaySets.ts): the button's menu, the editor made by
  // hand and saved, a set opened (three popups, each its own screen, the monitor that is not there
  // said), saved again from what is open, and closed all at once by the menu.
  ['cockpit-displays-menu', 'telemetry', async (p) => {
    await withSet(p);
    await p.getByRole('button', { name: 'Pick a cockpit or a display set' }).focus();
    await p.keyboard.press('Enter');
    await p.getByRole('menuitem', { name: /^Flight desk/ }).waitFor();
    const items = await p.getByRole('menuitem').allInnerTexts();
    const at = (n) => items.findIndex((t) => t.trim().startsWith(n));
    if (!(at('Flight desk') < at('Full dashboard') && at('Full dashboard') < at('All cockpits')) || at('Classic pages') >= 0) throw new Error(`the order is ${JSON.stringify(items)}`);
    await forgetDisplays(p);
  }, '&telemetry=on&designer=demo'],
  ['cockpit-displays-editor', 'tele-display', async (p) => {
    await p.getByRole('button', { name: 'New set' }).click();
    const d = p.getByRole('dialog', { name: 'New display set' });
    await d.getByRole('button', { name: 'Save' }).click();
    await d.getByRole('alert').getByText('Give it a name.').waitFor();
    await d.getByLabel('Name').fill('Flight desk');
    for (let i = 1; i < 6; i++) await d.getByRole('button', { name: 'Add a display' }).click();
    if (await d.getByRole('button', { name: 'Add a display' }).count()) throw new Error('a seventh display is offered');
    for (let i = 6; i > 3; i--) await d.getByRole('button', { name: `Remove display ${i}` }).click();
    await d.getByLabel('Cockpit of display 1').selectOption({ label: 'Flight' });
    if (!(await d.getByLabel('Window of display 1').locator('option', { hasText: 'Fullscreen' }).isDisabled())) throw new Error('fullscreen without a monitor');
    await d.getByLabel('Monitor of display 1').selectOption({ index: 2 });
    await d.getByLabel('Window of display 1').selectOption('fullscreen');
    await d.getByLabel('Window of display 2').selectOption('borderless');
    const box = await d.boundingBox();
    if (box.y < 0 || box.y + box.height > p.viewportSize().height) throw new Error(`the editor leaves the window: ${JSON.stringify(box)}`);
  }, '&telemetry=on&session=wayland'],
  ['cockpit-displays-open', 'tele-display', async (p) => {
    await withSet(p);
    await openSet(p);
    const rows = await p.getByRole('list', { name: 'Open displays' }).getByRole('listitem').evaluateAll((ls) => ls.map((l) => [l.querySelector('span').textContent, l.querySelector('select').selectedOptions[0].text, l.querySelector(':scope > span:last-of-type').textContent].join(' ')));
    const want = [/Display 1[\s\S]*Flight[\s\S]*Fullscreen, MOCK-EDGE/, /Display 2[\s\S]*Full dashboard[\s\S]*Borderless, MOCK-MAIN/, /Display 3[\s\S]*missing: Old desk[\s\S]*Windowed/];
    want.forEach((w, i) => { if (!w.test(rows[i] ?? '')) throw new Error(`display ${i + 1} reads ${JSON.stringify(rows[i])}`); });
    await p.getByText(/Display 3: MOCK-OTHER is not connected, so it opened windowed\./).waitFor();
    const wins = p.context().pages().filter((x) => x !== p);
    if (wins.length !== 3) throw new Error(`${wins.length} display windows`);
    const at = (n) => wins.find((x) => (new URL(x.url()).searchParams.get('slot') ?? '1') === n);
    await at('3').getByText('missing: Old desk').waitFor();
    // Each shows its own cockpit; a line saved with none (before 2.3) shows Full dashboard.
    for (const n of ['1', '2']) await at(n).locator('[data-display-root] .cp').first().waitFor();
    const stored = await p.evaluate(() => ['display', 'display-2'].map((w) => localStorage.getItem(`starorg.cockpit.${w}.design`)));
    if (stored[1] !== 'builtin-design-dashboard' || stored[0] === stored[1]) throw new Error(`the displays show ${JSON.stringify(stored)}`);
    await closeDisplays(p);
  }, '&telemetry=on'],
  ['cockpit-displays-save', 'tele-display', async (p) => {
    await withSet(p);
    await openSet(p);
    await p.getByRole('button', { name: 'Save as a set' }).click();
    const d = p.getByRole('dialog', { name: 'New display set' });
    if ((await d.getByLabel('Monitor of display 1').inputValue()) !== '1') throw new Error('the monitor of display 1 is not kept');
    if (!/missing: Old desk/.test(await d.getByLabel('Cockpit of display 3').innerText())) throw new Error('the missing screen is not kept');
    await d.getByLabel('Name').fill('Saved from open');
    await d.getByRole('button', { name: 'Save' }).click();
    await d.waitFor({ state: 'detached' });
    await p.getByRole('list', { name: 'Saved sets' }).getByRole('button', { name: 'Open Saved from open' }).waitFor();
    await p.getByRole('button', { name: 'Close all' }).click();
    await p.getByText('Nothing is open.').waitFor();
    if (p.context().pages().filter((x) => x.url().includes('window=display') && !x.isClosed()).length) throw new Error('Close all left a display open');
    await closeDisplays(p);
  }, '&telemetry=on'],
  ['cockpit-displays-pick', 'tele-screens', async (p) => {
    // Open puts each cockpit in a display of its own; one that is open says where and comes to the
    // front; "Open on…" names the monitors; with all six in use Open asks which one to replace.
    const list = p.getByRole('list', { name: 'Open displays' });
    const shows = (n) => list.getByLabel(`Cockpit on display ${n}`).evaluate((e) => e.selectedOptions[0].text);
    for (const name of ['Flight', 'Combat']) {
      await p.getByRole('button', { name: `Open ${name}`, exact: true }).click();
      await p.getByRole('button', { name: `Bring ${name} to the front` }).waitFor();
    }
    await p.getByText('On display 2', { exact: true }).waitFor();
    await p.getByRole('button', { name: 'Bring Flight to the front' }).click();
    if ((await list.getByRole('listitem').count()) !== 2) throw new Error('an open cockpit opened again');
    await p.getByRole('button', { name: 'Open Landing on…' }).click();
    await p.getByRole('menuitem', { name: /^MOCK-MAIN, 2560 x 1440\s*main monitor\s*Replaces Combat on Display 2/ }).click();
    await p.getByRole('button', { name: 'Bring Landing to the front' }).waitFor();
    if ((await shows(2)) !== 'Landing') throw new Error(`display 2 shows ${await shows(2)}`);
    // The free monitor takes the next display; the ones that are open stay as they are.
    await p.getByRole('button', { name: 'Open Ship systems on…' }).click();
    await p.getByRole('menuitem', { name: /^MOCK-EDGE, 2560 x 720\s*below the main monitor\s*Opens here as Display 3/ }).click();
    await p.getByRole('button', { name: 'Bring Ship systems to the front' }).waitFor();
    await list.getByText(/MOCK-EDGE, below the main monitor/).waitFor();
    for (const name of ['Mining controls', 'On foot', 'Navigation']) {
      await p.getByRole('button', { name: `Open ${name}`, exact: true }).click();
      await p.getByRole('button', { name: `Bring ${name} to the front` }).waitFor();
    }
    await p.getByRole('button', { name: 'Open Combat', exact: true }).click();
    await p.getByText('All 6 displays are in use. Pick the one to replace.').waitFor();
    if (await p.getByRole('menuitem', { name: /^Another window/ }).count()) throw new Error('a seventh window is offered');
    await p.getByRole('menuitem', { name: /Replaces Flight on Display 1/ }).click();
    await p.getByRole('button', { name: 'Bring Combat to the front' }).waitFor();
    if ((await shows(1)) !== 'Combat') throw new Error(`display 1 shows ${await shows(1)}`);
    await list.getByLabel('Cockpit on display 1').selectOption({ label: 'Flight' });
    await p.getByRole('button', { name: 'Bring Flight to the front' }).waitFor();
    await closeDisplays(p);
  }, '&telemetry=on&designer=demo'],
  // "Open on…" on a PC with 1, 2, 4 and 6 monitors as Windows names them (two of one model from the third on).
  ...[1, 2, 4, 6].flatMap((n) => [
    [`cockpit-monitors-${n}`, 'tele-screens', async (p) => {
      await forgetDisplays(p); // One before that failed may have left a place.
      await p.reload();
      const open = async (name) => {
        await p.getByRole('button', { name: `Open ${name} on…` }).click();
        await p.locator('[data-open-target]').first().waitFor();
        return p.locator('[data-open-target]').allInnerTexts();
      };
      const fresh = await open('Flight');
      if (fresh.length !== n) throw new Error(`${fresh.length} lines for ${n} monitors: ${JSON.stringify(fresh)}`);
      if (new Set(fresh.map((t) => t.split('\n').slice(0, 2).join())).size !== n) throw new Error(`two monitors read the same: ${JSON.stringify(fresh)}`);
      if (/DISPLAY\d|\\\\/.test(fresh.join())) throw new Error('a device path is shown');
      // By keyboard: the last monitor.
      await p.keyboard.press('Home');
      for (let i = 1; i < n; i++) await p.keyboard.press('ArrowDown');
      await p.keyboard.press('Enter');
      await p.getByRole('button', { name: 'Bring Flight to the front' }).waitFor();
      const now = await open('Combat');
      if (now.length !== n + 1 || !/^Another window/.test(now[n])) throw new Error(`no further window: ${JSON.stringify(now)}`);
      if (now.filter((t) => /Replaces Flight on Display 1/.test(t)).length !== 1) throw new Error(`where Flight is open is not said: ${JSON.stringify(now)}`);
      await p.waitForTimeout(200);
      await p.screenshot({ path: `${OUT}/cockpit-monitors-${n}-open-${await p.evaluate(() => `${matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light'}-${innerWidth}x${innerHeight}`)}.png` });
      for (const x of p.context().pages()) if (x !== p) await x.close();
      await forgetDisplays(p);
    }, `&telemetry=on&designer=demo&monitors=${n}`],
    [`cockpit-monitors-${n}-settings`, 'tele-display', async (p) => {
      const pick = p.getByLabel('Monitor the display opens on');
      await pick.waitFor();
      await pick.scrollIntoViewIfNeeded();
    }, `&telemetry=on&designer=demo&monitors=${n}`],
    [`cockpit-monitors-${n}-set`, 'tele-display', async (p) => {
      await p.getByRole('button', { name: 'New set' }).click();
      const d = p.getByRole('dialog', { name: 'New display set' });
      await d.getByLabel('Name').fill('Flight desk');
      for (let i = 1; i < n; i++) await d.getByRole('button', { name: 'Add a display' }).click();
      for (let i = 1; i <= n; i++) await d.getByLabel(`Monitor of display ${i}`).selectOption({ index: i });
    }, `&telemetry=on&designer=demo&monitors=${n}`],
  ]),
  ['cockpit-monitors-wayland', 'tele-screens', async (p) => {
    await p.getByRole('button', { name: 'Open Flight on…' }).click();
    await p.getByRole('menuitem', { name: /^MOCK-EDGE.*\s*below the main monitor\s*Opens here as Display 1, fullscreen/ }).waitFor();
    await p.getByRole('menuitem', { name: /^Another window/ }).waitFor();
  }, '&telemetry=on&designer=demo&session=wayland'],
  ['cockpit-displays-here', 'tele-screens', async (p) => {
    // "This window": full window at once, Escape leaves it, and the way back.
    await p.getByRole('button', { name: 'Open Flight on…' }).click();
    await p.getByRole('menuitem', { name: /^This window/ }).click();
    await p.getByRole('dialog', { name: 'Flight, full window' }).waitFor();
    await p.keyboard.press('Escape');
    await p.getByRole('dialog', { name: 'Flight, full window' }).waitFor({ state: 'detached' });
    await p.getByRole('button', { name: 'Back to Cockpits' }).click();
    await p.getByRole('heading', { name: 'Open now' }).waitFor();
    await forgetDisplays(p);
  }, '&telemetry=on&designer=demo'],
  ['cockpit-displays-device', 'tele-screens', async (p) => {
    // Only the tablet has "Screens on this device" on; a pack's cockpit is offered to no device.
    await p.getByRole('button', { name: 'Open Flight on…' }).click();
    if (await p.getByRole('menuitem', { name: /^Test phone/ }).count()) throw new Error('a phone with its screens off is offered');
    await p.getByRole('menuitem', { name: /^Test tablet/ }).click();
    await p.getByText('Flight on Test tablet').waitFor();
    if (await p.getByRole('button', { name: /Classic pages/ }).count()) throw new Error('Classic pages are still offered');
  }, '&telemetry=on&lan=on'],
  ['cockpit-first-open', 'telemetry', async (p) => {
    // What the button's first click opens: never opened (Full dashboard, nothing said), a 1.x
    // display (Full dashboard, said once), Classic pages picked (they are gone: the same).
    const go = async (seed) => {
      await p.evaluate((o) => {
        for (const k of Object.keys(localStorage)) if (/^starorg\.(cockpit\.display|telemetry\.display)/.test(k)) localStorage.removeItem(k);
        for (const [k, v] of Object.entries(o)) localStorage.setItem(k, v);
      }, seed);
      await p.reload();
      const click = async (name) => p.getByRole('button', { name, exact: true }).first().click();
      const said = [];
      for (let i = 0; i < 2; i++) {
        await click('Open cockpit');
        await p.getByRole('button', { name: 'Close cockpit', exact: true }).first().waitFor();
        await p.waitForTimeout(300);
        said.push(await p.getByText('The display opens with Full dashboard now').count());
        if (i === 0) await p.getByRole('button', { name: 'Dismiss' }).first().click().catch(() => {});
        await p.waitForTimeout(200);
        await click('Close cockpit');
        await p.getByRole('button', { name: 'Open cockpit', exact: true }).first().waitFor();
      }
      return { screen: await p.evaluate(() => localStorage.getItem('starorg.cockpit.display.design')), said };
    };
    const place = JSON.stringify({ width: 1200, height: 600, x: null, y: null, fullscreen: false, monitor: null });
    const SHOWN = 'starorg.telemetry.display.shown';
    const full = 'builtin-design-dashboard';
    const fresh = await go({});
    if (fresh.screen !== full || fresh.said[0]) throw new Error(`never opened: ${JSON.stringify(fresh)}`);
    const set = await go({ 'starorg.telemetry.display.window': place, 'starorg.telemetry.display.frame': 'borderless', 'starorg.telemetry.display.page': 'missions' });
    if (set.screen !== full || set.said[0]) throw new Error(`only set up, never opened: ${JSON.stringify(set)}`);
    const old = await go({ 'starorg.telemetry.display.window': place, [SHOWN]: 'missions' });
    if (old.screen !== full || old.said[0] !== 1) throw new Error(`a 1.x display: ${JSON.stringify(old)}`);
    const classic = await go({ [SHOWN]: 'cockpit', 'starorg.cockpit.display.chosen': '1' });
    if (classic.screen !== full || classic.said[0] !== 1 || classic.said[1]) throw new Error(`Classic pages picked: ${JSON.stringify(classic)}`);
    const mine = await go({ [SHOWN]: 'cockpit', 'starorg.cockpit.display.design': 'builtin-design-combat' });
    if (mine.screen !== 'builtin-design-combat' || mine.said.some(Boolean)) throw new Error(`a screen picked: ${JSON.stringify(mine)}`);
    await closeDisplays(p);
  }, '&telemetry=on'],
  // Display settings: "Place and destination", one switch per display, on by default.
  ['cockpit-display-places', 'tele-display', async (p) => {
    const row = p.locator('#display-places');
    await row.waitFor();
    const sw = row.getByRole('switch');
    if ((await sw.getAttribute('aria-checked')) !== 'true') throw new Error('not on by default');
    await sw.click();
    if ((await p.evaluate(() => localStorage.getItem('starorg.cockpit.display.places'))) !== '0') throw new Error('off is not stored for display 1');
    await p.getByLabel('Display these settings are for').getByRole('radio', { name: 'Display 2' }).click();
    if ((await sw.getAttribute('aria-checked')) !== 'true') throw new Error("display 2 follows display 1's switch");
    await p.getByLabel('Display these settings are for').getByRole('radio', { name: 'Display 1' }).click();
    if (await p.locator('#display-page, #display-actions').count()) throw new Error('the settings of the pages are still there');
    await row.scrollIntoViewIfNeeded();
  }, '&telemetry=on'],
  // A cockpit with the place, the destination and the climb for quantum travel (this PC's windows).
  ['cockpit-place', 'tele-screens', async (p) => {
    await p.getByRole('button', { name: 'Open Quantum travel on…' }).click();
    await p.getByRole('menuitem', { name: /^This window/ }).click();
    const full = p.getByRole('dialog', { name: 'Quantum travel, full window' });
    await full.locator('.cp').first().waitFor();
    await p.waitForTimeout(1500);
    const text = await full.innerText();
    console.log(`cockpit-place: ${JSON.stringify(text.replace(/\s+/g, ' ').slice(0, 400))}`);
    if (/Not shown here/.test(text)) throw new Error('a value of this PC reads "Not shown here"');
  }, '&telemetry=on'],
  // A set with paired phones and tablets: the editor, a result with a line that stopped, a build without LAN view.
  ['cockpit-devices-editor', 'tele-display', async (p) => {
    await p.getByRole('button', { name: 'New set' }).click();
    const d = p.getByRole('dialog', { name: 'New display set' });
    await d.getByLabel('Name').fill('Whole desk');
    const add = d.getByRole('button', { name: 'Add a phone or tablet' });
    await add.click();
    const screens = d.getByLabel('Cockpit of phone or tablet 1');
    if (await screens.locator('option', { hasText: 'Classic pages' }).count()) throw new Error('a device is offered the classic pages');
    await screens.selectOption({ label: 'Combat' });
    await add.click();
    if (await add.count()) throw new Error('a device is offered twice');
    await d.getByText('"Screens on this device" is off.').waitFor();
    await d.getByRole('button', { name: 'Turn on screens on Test phone' }).waitFor();
    const box = await d.boundingBox();
    if (box.y < 0 || box.y + box.height > p.viewportSize().height) throw new Error(`the editor leaves the window: ${JSON.stringify(box)}`);
  }, '&telemetry=on&lan=on'],
  ['cockpit-devices-turn-on', 'tele-display', async (p) => {
    await withSet(p, DEVICE_SET);
    await p.getByRole('button', { name: 'Edit Whole desk' }).click();
    const d = p.getByRole('dialog', { name: 'Edit Whole desk' });
    await d.getByRole('button', { name: 'Turn on screens on Test phone' }).click();
    await d.getByText('"Screens on this device" is off.').waitFor({ state: 'detached' });
    await d.getByRole('button', { name: 'Remove display 1' }).click();
    await d.getByRole('button', { name: 'Save' }).click();
    await p.getByRole('button', { name: 'Open Whole desk', exact: true }).first().click();
    await p.getByText(/Test tablet: Combat opens now\.\s*Test phone: Flight opens when it comes back\./).waitFor();
    // Devices only: nothing to close, the button sends again.
    await p.getByRole('button', { name: 'Open Whole desk' }).first().waitFor();
    await forgetDisplays(p);
  }, '&telemetry=on&lan=on'],
  ['cockpit-devices-result', 'tele-display', async (p) => {
    await withSet(p, DEVICE_SET);
    await p.getByRole('button', { name: 'Open Whole desk', exact: true }).first().click();
    const t = p.getByRole('alert').filter({ hasText: 'Whole desk: not every display opened' });
    await t.getByText(/Test tablet: Combat opens now\.\s*Test phone: "Screens on this device" is off\./).waitFor();
    await t.getByRole('button', { name: 'LAN view settings' }).waitFor();
    await p.getByLabel('Cockpit on display 1').waitFor();
    await closeDisplays(p);
  }, '&telemetry=on&lan=on'],
  ['cockpit-devices-menu', 'telemetry', async (p) => {
    await withSet(p, DEVICE_SET);
    await p.getByRole('button', { name: 'Pick a cockpit or a display set' }).click();
    await p.getByRole('menuitem', { name: /^Whole desk\s*1 display, 2 devices$/ }).waitFor();
    await p.getByRole('menuitem', { name: /^Tablets\s*1 device$/ }).waitFor();
    await forgetDisplays(p);
  }, '&telemetry=on&lan=on'],
  ['cockpit-devices-save', 'tele-display', async (p) => {
    // No display is open; the tablet has a screen set from the PC.
    await p.getByRole('button', { name: 'Save as a set' }).click();
    const d = p.getByRole('dialog', { name: 'New display set' });
    if ((await d.getByLabel('Device of phone or tablet 1').inputValue()) !== '0011223344556677') throw new Error('the tablet is not taken');
    if (await d.getByLabel('Cockpit of display 1').count()) throw new Error('a display that is not open');
  }, '&telemetry=on&lan=on'],
  ['cockpit-devices-no-lan', 'tele-display', async (p) => {
    await withSet(p, DEVICE_SET);
    await p.getByText(/Test tablet: Combat\. Not available: this build has no LAN view\./).waitFor();
    await p.getByRole('button', { name: 'Edit Whole desk' }).click();
    const d = p.getByRole('dialog', { name: 'Edit Whole desk' });
    if (await d.getByRole('button', { name: 'Add a phone or tablet' }).count()) throw new Error('devices are offered without LAN view');
    await d.getByRole('button', { name: 'Save' }).click();
    const kept = await p.evaluate(() => JSON.parse(localStorage.getItem('starorg.telemetry.displaySets')).sets[0].entries.length);
    if (kept !== 3) throw new Error(`${kept} lines kept`);
    await forgetDisplays(p);
  }, '&telemetry=on&lan=unavailable'],
  // "Follow what I'm doing" (src/lib/follow.ts): the switch on Cockpits > Display settings, turned on
  // with its details open; then the Live telemetry page following the mock's context walk
  // (`&context=walk`: on foot, then a ship at 15 s) from Actions back to Now. The switch and the
  // tab are put back after (the browser context is shared by the shots).
  ['cockpit-display-follow', 'tele-display', async (p) => {
    const row = p.locator('#display-follow');
    await row.scrollIntoViewIfNeeded();
    await row.getByRole('switch', { name: "Follow what I'm doing" }).click();
    await row.getByRole('button', { name: 'Details' }).click();
    if ((await p.evaluate(() => localStorage.getItem('starorg.telemetry.display.follow'))) !== '1') throw new Error('the switch was not saved');
    await p.waitForTimeout(200);
    await p.evaluate(() => localStorage.removeItem('starorg.telemetry.display.follow'));
  }, '&telemetry=on'],
  ['cockpit-live-follow', 'telemetry', async (p) => {
    await p.evaluate(() => {
      localStorage.setItem('starorg.telemetry.display.follow', '1');
      localStorage.setItem('starorg.telemetry.tab', 'actions');
    });
    await p.reload();
    await p.getByRole('tab', { name: /^Actions/, selected: true }).waitFor();
    await p.waitForTimeout(6000);
    if (!(await p.getByRole('tab', { name: /^Actions/, selected: true }).count())) throw new Error('a page just opened moved before the context changed');
    await p.getByRole('tab', { name: /^Now/, selected: true }).waitFor({ timeout: 15000 });
    await p.evaluate(() => {
      localStorage.removeItem('starorg.telemetry.display.follow');
      localStorage.setItem('starorg.telemetry.tab', 'now');
    });
  }, '&telemetry=missions&context=walk'],
  // The Game.log lines follow LAN view: the Events panel says paired devices can view it.
  ['cockpit-session-lan', 'tele-missions', async (p) => {
    await p.getByRole('tab', { name: /^Session/ }).click();
    await p.locator('[aria-labelledby="tele-events"]').getByText('LAN view is on: paired devices on your network can view it').waitFor();
    await p.waitForTimeout(300);
    // Below the sticky tab list and glance bar.
    await p.locator('[aria-labelledby="tele-events"]').evaluate((el) => {
      el.scrollIntoView({ block: 'start' });
      document.getElementById('main').scrollTop -= 120;
    });
  }, '&telemetry=missions&lan=on'],
  // The other page's dot beside the tabs (lib/telemetry.ts otherPageBadge): from Missions &
  // stats, the cockpit warnings of the mock's frames point back to Live telemetry (new Session
  // events and open contracts do the same from Live; the mock's Game.log view does not grow).
  ['cockpit-missions-other-page', 'tele-missions', async (p) => {
    await p.locator('[data-other-page="live"]').waitFor({ timeout: 25000 });
  }, '&telemetry=missions'],
  // "Follow what I'm doing" in Settings > Add-ons > Live telemetry (search finds it).
  ['settings-telemetry-follow', 'settings', async (p) => {
    await openPlugin(p, TELEMETRY, 'Cockpit display');
    const row = p.locator('#tele-follow');
    await row.waitFor();
    await row.evaluate((el) => {
      const m = document.getElementById('main');
      m.scrollTop += el.getBoundingClientRect().top - m.getBoundingClientRect().top - 200;
    });
  }, '&telemetry=on'],
  // Refinery orders card on the Mining tab (docs/plans/specs/refinery-orders.md): one READY, one
  // with its time up, two counting down; seeded in localStorage, then reloaded.
  ['mining-refinery', 'mining', async (p) => {
    await p.evaluate(() => {
      const now = Date.now();
      const o = (id, station, ores, note, left, state) => ({ id, station, ores, note, readyAtMs: now + left, createdMs: now - 3600000, state });
      localStorage.setItem('starorg.refinery.orders.v1', JSON.stringify([
        o('r1', 'Mock Station Two', 'Quantanium 24 SCU', 'Dinyx, fast', 2 * 3600000 + 5 * 60000, 'pending'),
        o('r2', 'Mock Station Two', 'Laranite 12 SCU', '', -60000, 'pending'),
        o('r3', 'Mock Refinery Station', 'Gold 8 SCU, Copper 30 SCU', 'Second run', -3600000, 'ready'),
        o('r4', 'Mock Station Three', 'Agricium 16 SCU', '', 14 * 60000 + 30000, 'pending'),
      ]));
    });
    await p.reload();
    await p.getByText('Refinery orders', { exact: true }).waitFor();
    for (const b of await p.getByRole('button', { name: 'Dismiss' }).all()) await b.click();
    await p.evaluate(() => document.getElementById('refinery-orders').scrollIntoView({ block: 'end' }));
  }],
  // The same with the game data read (the card under the Mining list and detail).
  ['mining-refinery-read', 'mining', async (p) => {
    await p.getByRole('button', { name: 'Read game data' }).click();
    await p.getByText(/mineable resources/).waitFor({ timeout: 20000 });
    await p.getByText('Refinery orders', { exact: true }).waitFor();
    for (const b of await p.getByRole('button', { name: 'Dismiss' }).all()) await b.click();
    await p.evaluate(() => document.getElementById('refinery-orders').scrollIntoView({ block: 'end' }));
  }],
  // Game data cached but read by another version of the app (a test build beside the installed
  // release): "needs reading again for this version", not "not read yet".
  ['commodities-outdated', 'commodities', async (p) => {
    await p.getByText('Game data of LIVE needs reading again for this version').waitFor();
  }, '&gamedata=outdated'],
  ['mining-outdated', 'mining', async (p) => {
    await p.getByText('Game data of LIVE needs reading again for this version').waitFor();
  }, '&gamedata=outdated'],
  ['settings-diagnostics', 'settings', async (p) => {
    await p.getByText('Default channel').waitFor();
    await p.locator('[data-cat="storage"]').click();
    await p.getByRole('button', { name: 'Run doctor' }).click();
    await p.getByText('Smart Citizen stamp in LIVE global.ini').waitFor();
    await p.evaluate(() => document.getElementById('diagnostics').scrollIntoView({ block: 'start' }));
  }],
  // The Trade log (a plugin, off by default): its page in each state, Clear's question and its settings.
  ['tradelog', 'trades', async (p) => p.locator('[data-trade]').first().waitFor(), '&tradelog=on'],
  ['tradelog-held', 'trades', async (p) => p.locator('[data-held]').scrollIntoViewIfNeeded(), '&tradelog=on'],
  // Every trade from last year: the dates have their year.
  ['tradelog-lastyear', 'trades', async (p) => {
    await p.clock.setFixedTime(new Date(2027, 0, 5));
    await p.reload();
    await p.locator('[data-trade]').first().waitFor();
    await p.locator('[data-trade]').first().scrollIntoViewIfNeeded();
  }, '&tradelog=on'],
  ['tradelog-filtered', 'trades', async (p) => {
    await p.getByRole('radio', { name: 'Sold' }).click();
    await p.getByLabel('Session').click();
    await p.getByRole('option').last().click();
    await p.getByText('1 of 9').waitFor();
  }, '&tradelog=on'],
  ['tradelog-older', 'trades', async (p) => {
    await p.getByRole('button', { name: 'Read older game logs' }).click();
    await p.getByText('could not be read').last().waitFor();
  }, '&tradelog=on'],
  ['tradelog-clear', 'trades', async (p) => {
    await p.getByRole('button', { name: 'Clear…' }).click();
    await p.getByRole('dialog').waitFor();
  }, '&tradelog=on'],
  ...['empty', 'nolog', 'nochannel', 'error'].map((state) => [`tradelog-${state}`, 'trades', async (p) => p.getByRole('heading', { name: /No trades yet|No trades to show|No game channel found/ }).waitFor(), `&tradelog=${state}`]),
  ['tradelog-reading', 'trades', async (p) => p.getByRole('progressbar', { name: 'Older game logs read' }).waitFor(), '&tradelog=reading'],
  ['tradelog-off', 'trades', async (p) => p.getByText('Trade log is off.').waitFor()],
  ['tradelog-settings', 'settings', async (p) => openPlugin(p, 'tools.starorg.tradelog'), '&tradelog=on'],
];

(async () => {
  const browser = await chromium.launch(process.env.CHROMIUM_PATH ? { executablePath: process.env.CHROMIUM_PATH } : {});
  const errors = [];
  const overflow = [];
  const prepFailed = [];
  const sizes = process.env.SIZES ? process.env.SIZES.split(",").map((s) => s.split("x").map(Number)) : [[1280, 800], [1200, 780], [1024, 700]];
  for (const [w, h] of sizes) {
    for (const theme of ['dark', 'light']) {
      const ctx = await browser.newContext({ viewport: { width: w, height: h }, colorScheme: theme, reducedMotion: 'reduce' });
      for (const [name, screen, prep, extra, collapsed] of shots) {
        if (only && !only.test(name)) continue;
        // The group pane exists from 1,000 px, the popover form below.
        if (name.startsWith('strings-groups') && name.endsWith('-narrow') !== w < 1000) continue;
        const page = await ctx.newPage();
        page.setDefaultTimeout(8000);
        await page.addInitScript((c) => {
          if (sessionStorage.getItem('shot')) return; // A reload in a prep step keeps what it set.
          sessionStorage.setItem('shot', '1');
          localStorage.setItem('starorg:sidebar', JSON.stringify({ w: 208, collapsed: c }));
          // Each shot starts from the default Settings tree (Game expanded).
          localStorage.removeItem('starorg:settings-tree');
          // Each shot starts from default Strings group prefs (the context is shared).
          for (const k of Object.keys(localStorage)) if (k.startsWith('starorg.strings.')) localStorage.removeItem(k);
        }, !!collapsed);
        const tag = `${name}-${theme}-${w}x${h}`;
        page.on('pageerror', (e) => errors.push(`${tag}: ${e.message}`));
        page.on('console', (m) => m.type() === 'error' && errors.push(`${tag} console: ${m.text()}`));
        await page.goto(`${BASE}?state=ready&screen=${screen}&theme=${theme}&delay=0${extra ?? ''}`);
        await page.waitForSelector('#page-title');
        try {
          await prep(page);
        } catch (e) {
          // A shot whose prep step threw shows the wrong state: the run fails (named below).
          prepFailed.push(`${tag}: prep failed: ${e.message.split('\n')[0]}`);
        }
        await page.waitForTimeout(350);
        // Horizontal overflow of the page or main column (responsive check).
        const o = await page.evaluate(() => {
          const m = document.getElementById('main');
          return { doc: document.documentElement.scrollWidth - innerWidth, main: m ? m.scrollWidth - m.clientWidth : 0 };
        });
        if (o.doc > 0 || o.main > 0) overflow.push(`${tag}: doc+${o.doc} main+${o.main}`);
        await page.screenshot({ path: `${OUT}/${tag}.png` });
        await page.close();
      }
      await ctx.close();
    }
  }
  await browser.close();
  console.log(errors.length ? errors.join('\n') : 'no page errors');
  console.log(overflow.length ? 'overflow:\n' + overflow.join('\n') : 'no horizontal overflow');
  if (prepFailed.length) {
    console.error(`${prepFailed.length} shot(s) failed their prep step:\n${prepFailed.join('\n')}`);
    process.exitCode = 1;
  }
})().catch((e) => {
  console.error(e);
  process.exit(1);
});
