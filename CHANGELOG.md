# Changelog

## [2.4.0](https://github.com/voidput/starorg-codex/compare/v2.3.0...v2.4.0) (2027-01-02)

## StarOrg Codex 2.4

Your settings, blueprints, ships, cockpits, backups and installed plugins stay as they are.

### New

- A plugin from a file is called by its own name, with the name you gave its maker beside it, instead of Private plugin 1. If an update changes the name, the review says so first.
- A plugin can work with a server of your own: you enter its address on the plugin's page. You can change or remove it there.
- Plugins from a file also work in the Microsoft Store version. Pick the `.zip` under Settings > Add-ons > Plugins. They come from other makers, and StarOrg does not check them.

- Two-way buttons for your cockpits: one key shows gear up or down, and a press does the other. In the Designer under Controls, for gear, lights, doors, shields, weapons and more.
- The game does not report doors, door locks and VTOL reliably. Their key shows what you last sent, and both choices until then.
- The ready-made gear, door and switch panels use the new buttons.

### Changed

- Opening doors, and turning shields or weapons off, takes a short hold on a two-way button.
- A button that changes with its state takes no press while that state is moving.

### For plugin makers

- Plugins made for 2.3 keep working. One that lets the user enter a server needs `min_app = "2.4.0"`. The guide "Plugins from a file" shows how.

### Fixed

- Linux: a newer D-Bus library without a known security fault.

### Features

* **cockpit:** two-way buttons show a switch's state and do the opposite ([c8b758b](https://github.com/voidput/starorg-codex/commit/c8b758bb9628006f4c4530ce36221cdaf0ee4fcf))
* plugins with their own name and server, and two-way cockpit buttons ([d5a8a7a](https://github.com/voidput/starorg-codex/commit/d5a8a7a570ff34eed59d40dcb50aab6ef4537bf3))
* **plugins:** private plugins show their own name and work in the Store version ([c263606](https://github.com/voidput/starorg-codex/commit/c2636066555f543ab8dc1372d131f08d596f6443))
* **plugins:** the user enters the server address of a private plugin ([3a47b99](https://github.com/voidput/starorg-codex/commit/3a47b99a2f45321d4c861f5814a1598220ed42d2))


### Bug Fixes

* clippy and the secret scan accept the cleaned-up plugin code ([2497195](https://github.com/voidput/starorg-codex/commit/2497195334704541c2bd2bcc72c6d47e6e3f431e))

## [2.3.0](https://github.com/voidput/starorg-codex/compare/v2.2.0...v2.3.0) (2026-12-31)

## StarOrg Codex 2.3

Your settings, blueprints, ships, cockpits and backups stay as they are. New plugins and switches start off.

**Two things to know before you update**

- The Telemetry relay left the app and returns as a separate plugin, which is not out yet. Sharing and See my team stop with this update. Your relay settings and sign-in stay on your PC, unused; 2.2 finds them if you go back. Team parts stay in your cockpits and say what they need.
- Going back to 2.2 later: export your cockpits and overlays first. Saving anything in the 2.2 Designer removes what only 2.3 knows from all of them: page groups, tabs, the header row, No box, pages after the tenth and displays after the third.

### New

- Plugins from a file: install a `.starorg` or `.zip` plugin that you or somebody you trust made, after one review. It runs in a sandbox and gets only what you allow. It can bring its own values, widgets, themes, cockpits and overlays. The guide "Plugins from a file" shows how to make one. Not in the Microsoft Store version.
- Setup asks which features you want, one step at a time, and can be opened again.
- Overlays made to play with: Visor, Dogfight, Turret, On foot and All round stand around the crosshair without boxes. Lower third is for a stream. No box works on any panel of your own overlay.
- Overlay designer: size a part by any side or corner.
- Everywhere, a cockpit whose main page follows what you do, with missions, stats, timers and session one press away.
- Cockpits: page groups, shared pages, tabs, wheel menus with pages, and small keys that switch features of the app.
- Readouts, gauges and lamps can work as buttons: tap, or push and hold.
- Ten instrument styles, speed and altitude walls, and two themes for OLED screens.
- Panels for turrets, contracts, the session, being on foot, and the server you are on. A countdown per shield face until it recharges.
- Up to six cockpit displays, and Open on lists your monitors by name.
- Search, sort and group the panels in the Designer.
- Global keys for the game overlay on Windows and Linux.
- Trade log plugin: what you bought and sold, with an estimated result.
- An assistant's cockpit draft shows live while it works, and you can comment on it.
- Keep screen on for a paired phone or tablet.

### Fixed

- Swiping to another page no longer presses a button, a hold or the Need help key.
- Setup switches off only what you untick, and Set up later keeps it closed.
- A screen reader's first press on a choice such as Off or Metrics counts.
- A hold sends nothing once All pages opens over its button.
- An overlay that shows only alerts no longer comes back empty after alt-tab.
- The tray greys out Game overlay when it cannot open, and says why.
- The Timers page reads again by itself after a fault.
- I am here stays after you arrive, so you can correct the position on the spot.
- Game settings copies: no "Game started" copy when the app opens during a game, and a restore that fails part way says which files stay.
- An overlay deleted in another window can be saved as a new one, and a name field can be emptied while you type.
- The Classic display pages are gone; displays that used one open a ready-made cockpit.

### Features

* **app:** flight bindings on the Joysticks page; cockpit guides in the overlay editor ([765eb5d](https://github.com/voidput/starorg-codex/commit/765eb5d946f541e816b62b3fd6856990bfa3bff4))
* **app:** global keys for the game overlay on Windows and Linux ([8155284](https://github.com/voidput/starorg-codex/commit/815528452cd91455bcd895e277a71e182159af91))
* **app:** install a plugin from a .starorg or .zip file after one yes, without Developer tools ([01d5ea9](https://github.com/voidput/starorg-codex/commit/01d5ea99d245aadcd183414931010023488085fd))
* **app:** one setup wizard that asks which features you want, and can be opened again ([ecf3600](https://github.com/voidput/starorg-codex/commit/ecf3600248e2e4958287a002d76edb87af2b0517))
* **app:** Trade log plugin: what you bought and sold, with an estimated trading result ([df3e620](https://github.com/voidput/starorg-codex/commit/df3e62009db6885cd5cde3415ebc293a406194fa))
* **cockpit:** app switches and one header row for all pages ([b250081](https://github.com/voidput/starorg-codex/commit/b2500815c0e9133716e3ddc7daec9b8d442cae4d))
* **cockpit:** app switches are small icon keys beside the page tabs, not a second row ([ec17c53](https://github.com/voidput/starorg-codex/commit/ec17c534f9c115e48263c5fb21b9da1afbe77769))
* **cockpit:** Everywhere, a cockpit whose main page follows what you do, with missions, stats, team, timers and session one press away ([efff314](https://github.com/voidput/starorg-codex/commit/efff314cfc4280ae84f432f47e7e9c14463f7704))
* **cockpit:** larger gun rows, contract lists on upright screens, no doubled cooldowns ([4e9ef3c](https://github.com/voidput/starorg-codex/commit/4e9ef3c86405907e25c973310310d98fa2a6657e))
* **cockpit:** places, emotes, climb height and hit effects on panels; Classic display pages removed ([ce21a6b](https://github.com/voidput/starorg-codex/commit/ce21a6b4cf9cde18f70150ea09a6ab21e5c90f59))
* **cockpit:** shield recharge countdown per face ([36e8481](https://github.com/voidput/starorg-codex/commit/36e84817e62de5a345ee74e9c76722864d714da4))
* **cockpit:** turret, contract, session and on-foot panels ([f430f42](https://github.com/voidput/starorg-codex/commit/f430f4250e16a0333ab60f886416c5e0b53fa152))
* **cockpit:** wheel menus with pages, groups and actions ([1359afc](https://github.com/voidput/starorg-codex/commit/1359afc7cd04565c13dc9bf3ae290678b738912f))
* **designer:** indicators that press: a tap or a push and hold on a readout, gauge, lamp and more ([c43f701](https://github.com/voidput/starorg-codex/commit/c43f70126c58820f8bd82a1aaaf38c9e86d6af0c))
* **designer:** page groups, shared pages, a page overview and tabs in one place ([6c94a83](https://github.com/voidput/starorg-codex/commit/6c94a83dc19c0c4b05876dbf47400284cc6f2fc6))
* **designer:** panel parts for the server you are on, and a Server info panel ([68cfb23](https://github.com/voidput/starorg-codex/commit/68cfb23f589b5444ff3ba1941f7958d54cae0d5a))
* **designer:** search, sort, filter and group the panels ([9d596b9](https://github.com/voidput/starorg-codex/commit/9d596b9f9b277e0c9d5019a1f5c39a448ac84d01))
* **designer:** ten instrument styles, speed and altitude walls, and sizing by any side ([b160258](https://github.com/voidput/starorg-codex/commit/b160258a12628f64e48ffb7f1d32bdae48b4794c))
* **designer:** two OLED themes, and fixes from the review of sizing and styles ([28adfab](https://github.com/voidput/starorg-codex/commit/28adfabc36c83d492be8c1a0fd0f5e5471149914))
* **designs:** follow an assistant's draft live, comment on it, show it on a display ([0407b41](https://github.com/voidput/starorg-codex/commit/0407b4106ac20f30600aff168d3725c3236f24f3))
* **displays:** up to six cockpit displays, and Open on lists the monitors by name ([77979d3](https://github.com/voidput/starorg-codex/commit/77979d36aa556cddf9902829a0b4ee0c07ec1133))
* **fleet:** starorg-codex://fleet/import fills in the fleet import ([9e62e84](https://github.com/voidput/starorg-codex/commit/9e62e84045931d546b81352610d2ec72ff56f285))
* **lan:** Keep screen on for a paired phone or tablet (2.3) ([34972bf](https://github.com/voidput/starorg-codex/commit/34972bfce5d698545b9eff54a836078d1cd3998a))
* **overlay:** No box for overlay parts, and six overlays made to play and stream with ([a20088d](https://github.com/voidput/starorg-codex/commit/a20088deedd02ccc6568462a71cef2d47d314721))
* **plugins:** links into a plugin and buttons out of it, declared, checked and asked for ([976a731](https://github.com/voidput/starorg-codex/commit/976a7318b7d53981d473e8a6c0aa7ee0521f15de))
* **plugins:** private plugins bring themes, widgets, screens, overlays, own live values and options ([cc9215d](https://github.com/voidput/starorg-codex/commit/cc9215d2e40f095be6a372366d57eaf2c50673f8))
* **plugins:** private plugins signed with a key of your own: install from a zip, sign-in, the Plugins page ([30ef900](https://github.com/voidput/starorg-codex/commit/30ef90073b5b17916c25c1fec25dca615097da78))
* **plugins:** repair a damaged plugin block list; Windows fixes and a CI step for the sandbox ([c67bb0e](https://github.com/voidput/starorg-codex/commit/c67bb0ed3abcc86e740542b36fe083bdce0f7ed7))
* **plugins:** sandbox engine, services, install, data and cockpit content ([4c963af](https://github.com/voidput/starorg-codex/commit/4c963af8c56421108c254c84ca71b00aecf31b16))
* **relay:** the relay can run as an installed plugin in the sandbox, behind the relay-plugin build feature ([42db373](https://github.com/voidput/starorg-codex/commit/42db373b8f620219b7e7eba4290a59a9457db200))
* **relay:** the telemetry relay leaves the default build and the Plugins list ([a2c8a56](https://github.com/voidput/starorg-codex/commit/a2c8a564db8a164cdcdb55fc5cb3d1bcfa5553e5))
* StarOrg Codex 2.3 ([f21265b](https://github.com/voidput/starorg-codex/commit/f21265b882f07126c87d438cd5f9a6eb82753a7f))
* **telemetry:** read commodity trades from Game.log, off until asked for ([ece0a07](https://github.com/voidput/starorg-codex/commit/ece0a07d59a4f5e553a836b11ad0a7e5dd228b31))
* **tools:** the packer writes a .starorg file with the maker's public key ([5571ddf](https://github.com/voidput/starorg-codex/commit/5571ddf03b6334aaa486c9ae656d24f2fba5c258))


### Bug Fixes

* **app:** a plugin that reads the log keeps it read with every window closed ([71949fa](https://github.com/voidput/starorg-codex/commit/71949fa5e69f72bb511245da29ca3cabe0cb6d29))
* **app:** blueprint import errors name no other tool; no negative circle in the ship display ([0ad6899](https://github.com/voidput/starorg-codex/commit/0ad6899b1cb870b94152e450dc3a29d50b03e80a))
* **app:** I am here after arriving, timers that read again after a fault, and the page on show in the menu ([da8bca7](https://github.com/voidput/starorg-codex/commit/da8bca778c7d92d2b43e7f33acfdb69db1b1ab61))
* **app:** Set up later keeps setup closed, and a screen reader's first press on a choice counts ([e19b118](https://github.com/voidput/starorg-codex/commit/e19b1180ae92c8455a184f8e2679ae57ce936b88))
* **app:** setup and the cockpit lists offer the relay only once its plugin is installed ([83a9841](https://github.com/voidput/starorg-codex/commit/83a9841a32f5ff055256580987828e3cc1b87888))
* **app:** the Windows build has no unused autostart text ([e0c28d6](https://github.com/voidput/starorg-codex/commit/e0c28d6eb789b5a91f79715afb8786ca54e82dc2))
* **cockpit:** a held key sends nothing once All pages opens over it, a drag on the small header keys presses nothing, and ready-made cockpits keep their eight emotes ([4a5b0a0](https://github.com/voidput/starorg-codex/commit/4a5b0a0c529bed2bf7849aa725d9007de99b2e09))
* **cockpit:** an interrupted slide on a wheel menu presses nothing, big rings lay out in bounded time, a blank label blocks Save ([d348bb3](https://github.com/voidput/starorg-codex/commit/d348bb373d026723ed9e531c0c35dc856fc12cb3))
* **cockpit:** contract and session lists say only what is known, and count contracts for the right session ([fad03f1](https://github.com/voidput/starorg-codex/commit/fad03f12b76d50f502fe7ef2fb6d3c16703645a5))
* **cockpit:** swiping a page never presses a held button or the Need help key ([df5b26d](https://github.com/voidput/starorg-codex/commit/df5b26d224a4dbf81bbbf10a601b5b5398abaa13))
* **cockpit:** switching something on from a display asks in the app, imports name app switches, the state shown is the real one ([d4411cb](https://github.com/voidput/starorg-codex/commit/d4411cb65a4701e4b2322d8bbc38cddb6f668d6b))
* **core:** build summaries outlive a schema that reads the same, and old folders in use are only to delete ([9995d6c](https://github.com/voidput/starorg-codex/commit/9995d6cf3691bc1e6961801883bccc008b135f6a))
* **designer:** a page swipe never presses an indicator, and fixes from the review ([09eb736](https://github.com/voidput/starorg-codex/commit/09eb736f0ec77095ebb3eb9bee5ec669739efc5c))
* **designer:** an overlay deleted in another window can be saved, empty name fields stay empty, no second copies from a pack ([b17c9a9](https://github.com/voidput/starorg-codex/commit/b17c9a9bb9b29141f59e700d709034a4baa747f0))
* **designer:** page groups and tabs, findings from the review ([4287d20](https://github.com/voidput/starorg-codex/commit/4287d204f4c37ca9baa2b5355472e920c45f4ace))
* findings of the 2.3 review of plugins from a file and setup ([a6422c0](https://github.com/voidput/starorg-codex/commit/a6422c03c8e76f2a516e2326a6da1e84c8a23909))
* **mcp:** the overlay guide stays within its size; the test knows thirteen overlays ([3a8f858](https://github.com/voidput/starorg-codex/commit/3a8f858775de27b4ccf06fe9d2701ae67b104517))
* **overlay:** a stopped overlay says so, no empty window after a short hide, and the tray greys out what a click cannot do ([2987062](https://github.com/voidput/starorg-codex/commit/29870629fbb55523822a134161a9558159dc72f0))
* **overlay:** the overlay pages no longer load tailwind-merge ([4976341](https://github.com/voidput/starorg-codex/commit/497634173b5902e848086fab803e304bd1ec41ef))
* **plugins:** a maker whose key was removed is not shown as a new one ([d5d5075](https://github.com/voidput/starorg-codex/commit/d5d50756319202265aef5d3d011ee9a641914922))
* **plugins:** plugin links show every value, never swap a question, and labels cannot pass as the app's own words ([445fdbd](https://github.com/voidput/starorg-codex/commit/445fdbd809428acadbf82ca8d649f46fdae6411e))
* **plugins:** the install review knows the contract and session lists ([acbefcc](https://github.com/voidput/starorg-codex/commit/acbefcc3bba8c13242db744e32c43da8f69b6f5a))
* **plugins:** the install review reads the same text as the designer, names every control and changed switch ([5941895](https://github.com/voidput/starorg-codex/commit/5941895e6ddb744ce284b63cd078b07fa2ce057c))
* **relay:** Need help asks for a sign-in only once the renewal failed ([5a67e63](https://github.com/voidput/starorg-codex/commit/5a67e632bd9800d67fbbe2cca7ee73215f99f506))
* **relay:** squads are counted over the whole room, not the 12 rows shown ([4c739e6](https://github.com/voidput/starorg-codex/commit/4c739e6f3a4ced7d409c5878fec86a082f8c572c))
* **relay:** team parts name the switch that is off, and say to share before a squad can show ([a9104b0](https://github.com/voidput/starorg-codex/commit/a9104b018433f6774aa7541ebf46ecef6949e5e6))
* **settings-backup:** a running game is no start, files left behind are said, and 2.2 copies list no shared folder ([bf86637](https://github.com/voidput/starorg-codex/commit/bf86637711409395a94f3a7380396feab2bef19a))
* **setup:** setup switches off only what the player unticks ([0eae62c](https://github.com/voidput/starorg-codex/commit/0eae62cb8999743d3ea305d1161dd81aee806053))


### Performance Improvements

* **overlay:** the game overlay page is 163 KB instead of 200 KB ([e9e58ce](https://github.com/voidput/starorg-codex/commit/e9e58ce11620590c2d8afe319648f2aa2e0e4857))

## [2.2.0](https://github.com/voidput/starorg-codex/compare/v2.1.1...v2.2.0) (2026-12-29)


### Features

* **app:** Classic pages are no longer offered ([1df695e](https://github.com/voidput/starorg-codex/commit/1df695e04345fc7a0083d01628ce00e5d1204ec0))
* **missions:** an optional [Ace] tag in contract titles ([f0da0b1](https://github.com/voidput/starorg-codex/commit/f0da0b18cc025c007af7629c080dc06eda8b52a4))


### Bug Fixes

* **app:** say that the game must be restarted after game actions are turned on ([1066b1f](https://github.com/voidput/starorg-codex/commit/1066b1f4c4e53834cd4f7d5a79f05007a9f50dea))
* **app:** the alert rules list stays open when a rule is switched off ([4eb5100](https://github.com/voidput/starorg-codex/commit/4eb51006d5a8dc3521d397fbfe61bd3918c505be))
* **blueprints:** match owned blueprints logged under another text mod's names ([dfc6e2e](https://github.com/voidput/starorg-codex/commit/dfc6e2e91d13354641c29af041ac9a99b08b50a0))
* **blueprints:** the import is called Import from files and lists what it reads ([ec42105](https://github.com/voidput/starorg-codex/commit/ec421059db7724a739a68f1e09d184bb426996ec))
* **designer:** a new seat does not flash the mining page ([20ddee9](https://github.com/voidput/starorg-codex/commit/20ddee9e4e87f2c88a20256205ea253eb745f857))
* **designer:** combat keys are squares in a place taller than wide ([6c6f02c](https://github.com/voidput/starorg-codex/commit/6c6f02c23b0b275ce4d737bda521583c3c95e4da))
* **designer:** the alert lights take the whole panel while no warning holds ([9fb0681](https://github.com/voidput/starorg-codex/commit/9fb06817e9040c9f32e056570bae4efa59b2b2f0))
* **designer:** the gunner and quantum pages fill their room ([028e552](https://github.com/voidput/starorg-codex/commit/028e55262132aab09e0a6491f97a81b0d66f2213))
* **gamedata:** count cargo grids a mounted item holds itself ([df12010](https://github.com/voidput/starorg-codex/commit/df12010066eae02ffa60c03a8f9c4aedb9e8acd3))

## [2.1.1](https://github.com/voidput/starorg-codex/compare/v2.1.0...v2.1.1) (2026-12-28)


### Bug Fixes

* **ships:** Match ships by hand offers every ship, the row's maker first ([a9b6a91](https://github.com/voidput/starorg-codex/commit/a9b6a915e59630aee4458184365d5d7a680a5c2f))
* **ships:** Match ships by hand offers every ship, the row's maker first ([cd7697a](https://github.com/voidput/starorg-codex/commit/cd7697a7ff659118fb6bde4be5c259114259f585))

## [2.1.0](https://github.com/voidput/starorg-codex/compare/v2.0.0...v2.1.0) (2026-12-28)


### Features

* 2.1: Ctrl+K search, mission places, sounds on paired devices, MCP recipes, Developer tools plugin ([a9dc7cb](https://github.com/voidput/starorg-codex/commit/a9dc7cb3abf4effcf8220c227d8ea06b0a93a280))
* 2.1: Team screen, seat-aware pages, Jump view, StarOrg Instrument look, game overlay, timers, settings backup ([7ca348b](https://github.com/voidput/starorg-codex/commit/7ca348b80b45d04f55435122680009c7c8c1d542))
* **app:** a corner scales an overlay part, text and all ([5c47ba1](https://github.com/voidput/starorg-codex/commit/5c47ba1e1e817026edb5133ae2b00f08cc603779))
* **app:** a large second screen is offered Full dashboard, and open screens have Full screen ([7f5c24f](https://github.com/voidput/starorg-codex/commit/7f5c24f00810dd10fb405ec0b3f2ee565b212b3b))
* **app:** a party list can leave you out ([52a9909](https://github.com/voidput/starorg-codex/commit/52a99097cc6704f318a58998bae3ce9717362822))
* **app:** a shop price change is one short figure on the patch card; docs say how both parts work ([dff78c1](https://github.com/voidput/starorg-codex/commit/dff78c19c21ab26fb441226b8fe0ec8123daae88))
* **app:** alert sounds on a paired device with its own volumes, Mute and Critical only ([a37dbe9](https://github.com/voidput/starorg-codex/commit/a37dbe9236572c81cbd1d42918219ea40cc48f3a))
* **app:** alert sounds on a paired device with its own volumes, Mute and Critical only ([a44502a](https://github.com/voidput/starorg-codex/commit/a44502a14cc9725d5e953b44268843f70c6551d1))
* **app:** cockpit page shell motion: drawers slide, tabs swap, warnings rise ([520c39d](https://github.com/voidput/starorg-codex/commit/520c39d3cd4a69eda08447f2e4fdd55778da72a4))
* **app:** commands for item Lab links, backlinks and the Ctrl+K search ([5955503](https://github.com/voidput/starorg-codex/commit/59555030f77d9fd83d50528914f5c6a2bb74f119))
* **app:** commands for item Lab links, backlinks and the Ctrl+K search ([3e8d264](https://github.com/voidput/starorg-codex/commit/3e8d264e91d42c06210aebb0a0046f6ce1726348))
* **app:** copy, keep and put back the game's settings files ([7727dfa](https://github.com/voidput/starorg-codex/commit/7727dfaedec0873ff3972163b579bfc107f86625))
* **app:** Ctrl+K finds ships, missions, blueprints, items and settings ([330c620](https://github.com/voidput/starorg-codex/commit/330c620ab61a06084743471131aebb5ef3a731da))
* **app:** Ctrl+K finds ships, missions, blueprints, items and settings ([444ba78](https://github.com/voidput/starorg-codex/commit/444ba782f9e834e8b4ce8f303059d98478d02cdc))
* **app:** Dumper's Repo upload over the site's API for approved apps ([6d25438](https://github.com/voidput/starorg-codex/commit/6d25438c7e01197b2f0bcc1a1f447c025c6a51d2))
* **app:** food and water, small, in the Vitals panel ([136dd0d](https://github.com/voidput/starorg-codex/commit/136dd0d575eedadb639b0d9e8fbbba4768102214))
* **app:** Game settings on the Backups screen, the restore dialog and the offer on Joysticks ([5e4d76e](https://github.com/voidput/starorg-codex/commit/5e4d76e5b53dc908572a81f1bc517cd356b61300))
* **app:** injuries in the cockpit and the Vitals panel ([361d8ce](https://github.com/voidput/starorg-codex/commit/361d8ce0a9138b49584f27f66c3841d6d37fbe3b))
* **app:** Open in Lab on items, Referenced by on Explorer records ([2820370](https://github.com/voidput/starorg-codex/commit/2820370d964f2760303e0e465766cbea8321543e))
* **app:** Open in Lab on items, Referenced by on Explorer records ([7caa5ce](https://github.com/voidput/starorg-codex/commit/7caa5ce00c61d1efc77494d314b710553359cc1c))
* **app:** patch_news command notes each build read and compares own ships and blueprints ([95c8b54](https://github.com/voidput/starorg-codex/commit/95c8b54a7f275b430752f3e92e23b2a9cbec52ed))
* **app:** Pilot essentials, a ready-made screen with only the must-haves ([1a1ec94](https://github.com/voidput/starorg-codex/commit/1a1ec948a014b8d5589b54029fae21c7c0324672))
* **app:** search finds Arrange on screen and Show in game ([4f15d11](https://github.com/voidput/starorg-codex/commit/4f15d11a7ed930309f1480c27ad5e3bac78af948))
* **app:** shell motion tokens, press and tab utilities, hand cursor on controls ([65c6014](https://github.com/voidput/starorg-codex/commit/65c601409ab64eae63612e8391dc135bd442de75))
* **app:** sidebar groups by task, with headings that fold ([621db9b](https://github.com/voidput/starorg-codex/commit/621db9b9ea2e1c676614e108cfa3ff1177a818a5))
* **app:** sidebar width limits follow the window; a cog in its foot opens Settings ([f0fe6d6](https://github.com/voidput/starorg-codex/commit/f0fe6d687815f8deee3e52f4f35dd6864aa32859))
* **app:** the Game overlay page, Show in game, quick settings and search ([6c2cea5](https://github.com/voidput/starorg-codex/commit/6c2cea51b1493583ce3ef7908dbfd36dcb39897d))
* **app:** the game overlay's host, settings, commands and --overlay ([252a976](https://github.com/voidput/starorg-codex/commit/252a976bff403b37b32d92d9a5fc8a43d9c05813))
* **app:** the game overlay's page, over the drawing the OBS design page uses ([bde9ed1](https://github.com/voidput/starorg-codex/commit/bde9ed13e30797cf0c83a30f852b43c5b7d988d9))
* **app:** the game overlay's window, over a fullscreen game and click-through ([efe9d0c](https://github.com/voidput/starorg-codex/commit/efe9d0c1f4bb7e8fb57ef74b0a0d400bb61b4547)), refs [#179](https://github.com/voidput/starorg-codex/issues/179)
* **app:** the host arranges the game overlay on screen ([bf93e6b](https://github.com/voidput/starorg-codex/commit/bf93e6b3dd462df4b86593d11f46dc2eca945728))
* **app:** the overlay's parts in groups that fold, with a search ([61f97ad](https://github.com/voidput/starorg-codex/commit/61f97ad6b19feee106d740a7d2ee3035a87dbe79))
* **app:** the Plugins list in two groups, StarOrg and other services ([7049572](https://github.com/voidput/starorg-codex/commit/704957207f574c113b65864af379055880d3e732))
* **app:** the Settings backup plugin and its commands ([6a5ac68](https://github.com/voidput/starorg-codex/commit/6a5ac68415bac107add6c986f7a78261fda1d82f))
* **app:** the Stream overlay page leads to the game overlay ([256ce18](https://github.com/voidput/starorg-codex/commit/256ce1821083a8f2b229060a84f0fe9347bba62e))
* **app:** Timers page under Game data ([e5d6e62](https://github.com/voidput/starorg-codex/commit/e5d6e62f5eb16b809ea290552c4f2231dd372247))
* **app:** two LAN view windows on one device each keep their own screen ([6e533b5](https://github.com/voidput/starorg-codex/commit/6e533b52d392b7a1c96aa3a75319a435592878ef))
* **app:** UI redesign for 2.2: top section tabs, scoped sidebar, Make/Arrange/Show, cockpit on Live telemetry ([84f826e](https://github.com/voidput/starorg-codex/commit/84f826e79e5e35a42656956868f1898fdece7e58))
* **app:** What changed this patch card on Home ([1231e42](https://github.com/voidput/starorg-codex/commit/1231e42e52455cf83c6e6d8042c375adc781961b))
* **bridge:** downed flag and last reported injuries on /api/medical ([23cdf24](https://github.com/voidput/starorg-codex/commit/23cdf24e684573a39462f3fa2dc7fec45ef5bc3e)), refs [#189](https://github.com/voidput/starorg-codex/issues/189)
* **cli:** patches check --strings runs every patch against the game's text ([d2a6583](https://github.com/voidput/starorg-codex/commit/d2a6583e692b884437d5b9d2ec89ae92f2705bd7))
* **core:** Lab links for missiles, armor and FPS weapons ([49dec02](https://github.com/voidput/starorg-codex/commit/49dec02347ec644a7c8ec572e70982f9388b8632))
* **core:** Lab links for missiles, armor and FPS weapons ([e9fee76](https://github.com/voidput/starorg-codex/commit/e9fee76b34bc21d08685ee330186e7f0483419ea))
* **core:** Lab map link to one surface site ([cac1acd](https://github.com/voidput/starorg-codex/commit/cac1acd801d6f2b8111cdfba9df7e9283bb86e61))
* **core:** one search index over ships, missions, blueprints and records ([2782ebc](https://github.com/voidput/starorg-codex/commit/2782ebc4fec4ed7a3eba97c6d7f98210fd95beb7))
* **core:** one search index over ships, missions, blueprints and records ([1922e8e](https://github.com/voidput/starorg-codex/commit/1922e8ec7f8d05df9b94c5fd2501c3dfa502d5d4))
* **core:** patch news report types read back from JSON ([f9cfc30](https://github.com/voidput/starorg-codex/commit/f9cfc30279b01359728fb3ca88f0888eccb8cee9))
* **core:** settings of the game overlay in config.toml [game_overlay] ([48caaa0](https://github.com/voidput/starorg-codex/commit/48caaa038f63027686f24e561173d07ee0c3f7a8))
* **designer:** a Body panel with a body figure, injuries per part from Game.log ([571adbc](https://github.com/voidput/starorg-codex/commit/571adbcd019b708829fb9b0d2054d9cbc8ffdd09))
* **designer:** a Jump view element and panel, the quantum trip as a picture ([bb81acb](https://github.com/voidput/starorg-codex/commit/bb81acbcb7b06a40d48f7be0e05ce0d4ed84a375))
* **designer:** a keycap key look, worn by StarOrg ([88636aa](https://github.com/voidput/starorg-codex/commit/88636aa074adfe5036c9e0c0990dbab5c8b3f694))
* **designer:** a panel can be for some seats only (pilot, gunner, crew) ([22fcfd5](https://github.com/voidput/starorg-codex/commit/22fcfd50a5b48dbddead497eea7d8f5c67801e30))
* **designer:** a Signals panel of large squad keys on the On foot screen ([9386d11](https://github.com/voidput/starorg-codex/commit/9386d112c2019bf678d1c1f4af75ecc9f9a93c29))
* **designer:** an overlay's canvas in the size of your monitor, up to 7680 each way ([c76ecfc](https://github.com/voidput/starorg-codex/commit/c76ecfc7062a3186c7bcad5e6b8b1eff05f8c675))
* **designer:** built-in key and flight panels are for the seat that uses them ([b4bd60c](https://github.com/voidput/starorg-codex/commit/b4bd60c36c640c60306eba3b2dfc660d40a2dc82))
* **designer:** cockpit panels move with meaning: values ease, states cross over, keys give ([868701c](https://github.com/voidput/starorg-codex/commit/868701c61ba54b3e636de8646c01b31d0810e2e5))
* **designer:** cockpit panels read refined: titles over a rule, one type scale, thin tracks, quiet trails ([d430dfb](https://github.com/voidput/starorg-codex/commit/d430dfb521dadf6e04a052aaa782fd7ba644f62d))
* **designer:** heading strip and planet radar, hidden until you show your position ([59c076f](https://github.com/voidput/starorg-codex/commit/59c076fe64941de023f2e22eae15aaa4580257f1))
* **designer:** overlay designs as a document of their own, read by TypeScript and Rust alike ([1d41de4](https://github.com/voidput/starorg-codex/commit/1d41de4676cd5ba707293bd451e5c7f428486bef))
* **designer:** panels read as instruments: recessed wells, leading caps, faces and detail ([1727a8b](https://github.com/voidput/starorg-codex/commit/1727a8baa55a946458873648dde18185d7da8bef))
* **designer:** party, fleet, target and need help parts for a panel ([3cd575d](https://github.com/voidput/starorg-codex/commit/3cd575df7c27cf5268ed4a3665445e65e480a864))
* **designer:** ready-made screens give each seat a page of its own ([9fc6842](https://github.com/voidput/starorg-codex/commit/9fc6842d38820f2cab101aa571dde2827cbd2df9))
* **designer:** share overlays by file, code and content pack ([e7d6399](https://github.com/voidput/starorg-codex/commit/e7d6399a127a8f01eaa5f3a33dd701ed65e66211))
* **designer:** Show in game in the overlay editor, saving first ([46c7f11](https://github.com/voidput/starorg-codex/commit/46c7f1169cbc9f62ec225da986cb3255f75dd12b))
* **designer:** squads in the party, strip and fleet, and a My squad part ([6b80488](https://github.com/voidput/starorg-codex/commit/6b80488fa6fdd79051b0dd6eec5965c5c1ed0966))
* **designer:** StarOrg Instrument design language, keycap buttons, bipolar instruments, and overlay UX ([7a78cca](https://github.com/voidput/starorg-codex/commit/7a78ccac535cfdb6a5a3e9351d2e730fa487b8ed))
* **designer:** team parts at every width, bright backdrops for the contact sheets ([62feef0](https://github.com/voidput/starorg-codex/commit/62feef099cc322269520147fff240585d4ac55f8))
* **designer:** the jump view sits in a recessed scope like the other faces ([fc35305](https://github.com/voidput/starorg-codex/commit/fc35305b323bcd7bd2561b10323310511a4327cb))
* **designer:** the Overlays tab, its editor and six ready-made overlays ([866dd14](https://github.com/voidput/starorg-codex/commit/866dd147f25910d5941c9547672bcf5c68cf217f))
* **designer:** the wheel drawn as one instrument, its hub says what a key is ([e05b245](https://github.com/voidput/starorg-codex/commit/e05b24561550ab1d01ba3e5f986881be51fb92e6))
* **designer:** Timers and Light at a place parts ([fd98714](https://github.com/voidput/starorg-codex/commit/fd987148da068e9914fd8d01944db7f5d5dfe545))
* **designer:** wheel keys are sectors of one ring, unrolled where it has no room ([946d822](https://github.com/voidput/starorg-codex/commit/946d822a8deb4489aab144d8083a3176515a0170))
* **dev:** dev deckmap, the ship deck map trial: decks by floor height, outlines, markers and item ports ([c04a299](https://github.com/voidput/starorg-codex/commit/c04a29954b9f685f7e37d3b39c83e6b729124b42))
* **dev:** the dev worker finds the records that name a record ([0462f09](https://github.com/voidput/starorg-codex/commit/0462f0905192b9ee0ff8b06c5322515711dd2ba3))
* **dev:** the dev worker finds the records that name a record ([23006c9](https://github.com/voidput/starorg-codex/commit/23006c9e7124bb89e3b88b0db9506dd64f4b9f87))
* **diff:** a schema correction between two builds is not a game change ([34785dc](https://github.com/voidput/starorg-codex/commit/34785dc97a58283924e7656d930c20f326c398a4))
* **display:** keys give under a finger, the chosen tab's fill fades over ([72767c4](https://github.com/voidput/starorg-codex/commit/72767c45d6145c40bfcfd9883a1709bf0093b4a9))
* **game-overlay:** KWin tells which window is in front on KDE Plasma (Wayland) ([b366a48](https://github.com/voidput/starorg-codex/commit/b366a48c211aa23d11d9826e1c9953c2dcdba4d9))
* **game-overlay:** only while the game is in front, on Linux too ([c947920](https://github.com/voidput/starorg-codex/commit/c94792083227f219b5cc610947dd7d611c68771a))
* **gamedata:** locally extracted datasets carry _schema, without changing any cache key ([4a44d45](https://github.com/voidput/starorg-codex/commit/4a44d452627b86bb39e76ff1c48e29700db2c8d9))
* **gamedata:** recipe slots, materials and recorded quality values of a blueprint ([125a8cc](https://github.com/voidput/starorg-codex/commit/125a8cc2f4b9190cd5b6e670b543ea96e1f060af))
* **gamedata:** recipe slots, materials and recorded quality values of a blueprint ([3214357](https://github.com/voidput/starorg-codex/commit/321435777fc0708497a5bf437825c6b8ca1dc80a))
* **lan:** a paired device can fetch the alert sounds the PC uses ([cd99409](https://github.com/voidput/starorg-codex/commit/cd99409ea0255e9fafe58e8b5458cf0aa2414588))
* **lan:** a paired device can fetch the alert sounds the PC uses ([634650b](https://github.com/voidput/starorg-codex/commit/634650b41e30ae3ad8c361d9237266f755b4aef7))
* **lan:** phone page states say themselves, banners drop in and leave ([a076568](https://github.com/voidput/starorg-codex/commit/a07656885ee2bba69be71d74af892ecd73fb0526))
* **mcp:** an assistant designs overlays for over the game too ([2dc6933](https://github.com/voidput/starorg-codex/commit/2dc6933123daab18ee87f3b158bac401678def67))
* **mcp:** an assistant drafts stream overlays with the same tools ([029d23f](https://github.com/voidput/starorg-codex/commit/029d23fc8eb9bc8e0abd82881e38ac9926cd2890))
* **mcp:** blueprint and wikelo tools, readable diffs of both datasets ([574b095](https://github.com/voidput/starorg-codex/commit/574b09567fc53b12e43653bd79a8324246962dff))
* **mcp:** blueprint and wikelo tools, readable diffs of both datasets ([22fa1a0](https://github.com/voidput/starorg-codex/commit/22fa1a08b09ade1e81373c2093fcb5c1e9c79101))
* **mcp:** site tool for the surface sites of the Lab map ([15cf24a](https://github.com/voidput/starorg-codex/commit/15cf24a3bb0a1588c77a3a246d5cf83f79793ef9))
* **nav:** guidance stops by itself near the place; the distance is a plugin choice ([41c9b5a](https://github.com/voidput/starorg-codex/commit/41c9b5ae6ea8a8affce5aad930efd768a5a97c1e))
* **nav:** live guidance to one destination from fixes and telemetry ([7c7bba9](https://github.com/voidput/starorg-codex/commit/7c7bba97450e3c9f1371885ec428e55298f5a053))
* **nav:** the heading strip, a way to a place and the planet radar over the game ([afe1ef6](https://github.com/voidput/starorg-codex/commit/afe1ef60a1709cde25aa1990170b0a8888f727f1))
* **nav:** the Navigation plugin reads /showlocation from the clipboard and guides ([0755cff](https://github.com/voidput/starorg-codex/commit/0755cff45c19b40c5bda9e7c1f0ff7d743b6c915))
* **nav:** the way to a place on the Navigation page, with I am here ([7093ba5](https://github.com/voidput/starorg-codex/commit/7093ba54c1097125ca0bc4f750636c9b74bff786))
* **overlay:** a panel source shows teammates only with its own switch, never where they are ([a0103cc](https://github.com/voidput/starorg-codex/commit/a0103cc1387939cb43e347dac6b695a5f6f27434))
* **overlay:** Arrange on screen, the page over the game and the app's buttons ([52d038e](https://github.com/voidput/starorg-codex/commit/52d038ed472893a5c153d1217e1ad6c95c5082bb))
* **overlay:** Build on screen plates, handles and guides come in, a dropped part settles ([ec010b7](https://github.com/voidput/starorg-codex/commit/ec010b71b469ab86c70f8b6d7b43438711b36c73))
* **overlay:** Build on screen: add, set, copy, order and remove parts over the game ([a4a0e47](https://github.com/voidput/starorg-codex/commit/a4a0e47231964782b36150f4b2dfcc6702be1aa6))
* **overlay:** meters carry a leading cap, critical cards a still hazard edge ([720af9e](https://github.com/voidput/starorg-codex/commit/720af9e53acd4d8d35ca733df71450d3c33259d1))
* **overlay:** over the game the way waits for a destination and the radar for a fix ([09e9527](https://github.com/voidput/starorg-codex/commit/09e9527582acfcf2f38a729befe085553167cf4e))
* **overlay:** serve a whole overlay design as one Browser Source ([a01e188](https://github.com/voidput/starorg-codex/commit/a01e1884359ba4b823903d7d89914cd2cc5f4bad))
* **overlay:** stream overlay values ease to new readings, alert cards stack without jumping ([6d77ad5](https://github.com/voidput/starorg-codex/commit/6d77ad53d8a960e8706e17b8739ffae7ba84b520))
* **overlay:** the arranging contract on the page's side, and a mock that plays it ([03c54fa](https://github.com/voidput/starorg-codex/commit/03c54fadeeac337fa941b5316ca5353f9a676971))
* **overlay:** the Parts list and the Build on screen drawer leave out parts that cannot work now ([2f904c8](https://github.com/voidput/starorg-codex/commit/2f904c88d4ef133ac22fd4c29ff4d0ae8d504c19))
* **overlay:** the ready-made overlays follow the same needs ([a0d4072](https://github.com/voidput/starorg-codex/commit/a0d40720d5336c6b35a52ff41e58434f105bf0af))
* **overlay:** what a part needs before it is offered: a relay room or Navigation on ([01616a2](https://github.com/voidput/starorg-codex/commit/01616a261c49dc1990c2da115bcf41ee6b7f517f))
* **patch-news:** the build before comes from an older cache entry; UEX shop prices are compared ([b8049ba](https://github.com/voidput/starorg-codex/commit/b8049ba9728b2afc15a611d94e4e4221db0b62c9))
* **patches:** private patch repos with a fine-grained access token, back from feat/patch-repos-and-legacy ([d6a7df6](https://github.com/voidput/starorg-codex/commit/d6a7df6fc29fb16502e50624094d57b8dddfa681))
* **patches:** Test a private repo's access token; tests for redirects, redaction and the CLI ([099a5da](https://github.com/voidput/starorg-codex/commit/099a5dab6b523d60d1e8a6afa961edc072ea498b))
* **plugin-api:** built-in permissions user-folder and pick-folder ([21ba6e6](https://github.com/voidput/starorg-codex/commit/21ba6e657003d1d54c72cfbd441f5f6cfc9d6306))
* **plugin-host:** a plugin is first or third party ([2d31f26](https://github.com/voidput/starorg-codex/commit/2d31f2617464293c0a2d05280c9f91475d75c76d))
* **plugin-host:** a screen capability, never for third parties and for nobody yet (T19) ([f5d4f08](https://github.com/voidput/starorg-codex/commit/f5d4f087abfd0b74800a2fd7223db16f85f768e3))
* **plugins:** Dumper's Repo is a built-in plugin under Add-ons ([3721519](https://github.com/voidput/starorg-codex/commit/37215190268fe712290eb510cdd58f1da965152f))
* **relay:** ask before rejoining the last room, and leave it when the game is closed ([bcb7228](https://github.com/voidput/starorg-codex/commit/bcb7228c473f86f88e23ed490b1341d6c64ff1e1))
* **relay:** check the room for real on relays with room ids ([4298de9](https://github.com/voidput/starorg-codex/commit/4298de99359758b620dc25819a56961eced26365))
* **relay:** read the room's squads into the team model ([fad7587](https://github.com/voidput/starorg-codex/commit/fad7587b4c71dec74456696709b0bc818622a7cf))
* **relay:** receive the room by allowlist: publish, publish and receive, view ([0e8a90d](https://github.com/voidput/starorg-codex/commit/0e8a90d1b13a6fad946cb76bb6286a109fd83663))
* **relay:** See my team in the app: receive mode, life state, need help ([2c9b397](https://github.com/voidput/starorg-codex/commit/2c9b3975333599693b07e39549c8778afcb6cb59))
* **relay:** See my team switch in the relay settings, own status apart from sharing ([43d081c](https://github.com/voidput/starorg-codex/commit/43d081c8d55d67d813f6f27c096e8411d838b338))
* **relay:** streams and paired devices get no teammates' parts ([6a6abbc](https://github.com/voidput/starorg-codex/commit/6a6abbccc34be50cc0740f4e9fd20ebaf638520c))
* **signals:** catalogue version 7, the light at the destination and the timers ([82cae48](https://github.com/voidput/starorg-codex/commit/82cae4837f5fdc6aa720e49201c2a56821280db0))
* **signals:** nav.* signals for the way to a destination ([713cc00](https://github.com/voidput/starorg-codex/commit/713cc00e9ac3bac322a66932a4cb4a945d429d53))
* **telemetry:** an alert says apart whether the PC plays its sound ([aeeddd0](https://github.com/voidput/starorg-codex/commit/aeeddd04f57e965f445a566881cd17121136ea59))
* **telemetry:** an alert says apart whether the PC plays its sound ([0f9b6f7](https://github.com/voidput/starorg-codex/commit/0f9b6f7c7a0e7a05d75d147fe797e6745786e55f))
* **telemetry:** injuries from Game.log's HUD notices ([1016010](https://github.com/voidput/starorg-codex/commit/10160103b8bf521a7a3eee06052d6de7d6b55ed1))
* **timers:** timers.* and nav.sun* published on the signal bus ([6fd85d1](https://github.com/voidput/starorg-codex/commit/6fd85d1b2b8ba2abc76d0af59e9d47df7700cfc2))
* **tray:** Game overlay in the tray menu; the icon is there while the overlay is on ([65b877f](https://github.com/voidput/starorg-codex/commit/65b877fa61a68e0c4bfe3f7eb466f2a5cfaa7133))


### Bug Fixes

* **app:** a first launch by --overlay opens no window over the game ([a353f7d](https://github.com/voidput/starorg-codex/commit/a353f7d2deb15a2877fda02e64435087710b6695))
* **app:** a game record picked in Ctrl+K opens in the Explorer ([910d27b](https://github.com/voidput/starorg-codex/commit/910d27b245549dbdfe26d18947af9aff735ec9a3))
* **app:** a game record picked in Ctrl+K opens in the Explorer ([f3e2400](https://github.com/voidput/starorg-codex/commit/f3e2400c9ea5cede5acb83ee2865ff588adda94a))
* **app:** a loot item picked in Ctrl+K shows even when its sources are switched off ([06b2533](https://github.com/voidput/starorg-codex/commit/06b2533146167c5067b187fac2f1426be6f482a3))
* **app:** a loot item picked in Ctrl+K shows even when its sources are switched off ([7c30310](https://github.com/voidput/starorg-codex/commit/7c30310a68b8110671d3017d66d18f76cf58f878))
* **app:** a paired device's own sound never waits on a stalled request, and a muted tab leaves an alert to another ([7b747ec](https://github.com/voidput/starorg-codex/commit/7b747eca6e53fb53fe6328a535a375cc04240210))
* **app:** a paired device's own sound never waits on a stalled request, and a muted tab leaves an alert to another ([3aa6386](https://github.com/voidput/starorg-codex/commit/3aa6386751d051482d85833c10a7e1bf114df16e))
* **app:** a plugin with only choices shows no "All off" options summary ([6878ced](https://github.com/voidput/starorg-codex/commit/6878ceddd5c3b1f41404a12388ce93a9b3b9215b))
* **app:** a row with only a price change has no empty gap before its figure ([a681633](https://github.com/voidput/starorg-codex/commit/a6816336ca9c3b7d5c535d30493804d394bf5299))
* **app:** a tap on the cockpit display leaves the game in control on Windows ([97f38c6](https://github.com/voidput/starorg-codex/commit/97f38c6e19b47fb9327ed91973ec50f431460e1a))
* **app:** a tap on the cockpit display leaves the game in control on Windows ([64a03c7](https://github.com/voidput/starorg-codex/commit/64a03c7b52b48ef2cc74684f1e995e71387fee5d))
* **app:** arranging ends cleanly, and the screen-fit choice is a picture of the monitor ([16379bb](https://github.com/voidput/starorg-codex/commit/16379bb3fa9f3f0244c9010111ba23b06b99d048))
* **app:** Ctrl+K drops the last channel's hits when the channel changes ([c129176](https://github.com/voidput/starorg-codex/commit/c129176a74008c805bf45c926247a4445e339ccc))
* **app:** Ctrl+K drops the last channel's hits when the channel changes ([160dfd8](https://github.com/voidput/starorg-codex/commit/160dfd849df5c1988893147e901d82ccf34fc95d))
* **app:** KDE Wayland on NVIDIA also turns the DMA-BUF renderer off, against a window that goes black ([1e8515d](https://github.com/voidput/starorg-codex/commit/1e8515d3d02b503df16992a0a002cf9567d7f938))
* **app:** paths in the app's texts name the new sidebar groups ([3bb265d](https://github.com/voidput/starorg-codex/commit/3bb265d41bf37c5157f6dce845e7864b7d85e75a))
* **app:** settings are read again when the host moves Dumper's Repo's switch ([c2d59b5](https://github.com/voidput/starorg-codex/commit/c2d59b5d301ec6afaf86beb966037e0cd4bc0a55))
* **app:** sidebar width out of range clamps; a drag ends when its handle goes away ([d6aa48b](https://github.com/voidput/starorg-codex/commit/d6aa48b92c0bdd99c4a1b5ae2e3eca284e3a2aa4))
* **app:** stop at start when old settings were never moved, instead of starting empty ([f6ba42c](https://github.com/voidput/starorg-codex/commit/f6ba42ce1b77ed1931876035a2ae13c8086aeb70))
* **app:** team parts draw nothing over the game and on a stream while the team is empty ([c4bd019](https://github.com/voidput/starorg-codex/commit/c4bd01994746474ca0b265385ae27f9f5c4bea13))
* **app:** the AppImage carries GStreamer's plugins, so its sounds play ([308e2b9](https://github.com/voidput/starorg-codex/commit/308e2b914a613ab4df7448f619810565e7b96f64))
* **app:** the big gauge fill loses the cap that shrank with the level ([3d0d4e3](https://github.com/voidput/starorg-codex/commit/3d0d4e38291e3959444a1986eb0ac47074eabfe9))
* **app:** the game overlay survives a lost monitor, a fault and a damaged file ([432d5ad](https://github.com/voidput/starorg-codex/commit/432d5ad057e128b4bea73174a0dcfbb202be846c))
* **app:** the Launch hooks card says what install and remove really did ([83d5735](https://github.com/voidput/starorg-codex/commit/83d573512498681b4ba158747e57571bf5100452))
* **app:** the live overlay is not drawn under the arranging copy ([44bcb46](https://github.com/voidput/starorg-codex/commit/44bcb46ca1ee96897c99ae44119dd0ed62c81e7e))
* **app:** the main monitor is the desktop's own on Wayland, not the first in the list ([5bb24e8](https://github.com/voidput/starorg-codex/commit/5bb24e85a087a85fd59ba3c1e37aec4e57d35f85))
* **app:** the page header's status row wraps instead of running off the left edge ([dd19bcc](https://github.com/voidput/starorg-codex/commit/dd19bcc8979e64948c4d74abbacc24c0e57180d1))
* **app:** the scoped sidebar's keys never land on its hidden heading ([1c30734](https://github.com/voidput/starorg-codex/commit/1c3073446e6f7aa980614fe1f975eed18b4fbd87))
* **app:** the settings list scrolls by itself, apart from the settings beside it ([8c458ad](https://github.com/voidput/starorg-codex/commit/8c458addb2c266266c3fcc9b15e715d07b8442c5))
* **app:** the top bar's groups are worked out after the screen they read ([f8ab2be](https://github.com/voidput/starorg-codex/commit/f8ab2be7c20205dab6df27d402b821325d0da9ed))
* **app:** Timers says an offset replaces the correction, and locks its controls for a newer file ([3c3fb82](https://github.com/voidput/starorg-codex/commit/3c3fb8272c40d494445f706aa768d7c5f97df3dc))
* **blueprints:** read a Received Blueprint notice broken over several log lines ([5a38a74](https://github.com/voidput/starorg-codex/commit/5a38a74aa006dd135a422302ae5d403c1c430883)), refs [#188](https://github.com/voidput/starorg-codex/issues/188)
* **cli:** hooks import OBTAIN_LATER again; tests for item-fact warnings and the General preview ([7e258f0](https://github.com/voidput/starorg-codex/commit/7e258f014a010f197b42dcbb99f7c982de288d9f))
* **designer:** a call for help on a stream leaves the place empty, not "Place not known" ([e58c992](https://github.com/voidput/starorg-codex/commit/e58c992dc45cd1cb43645fc3399445166930eb6f))
* **designer:** a keycap keeps its button's size, its face from the key's fill ([6176674](https://github.com/voidput/starorg-codex/commit/617667456be4fbaf77459817d302c2fb723fca81))
* **designer:** a list of levels fits its cell, so the last bars are not cut ([4ae5bf4](https://github.com/voidput/starorg-codex/commit/4ae5bf4a030927f61f465bdd00f8effa9ecd7de3))
* **designer:** a missile lock reads the missile lamp, so it stays said after an evaded missile ([926682b](https://github.com/voidput/starorg-codex/commit/926682bdd4b127c3b57d05e665c0a43bde8fee6a))
* **designer:** a missile lock reads the missile lamp, so it stays said after an evaded missile ([86fd3cf](https://github.com/voidput/starorg-codex/commit/86fd3cfde4601ef6dc3b57237e1d80528b4965d0))
* **designer:** a spooled, aligned drive reads Jump ready; warnings name the alert and what to do ([e81df4f](https://github.com/voidput/starorg-codex/commit/e81df4fb30669e8feb29f7c08476725c23252bc5))
* **designer:** a team key cannot be selected in WebKitGTK either ([a110674](https://github.com/voidput/starorg-codex/commit/a11067492569dddceb0c3a00dea29df7ff2f44c2))
* **designer:** a wheel with no room for its names on the ring lays its keys in a grid ([7092ee1](https://github.com/voidput/starorg-codex/commit/7092ee169ba5005a29b030cb85d405a6de92443a))
* **designer:** a wheel's names go to the plain face where the wide one would set them under 11 px ([3cc1d10](https://github.com/voidput/starorg-codex/commit/3cc1d10ad101de5caf8e84a358c0aa1e53b68a68))
* **designer:** an old panel's STALE tag goes under a title it would cut ([e778939](https://github.com/voidput/starorg-codex/commit/e77893973252dd9554060f68df8f1eb7ccf7170d))
* **designer:** bipolar tones, title notch room, stale wash, maker alert rail, hazard switch ([0016990](https://github.com/voidput/starorg-codex/commit/00169909ee3c47af546addbd71495ee022daeabc))
* **designer:** Body panel says Freezing and Overheating like the warning line, lists parts as words when too small for tiers, fills its last row ([f038927](https://github.com/voidput/starorg-codex/commit/f038927da02d555f63193df61ff9cecc0f8d0702))
* **designer:** Body, Vitals, Food and drink and Quantum read whole at their smallest ([2c592c2](https://github.com/voidput/starorg-codex/commit/2c592c27064ad408bf022c9cc51f64a49856f0ba))
* **designer:** both wheels are six rows at least ([074d069](https://github.com/voidput/starorg-codex/commit/074d0690868b06876f6484a80873811e81923f8f))
* **designer:** Contract, compact gives Cooldown a column more ([50ddaee](https://github.com/voidput/starorg-codex/commit/50ddaee8c7ef6b17539b59bebcee5eaa5d01b324))
* **designer:** critique fixes on the UI pass: figure classes, stepped levels, legible stale panels, keys that fit, On foot figure panel ([8732b60](https://github.com/voidput/starorg-codex/commit/8732b60d4201e0a6f73e8a63dd4ff2919993a0b8))
* **designer:** Emote wheel is six columns at least ([fa8c0c5](https://github.com/voidput/starorg-codex/commit/fa8c0c5b4cc906aef0f18c453b5bb009b2862ed4))
* **designer:** food and drink bars and the injury line keep their type on small screens ([d267066](https://github.com/voidput/starorg-codex/commit/d26706630cbe0fc20fb6ff3fd74d35d2ce45bb6b))
* **designer:** Landing, Vehicle lamps, Alerts large and Link minimums hold their names at 11 px ([6c92760](https://github.com/voidput/starorg-codex/commit/6c927600aa41045da85a5006f3388b06dbfcf78b))
* **designer:** minimums and the upright Shields that keep names whole in the page's own cells ([ac36957](https://github.com/voidput/starorg-codex/commit/ac36957bfd057fe672ccd2738d38320c4e6ec9b4))
* **designer:** My squad only lists nobody on a stream, never the whole room ([dc7b7ff](https://github.com/voidput/starorg-codex/commit/dc7b7fff12a3faba02e798d5b9b8673c39f98075))
* **designer:** no per-squad numbers when the room has more than the 12 rows handed on ([120530b](https://github.com/voidput/starorg-codex/commit/120530b26bfca1e4ec9b34bc4a1b46ff390d9811))
* **designer:** OBS dialog says a canvas size or sound change needs Add to OBS again ([3895441](https://github.com/voidput/starorg-codex/commit/3895441ad663bf956f6baf72d694c760afca9b45))
* **designer:** On foot reads at phone and column sizes ([8c7008e](https://github.com/voidput/starorg-codex/commit/8c7008e328b08f696a0f86fe44e8a0e223a108fa))
* **designer:** ready-made colours start where the alert rules fire ([c8a9a12](https://github.com/voidput/starorg-codex/commit/c8a9a126493059016bab210acb3901ee2ffc37b6))
* **designer:** ready-made panels say what is so outside their moment ([9f9f624](https://github.com/voidput/starorg-codex/commit/9f9f624d03be6366f61e226fb1a8857228260cd5))
* **designer:** say which alerts an overlay design shows ([8da352a](https://github.com/voidput/starorg-codex/commit/8da352a1396d32634629d7bc9477ae95c9eb86a8))
* **designer:** seat pages read whole on an upright phone ([15567cf](https://github.com/voidput/starorg-codex/commit/15567cf8b187e48aa5b2c78f7435c6658ef7af08))
* **designer:** Show in game with Live telemetry off says it shows only as a preview ([57270c2](https://github.com/voidput/starorg-codex/commit/57270c2c502816e213f59f46a2aabeaadefb4a91))
* **designer:** Signals is eight by three at least, in two rows on a wide tile ([8d74081](https://github.com/voidput/starorg-codex/commit/8d74081500b1032f2bb2e9cc169dfd2873b8a04a))
* **designer:** Tactical MFD drops heading and fuel from the end of its page ([54ddf12](https://github.com/voidput/starorg-codex/commit/54ddf123a9efba8c03073abc1ec4ef0048bedc0d))
* **designer:** Tactical MFD reads on an upright phone; Aboard puts the jump view in the big place ([76562e8](https://github.com/voidput/starorg-codex/commit/76562e8e0b9e80b17a8858bcfa8930f9be641fe0))
* **designer:** Tactical MFD shows another seat the jump view and the contract ([dd0c694](https://github.com/voidput/starorg-codex/commit/dd0c694e97b84b78e3f40f40d69988508ef44934))
* **designer:** team bars keep the look's segments; values follow at an even speed; a lamp on a limit washes once ([0f795da](https://github.com/voidput/starorg-codex/commit/0f795da5e999b9a27c9bc10f15e59fa249710348))
* **designer:** text cannot be selected while dragging in Build on screen in WebKitGTK either ([3822191](https://github.com/voidput/starorg-codex/commit/38221914bdc54f5c83e2e320b8808b95d86e4ba1))
* **designer:** the look sample moves the real signals, the backdrop hint fits every backdrop, a look pick leaves no stray key ([47126de](https://github.com/voidput/starorg-codex/commit/47126de915e446bc5e3a505497ce16147c548dfd))
* **designer:** the Team parts say where they show ([b2afecf](https://github.com/voidput/starorg-codex/commit/b2afecf392c1d554f6e5332d0bf93a9b1cc73992))
* **designer:** the warning line is bare and thin again; jump checks and compact rows rebalanced ([3a9edf1](https://github.com/voidput/starorg-codex/commit/3a9edf179dea048df157306294493bd983b651be))
* **designer:** Undo of a deleted overlay never overwrites one that took its place ([a6a88fa](https://github.com/voidput/starorg-codex/commit/a6a88fa910f4ddf33869a509568ef1f0445f8bd6))
* **designer:** Vitals, Body and Food and drink read whole at their usual size on a tablet and a phone ([b6cb101](https://github.com/voidput/starorg-codex/commit/b6cb10124c45d105ede558327e691eaf1a111c0a))
* **dev:** deck map cuts decks from walkable floor peaks, one marker per object ([c429f60](https://github.com/voidput/starorg-codex/commit/c429f60494730a11a279b62f79d4e16975666992))
* **dev:** deck map memory guard from the Carrack's measured peak, _GS hint for renamed ships ([b77cc6b](https://github.com/voidput/starorg-codex/commit/b77cc6b07b68c2434b914c47dbf40e0da1116bfc))
* **display:** strip reads at arm's length, stale state never reads live, one leave timing ([baf211d](https://github.com/voidput/starorg-codex/commit/baf211de50b5af3969d47b694dd9975f7bbab3e1))
* **dumpers:** turning the plugin off mid-run stops the remaining uploads ([958670c](https://github.com/voidput/starorg-codex/commit/958670c7ceff81b163df9d01c10dc69bec417342))
* **hooks:** a block from before 0.3 no longer claims starorg-strings is gone ([d3d8d5d](https://github.com/voidput/starorg-codex/commit/d3d8d5dd5d60d61035999ff01d028abfdceb456a))
* **jump:** a resting drive is idle whatever calibration reading is left over ([3ea3c71](https://github.com/voidput/starorg-codex/commit/3ea3c7149adfe07d73b4cb7701293635cf6631f2))
* **jump:** the trace goes on from the reading after the view stood still ([bc8d82d](https://github.com/voidput/starorg-codex/commit/bc8d82de14a0a8e1f3fae705bfc325df8b77bd39))
* **lan:** a bar's bipolar option reaches paired displays ([2fde57b](https://github.com/voidput/starorg-codex/commit/2fde57b2944d5a917ada0a225723a6cd7209522a))
* **lan:** the panel field test knows the options only team parts have ([796cfe0](https://github.com/voidput/starorg-codex/commit/796cfe06c34c5a44a9f4ad666e3059569c9845a7))
* **mcp:** a team part's size is no text size in the draft check ([7855c4e](https://github.com/voidput/starorg-codex/commit/7855c4ec1f4570160b5879b9924d8849e4cb54d1))
* **mcp:** site answers what its words match, in any case, with or without the channel ([84409e9](https://github.com/voidput/starorg-codex/commit/84409e9e7911cf37e5c07b21defff80be873836b))
* **mcp:** the design guide's ready-made overlays match the Mining overlay ([38ef796](https://github.com/voidput/starorg-codex/commit/38ef79605e5c9dd1a52c25d38d1291231c24572e))
* **mcp:** the draft check's advice for overlays has a name the CLI-and-MCP test allows ([01a4be1](https://github.com/voidput/starorg-codex/commit/01a4be1505343ad2963b125609b7f9bf3d588feb))
* **mcp:** whole hand-in lists, no near-miss hand-ins, flagged trades stay out ([82f5c39](https://github.com/voidput/starorg-codex/commit/82f5c3974195ab4c3432df3ccbcd86b548483f35))
* **mcp:** whole hand-in lists, no near-miss hand-ins, flagged trades stay out ([089ff1a](https://github.com/voidput/starorg-codex/commit/089ff1af793305ab86d2f24916a9d5296ce41bc6))
* **nav:** "You are there" is 500 m again; the stop distance only ends guidance ([2322703](https://github.com/voidput/starorg-codex/commit/2322703e00792c5359a98d691868d132acaa695c))
* **nav:** a pasted /showlocation line is looked up in every star system ([98956c1](https://github.com/voidput/starorg-codex/commit/98956c11de6f4bbf191b42d231e425477e1547f0))
* **nav:** after arriving, Guidance says how to correct the position ([db3e55d](https://github.com/voidput/starorg-codex/commit/db3e55dcd347b204abd557146e5891c71bd5adb9))
* **nav:** an estimate keeps its "≈" on every surface and a small radar says when it is stale ([9dfe1d5](https://github.com/voidput/starorg-codex/commit/9dfe1d54c02653b60354aef68d82939002010946))
* **nav:** bearings and heading publish 0 instead of 360 ([525f5f7](https://github.com/voidput/starorg-codex/commit/525f5f707180bbb8017d56e4d8efa2e368ad89c1))
* **overlay:** alert cards keep both moves, leave from their place; arcs step ([4f67440](https://github.com/voidput/starorg-codex/commit/4f6744041e0606ea6c186a2d5c4ea7a9b3ce6f51))
* **overlay:** over the game a hidden position draws nothing; the hint names its switch ([24778ad](https://github.com/voidput/starorg-codex/commit/24778ad3923050b853bdc3768896022944b4a695))
* **overlay:** the game overlay keeps the position the app sends ([5fcf704](https://github.com/voidput/starorg-codex/commit/5fcf704e93918681bcdf25a239daa8629fbee256))
* **overlay:** the Test alert link needs an overlay that shows alerts, as the button does ([1e8ed88](https://github.com/voidput/starorg-codex/commit/1e8ed88351e25bb8b8459138d1589272e2feecea))
* **overlay:** without page logic an overlay shows its first page ([3675fa7](https://github.com/voidput/starorg-codex/commit/3675fa7a5a8b72918e2b7c0f4a9962284382a6e2))
* **panels:** a slide cut short by a hair's reading no longer snaps to its end ([4eea608](https://github.com/voidput/starorg-codex/commit/4eea60819e02bcf8c0ca857f038c0e428fcc2682))
* **panels:** calm words too long for a narrow line take two rows ([6ab6ff6](https://github.com/voidput/starorg-codex/commit/6ab6ff67ae969dece1262c7c84ff4b15a1c3bb7d))
* **panels:** caps and arcs follow a level to and from empty ([92c9ca1](https://github.com/voidput/starorg-codex/commit/92c9ca111854ec05817e1d5e289477b4cf8635d7))
* **patch-news:** a cache entry of a schema that summarises the same still stands in as the build before ([789c831](https://github.com/voidput/starorg-codex/commit/789c831150992623aa5359a3d133ce834a7bd66c))
* **patch-news:** game data cached in another schema is not the build before ([7b1aa7c](https://github.com/voidput/starorg-codex/commit/7b1aa7c31425f35e350eac6514e9712e548fce01))
* **patch-news:** Home answers from the summary file at start; a failed note is not retried ([fd6ae85](https://github.com/voidput/starorg-codex/commit/fd6ae85901edc0b90d006fb569ce051687881491))
* **patch-news:** missions that award a blueprint are kept by record, not by title ([9dfd181](https://github.com/voidput/starorg-codex/commit/9dfd1818c85966af283f0c63e6ffd5b6a150afb1))
* **patch-news:** recipe parts of one label are numbered by what they ask for, not by place ([607e8f6](https://github.com/voidput/starorg-codex/commit/607e8f60213c52501e0796eb157e21961520606c))
* **patches:** a locked keyring never blocks removing a public repo ([4eceafc](https://github.com/voidput/starorg-codex/commit/4eceafc59ddae7bfc36e6c1bf054c86e235c0500))
* **patches:** a private repo's download folder is owner-only on Unix ([d169fbf](https://github.com/voidput/starorg-codex/commit/d169fbf084d56ab43e453f78dbf8a83513ee0557))
* **patches:** a token given at Fetch waits for its Add only, and not for long ([808eeca](https://github.com/voidput/starorg-codex/commit/808eecab818ba7c913c35855c919c70d58508b8a))
* **patches:** a token problem marks the token field, and the Add row says private repos work ([82e39f0](https://github.com/voidput/starorg-codex/commit/82e39f0064d067e30bc125eabfb022fa97144ead))
* **patches:** a transport holding a token asks only its API host ([29fcb59](https://github.com/voidput/starorg-codex/commit/29fcb59418f3d101dd94513644765c6ce21b8f7b))
* **patches:** a waiting token belongs to its own Fetch and the commit it showed ([4d71d4a](https://github.com/voidput/starorg-codex/commit/4d71d4afb8da1085d45936e55fd538b817069d60))
* **patches:** an address error never repeats a token pasted into it ([89d4d49](https://github.com/voidput/starorg-codex/commit/89d4d491f032bd47a13d6827b312453515eb231c))
* **patches:** name the Windows test switch so clippy takes it ([e68562b](https://github.com/voidput/starorg-codex/commit/e68562b133d412d843328de41c4cdac55cd4276d))
* **patches:** no access token left that no entry names ([7ef239c](https://github.com/voidput/starorg-codex/commit/7ef239c924b7c0eeb781cbce3a2b22c113fea4c1))
* **patches:** on Windows a patch repo token is never written to the fallback file ([72a581e](https://github.com/voidput/starorg-codex/commit/72a581ec64f10c33e61f8978346494557ae244bc))
* **patches:** Test checks it is the repository that was added ([c8c77b7](https://github.com/voidput/starorg-codex/commit/c8c77b7a5ee057af2053c081ed29d2a8ae760075))
* **patches:** token fields of requests are never serialized ([bcd6071](https://github.com/voidput/starorg-codex/commit/bcd6071cf06d7ea62b17891e7f80693a87738ece))
* **plugins:** a choice saved first keeps a plugin's legacy switches ([351941a](https://github.com/voidput/starorg-codex/commit/351941a4e6b6e9789d1331137af5947b15c6d46a))
* **plugins:** an unreadable config.toml is not re-read on every option call ([8f29dfe](https://github.com/voidput/starorg-codex/commit/8f29dfeb11de7ffb68cde13e50ccc2da7b65098d))
* **plugins:** Dumper's Repo's switch fails plainly without the backend ([7f598f7](https://github.com/voidput/starorg-codex/commit/7f598f72bf1e219358d8f1d887b0141b54fade2e))
* **relay:** one frame at health 0 is not down, and a member cannot keep the alert sounding ([3b893e5](https://github.com/voidput/starorg-codex/commit/3b893e527de741ce22509291a7e9525306e3ac4a))
* **relay:** teammates go stale and leave on time while the connection is lost ([c9c07c5](https://github.com/voidput/starorg-codex/commit/c9c07c53d576dc03099a83a779c0c37e73af4bcd))
* **render:** a panel alone at its usual and its smallest size on every screen, in the page's own cells ([3dfe362](https://github.com/voidput/starorg-codex/commit/3dfe362a6fdd1a2b7853a2db36370c0f127bb2a6))
* **render:** an upright phone's usual and smallest tiles move to --cells every ([b55161c](https://github.com/voidput/starorg-codex/commit/b55161ce4e0d27bcf709b6a5741c4620ff263611))
* **render:** the phone tile of a panel is never under the panel's smallest height ([27c9ddd](https://github.com/voidput/starorg-codex/commit/27c9ddda496a69cb2b9318327f7284f1ba005949))
* **render:** three code scanning findings in the jump view and the motion film ([064b2fa](https://github.com/voidput/starorg-codex/commit/064b2faf26728e8494c6492e7374482d6c077d2a))
* **scripts:** the motion film escapes a selector it writes into page code; an unused test helper goes ([b6a671b](https://github.com/voidput/starorg-codex/commit/b6a671bcbf8315099c3e9cbc158f43bb32756c03))
* **scripts:** the relay-ask render filter is plain text, and a signal cell is set once ([d7d37b4](https://github.com/voidput/starorg-codex/commit/d7d37b4d9195ff20cf9e092aef5aac6b0976ee7f))
* **settings-backup:** a copy run registers only an install it copies from ([94450df](https://github.com/voidput/starorg-codex/commit/94450df62239d21c6e4c67840f2192234a2cb800))
* **settings-backup:** no exit copy until the game was seen running once ([5e1f8a4](https://github.com/voidput/starorg-codex/commit/5e1f8a4257a00b5f7afaefc6a74603938d8904a5))
* **settings-backup:** one shared wait for files held open, then one retry pass ([ed82dd5](https://github.com/voidput/starorg-codex/commit/ed82dd5c5159907534f2496762729e5beacb24fe))
* **settings-backup:** refuse every app folder as the second-copy folder ([7ddcc9d](https://github.com/voidput/starorg-codex/commit/7ddcc9dafa21b050288e79ebfc88f8272d862397))
* **settings-backup:** restore into a channel whose user folder links to another drive ([e057476](https://github.com/voidput/starorg-codex/commit/e057476ef67577ba7d4863131b79bbc6c04b01aa))
* **settings-backup:** say when a restored USER.cfg lacks the language line ([1076eb0](https://github.com/voidput/starorg-codex/commit/1076eb02f9206701db4c19b831dfa2553f503004))
* **telemetry:** timer alerts keep sounding when Notifications is not In app + sound ([71dae8f](https://github.com/voidput/starorg-codex/commit/71dae8fa9fdaa803e17c39a3272fafb81ef0e2c6))
* **timers:** an offset at the ends of i64 is refused, never a panic ([79d250d](https://github.com/voidput/starorg-codex/commit/79d250d1131a4c66c1254cce16e8ebbe67e1d676))
* **timers:** timer alerts carry the fields the 2.2 alerts have ([3525958](https://github.com/voidput/starorg-codex/commit/352595891f12961ab3136e01c6d8e24460bf493d))


### Performance Improvements

* **app:** no panel animation runs without end in the game overlay ([9473f89](https://github.com/voidput/starorg-codex/commit/9473f89990727710a8089e8469162690a8cd96be))


### Reverts

* **patches:** private patch repos leave this branch; they are planned for 2.3 ([40c47d5](https://github.com/voidput/starorg-codex/commit/40c47d578e08790888518cc03e77f14cc549b939))

## [2.0.0](https://github.com/voidput/starorg-codex/compare/v1.13.0...v2.0.0) (2026-12-25)

## StarOrg Codex 2.0

Your settings, blueprints, ships and backups stay as they are. Nothing new is switched on.

### New

- Plugins: Live telemetry, the telemetry bridge, the telemetry relay, Joystick slots and the local MCP server each have one switch and a page of their own under Settings > Add-ons > Plugins. What is off leaves the rest of the app.
- Ready-made screens: Full dashboard (it follows what you do), Pocket for a phone, Flight, Landing, Combat, Gunner, Quantum, Ship systems, Ground vehicle, Mining, Missions, Controls pad, On foot, and Session and server. Open one as it is, or duplicate it and change it.
- Cockpits: one page to open a cockpit in a window of its own, in this window or on a paired phone. Up to three displays, each with its own. A display set opens them all on their monitors in one click, and sets the cockpit of your paired phones and tablets.
- Themes: dress a whole cockpit in one of ten themes, most with several colours, from Cockpits, for each display or on a phone. Every ready-made cockpit now comes in one that suits it.
- Looks for 17 ship makers: a screen can take the colours of the ship you fly.
- Designer: make your own panels and screens from live values, with your own colours and rules, for a second monitor, a tablet or a touch strip. Show a screen in the app or on a display, or use a panel as an OBS overlay.
- Screens on a phone or tablet: a device you paired over LAN view can show the ready-made screens and your own in its browser. Devices paired before 2.0 need Screens on this device turned on; keys press only while Allow actions is on. Each device has a cockpit screen of its own: pick it on the device, or for it on the PC.
- To build with: rings and bars, a dial, jump steps, progress, a chart, a banner, a clock and a view of your ship; buttons that show their state, on/off switches, a mode selector, a stepper and page buttons; and templates to start from.
- Packs: add sounds, looks, panels and whole screens from a file you got from someone, and make a pack of your own. A pack is data only: nothing in it runs.
- Telemetry relay: share the live data you choose with a relay your team runs. Off until you turn the plugin on, set it up and start sharing.
- Stream overlay: Add to OBS makes the Browser Source for you, and the overlay can play your alert sounds.
- Game.log events: panels, alert sounds and overlays can react to what the game writes to its log, such as a contract done or a blueprint received. You can watch for up to eight texts of your own.
- Joystick slots (experimental, off): shows which stick the game has in which slot, and what to do when they moved. It only reads; it never changes your binds.
- Mining: type the number your scanner shows over a rock and see which rocks it can be, how many, and what they can hold.
- Guns by name: the cockpit and the Combat and Gunner screens list your guns, each ready, not ready or off.
- Helmet key: where the last reading says the air is not breathable, it warns you and asks before it presses.
- Local MCP server: many wrong answers are fixed. You can ask for a ship by its name and where to buy one, and ask about contracts and what they need, reputation, crafted stats, plants and travel.
- Alerts in words: the display, a phone's cockpit screen and Cockpit view in full window name an alert when it fires, for a few seconds.
- Two new alerts: Pull up (sinking fast close to the ground with the gear up; not yet tried in flight) and High heart rate (off until you turn it on).
- Hold to switch off: on cockpit screens, turning off shields, weapons or G-safe, and opening or unlocking doors, takes a 0.6 second hold.
- Full dashboard and Pocket show peak G and the coupled, G-safe and ESP state while you fly.
- Blueprints: a note says that some you own may be missing, because the app finds them in the game's logs and old logs can be gone. Open such a blueprint and press "I own this" to add it by hand, so its contracts get [Owned].
- WHERE TO GET lines on about 125 more armour and clothing items. Home asks to re-apply once for this.

### Where things moved

- The sidebar has a Cockpit group: Live telemetry, Sharing (programs on this PC, team relay, phone or tablet), Stream overlay and Cockpits (with the Designer). With Live telemetry off it is one entry.
- The telemetry display is a cockpit display now: Open telemetry display is Open cockpit. It opens Full dashboard once, and says so if you used the display before; the pages it had are Classic pages, last in the menu beside the button. What you pick after that stays. Its monitor, mode and the rest are in Cockpits > Display settings.
- The local MCP server moved from Settings > Advanced to Settings > Add-ons > Plugins.
- Live telemetry's settings moved to its page under Plugins. LAN view has its own place in Settings. The stream overlay for OBS has its own page in the sidebar.
- A HOTFIX channel with the same version as LIVE is hidden. Show older channels in Settings > Game brings it back.

### Good to know

- Sharing with a relay is off after the update, also if a 1.x build of yours had it on. The app asks once whether to start it again. Your sign-in, password and choices are kept.
- Whoever runs the relay and everyone in the room can read what you share, your Discord user id and the name the relay shows. Other players' names, your wallet and ids are never sent.
- Going back to 1.x works. Panels, screens and packs stay on disk and show again in 2.0.
- Voice packs, alerts and everything you set in Live telemetry are kept.

### ⚠ BREAKING CHANGES

* **plugins:** plugin ids are tools.starorg.*; com.voidput.* ids are refused for anything not compiled in.

### Features

* **app:** "I own this" on a blueprint, with Remove and Undo ([54cf96a](https://github.com/voidput/starorg-codex/commit/54cf96a3a88904da29790aa766579986001f52af))
* **app:** a HOTFIX that is the same version as LIVE is hidden ([de7b74a](https://github.com/voidput/starorg-codex/commit/de7b74a7eac453668690224504523fb565b09bc2))
* **app:** a one-time "What is new in 2.0" on Home after an update; the MCP page starts with its address; no doubled titles under Sharing ([dd4bb08](https://github.com/voidput/starorg-codex/commit/dd4bb08ef87136e8370c961ac8ef4829198ba05d))
* **app:** a rule's own sound can be a bundled voice pack's recorded line ([f900e8b](https://github.com/voidput/starorg-codex/commit/f900e8b21e005efc3bd061464343b8c20dc201fa))
* **app:** a theme for a whole cockpit, picked on Cockpits, per display and on a phone; looks can have several accents ([2e11cea](https://github.com/voidput/starorg-codex/commit/2e11cea61a823c0d3663deec5031078cf6e688b1))
* **app:** alert sounds in the stream overlay and Add to OBS on its card ([d6c6144](https://github.com/voidput/starorg-codex/commit/d6c6144104ae4a835af03123c966810bb6d74277))
* **app:** an obs-websocket v5 client that adds the overlay's Browser Source ([5ffe764](https://github.com/voidput/starorg-codex/commit/5ffe764b05aa9a769473a15613a5ae7fe770b34a))
* **app:** choose a device's cockpit screen in its row ([3ace37a](https://github.com/voidput/starorg-codex/commit/3ace37a9f64c5044ab9a9389a9b6432a5b82b6f8))
* **app:** Cockpit &gt; Designer (Panels, Looks, Screens) and Cockpit view, replacing the preview card ([304f6ab](https://github.com/voidput/starorg-codex/commit/304f6abe190443837502e06832d3801a006ecc8c))
* **app:** Cockpit view holds the stream, says when panels do not fit; narrow-window and wording fixes ([d85ea8d](https://github.com/voidput/starorg-codex/commit/d85ea8dfcaa120e770006d7b9dd2d30363c6e9ae))
* **app:** cockpit_layouts_get and cockpit_layouts_save over cockpit-layouts.json ([c1fc563](https://github.com/voidput/starorg-codex/commit/c1fc563b9e97227392e54f528555c6a3c2635d68))
* **app:** Custom panels (preview) card on the Live telemetry screen ([e0b922d](https://github.com/voidput/starorg-codex/commit/e0b922d217b0f0b7826cb07a621461a430531365))
* **app:** device lights contract, real and mock backends, the devices switch and the virpil feature ([185de55](https://github.com/voidput/starorg-codex/commit/185de5508ff2ccd9a729c14371eb729d823ce3fb))
* **app:** each overlay gets its own Browser Source in OBS ([85908bc](https://github.com/voidput/starorg-codex/commit/85908bceb5b5c8865db26525711e6b926cb23118))
* **app:** each ready-made cockpit comes in a theme that suits it and no longer turns with the ship ([0bcefb4](https://github.com/voidput/starorg-codex/commit/0bcefb42aa728fe8f379360da15d1671d6ae3def))
* **app:** Game log watches in Settings, and Session, Recent events and Log watches panels ([9d21f23](https://github.com/voidput/starorg-codex/commit/9d21f23b95cc5a307801af7186d60029893ad23c))
* **app:** Joysticks page in the Cockpit tree and Joystick slots in Settings ([b5d7074](https://github.com/voidput/starorg-codex/commit/b5d70748735180f5b096d08c0e19ba1a49268994))
* **app:** light layout files and copying lights from another channel ([8589b82](https://github.com/voidput/starorg-codex/commit/8589b827ff18a5da5df1986dafe8b028bf334088))
* **app:** one Cockpits page; Open cockpit opens Full dashboard the first time ([9f5ee42](https://github.com/voidput/starorg-codex/commit/9f5ee42bc158ee4a274a5e7ece6dca584ca8aebe))
* **app:** paired phones and tablets as lines of a display set ([6177c89](https://github.com/voidput/starorg-codex/commit/6177c89b7d98f68baf2cbea88b4a85f0be6d271a))
* **app:** PluginOff and PluginSection, one line for a plugin that is off and a closed section for its settings ([1c8ce77](https://github.com/voidput/starorg-codex/commit/1c8ce776881c6f81c8e57d64ffc8e1464d5790f1))
* **app:** Plugins and Packs share the Settings &gt; Add-ons page ([00cc6ae](https://github.com/voidput/starorg-codex/commit/00cc6ae468d8fe85e6267a0175062da8984e799b))
* **app:** Plugins card in Settings &gt; Advanced with both confirms and the activity list (2.x H12) ([166506f](https://github.com/voidput/starorg-codex/commit/166506f559ea89f6ccac7f79334f2dd9740a4384))
* **app:** Settings &gt; Add-ons with the Packs section and Export a pack (2.x K1) ([1e0e33d](https://github.com/voidput/starorg-codex/commit/1e0e33dfef9bb791003afdf5fac0eb918f3b817f))
* **app:** Settings lists the plugins as a tree, each with a page of its own settings in closed sections ([57553ef](https://github.com/voidput/starorg-codex/commit/57553efc31f192128c8b3b6d6fa457e50c32cc2e))
* **app:** several telemetry displays and display sets ([fbfd94f](https://github.com/voidput/starorg-codex/commit/fbfd94f666b540e8fee425e5ce84932ffa986bab))
* **app:** starorg-codex://open links open a screen with its search filled ([da82a7e](https://github.com/voidput/starorg-codex/commit/da82a7e68339e3133615ac082b77e6c881ed9048))
* **app:** telemetry_signals serves the bus's plain signal values to the webview ([0b665f6](https://github.com/voidput/starorg-codex/commit/0b665f62a0c513a16813c50f993a9da8e480547d))
* **app:** ten cockpit themes in three or four colours each ([3182d25](https://github.com/voidput/starorg-codex/commit/3182d25b7e48f4450f7003a608ef650069695e5d))
* **app:** The Butler, Pirate Captain and Surfer Dude speak every alert, and every full pack says Quantum available ([8d3c8fd](https://github.com/voidput/starorg-codex/commit/8d3c8fd66721390fd11137de3c467d2998649680))
* **app:** the Cockpit group is a small tree; Sharing and Screens are pages of their own, each way of sharing has its page ([54641eb](https://github.com/voidput/starorg-codex/commit/54641eb6c7ee7d79a7f565257b4b14c042a6d861))
* **app:** the Devices screen with one-click bind, Test, the rule editor, options and every state ([fbe948e](https://github.com/voidput/starorg-codex/commit/fbe948ed73c154a84b1c0dab0c1918ee6ab49c0f))
* **app:** the local MCP server lives in its Plugins row only ([4e0485b](https://github.com/voidput/starorg-codex/commit/4e0485bdf3c765c59b0c232a7d113109375d7512))
* **app:** the Screens page also lists the screens of packs ([243b64d](https://github.com/voidput/starorg-codex/commit/243b64d493e379befe0ac87c2edb2e44d9f9c9a6))
* **app:** the stream overlay has its own page in the sidebar, out of Settings ([f4c77ad](https://github.com/voidput/starorg-codex/commit/f4c77ade8aba67cc583023c5d5722bb5336e6c10))
* **app:** with a plugin off its parts elsewhere are gone or one line; LAN view and the overlay show their switch alone while off ([a336175](https://github.com/voidput/starorg-codex/commit/a33617582873dcb73e50667db292c85be2856efc))
* **blueprints:** mark a blueprint as owned by hand ([454ec64](https://github.com/voidput/starorg-codex/commit/454ec64bbb13fbf515762c9f584aa03573db63cc))
* **blueprints:** say that owned blueprints can be missing when old game logs are gone ([1ca9010](https://github.com/voidput/starorg-codex/commit/1ca901019dc61fae422317159e07e36197850590))
* **blueprints:** the [Owned] settings say why an owned blueprint can lack the tag ([f76480b](https://github.com/voidput/starorg-codex/commit/f76480b15f38f722074384aa88ecd70147eba7b7))
* **cockpit:** pure page grid engine (collides, move, resize, compact, clampToRange, reflow, firstFree) ([1382b35](https://github.com/voidput/starorg-codex/commit/1382b35d39250b03aade4409ffe46b9719817237))
* **core:** profile schema 4 for device lights; the step from 3 only raises the number (2.x D7) ([622c4bf](https://github.com/voidput/starorg-codex/commit/622c4bf46a3221db6b92a5b6eb97115c0b7a429f))
* **designer:** built-in panels, designs and looks as one file each, with an On foot group and design and the Drake look ([0a95861](https://github.com/voidput/starorg-codex/commit/0a95861d742f57f4d7c8c9cd3696fa2d93a666ca))
* **designer:** catalogue words, look editor model, canvas helpers, a drawn elbow frame and a mock demo document ([93005e1](https://github.com/voidput/starorg-codex/commit/93005e1daf3316599643a5f8eb36fc9be71bb801))
* **designer:** combat panels, and the Combat and Gunner designs ([1d1cdee](https://github.com/voidput/starorg-codex/commit/1d1cdee12e199fd0768a76dfad4c67cfac36d268))
* **designer:** controls pad: modes, operator modes, switches, doors, scan and hail ([ec4f904](https://github.com/voidput/starorg-codex/commit/ec4f9043cf6ef4d6a6a5b70a08470f562d3ae503))
* **designer:** CustomPanel draws a panel document on its 24 by 24 grid in a look ([c601641](https://github.com/voidput/starorg-codex/commit/c6016410106f3773eb67d528d83b95dfbd98328d))
* **designer:** draw the instruments, the redesigned keys and a gauge's start and scale ([c4ec0e4](https://github.com/voidput/starorg-codex/commit/c4ec0e4ca1391a7cdd2d728837618588787bed50))
* **designer:** drawn samples for every kind, clearer rule words, notes give way before names ([217d42c](https://github.com/voidput/starorg-codex/commit/217d42cf656978d63a5f657119625b3294115584))
* **designer:** editor models: 50-step undo, element edits on the inner grid, the rule builder ([66c678e](https://github.com/voidput/starorg-codex/commit/66c678e97282ba8f1cb17c7a957b09f886591bc3))
* **designer:** fields, templates and drawn samples for instruments and controls ([e5cab1a](https://github.com/voidput/starorg-codex/commit/e5cab1aaa178ebcb4828f30c7038d2856e7bb149))
* **designer:** Flight and Landing screens, and the flight panels reworked ([09e3d42](https://github.com/voidput/starorg-codex/commit/09e3d428c1023a222787cfec7aa10840cedacbca))
* **designer:** four built-in looks of our own: phosphor, operations, bulkhead, rail console ([5811814](https://github.com/voidput/starorg-codex/commit/5811814ee2433f66566e487838d759e035873d35))
* **designer:** Full dashboard and Pocket follow what the player does; ready-made screens combined ([c37ca5b](https://github.com/voidput/starorg-codex/commit/c37ca5b2b246abec9c31bee78f53e2511316e2f6))
* **designer:** look tokens, parseLook, contrast checks, CSS variables and the overlay themes as built-in looks ([e7f09ba](https://github.com/voidput/starorg-codex/commit/e7f09bad01643248387d0b8035aea2685b54817f))
* **designer:** looks and panels from content packs, named when missing, usable as overlays ([e6d4ce7](https://github.com/voidput/starorg-codex/commit/e6d4ce7a94bc5f25fdbb878fd04e394a0943f181))
* **designer:** looks for sixteen more ship makers ([e34396d](https://github.com/voidput/starorg-codex/commit/e34396d3b5d0f8983ce61419ea0ac6dabec43209))
* **designer:** maker data for seventeen makers, and the parity table by OpenXeon v1 and v2 ([ca5507a](https://github.com/voidput/starorg-codex/commit/ca5507ab56ea573f6d6705f698610e35ed2a7ead))
* **designer:** mining and missions built-ins ([3f944b1](https://github.com/voidput/starorg-codex/commit/3f944b11130c48b2233b269682e1ea7ee973c88a))
* **designer:** page logic: rule rows per design, the Follow table as the built-in list, following with pause and Follow again ([b9e079a](https://github.com/voidput/starorg-codex/commit/b9e079aef09765fdccf23e4a33f9aa5b0e5cdeaa))
* **designer:** panel document with parsePanel rebuilt by allowlist, buttonsOf and signalsOf ([bf6a09f](https://github.com/voidput/starorg-codex/commit/bf6a09fa6eeb18b9a843e867e804ca5a9c0fde00))
* **designer:** panel keys hold to switch off shields, weapons and G-safe and to open or unlock doors ([8110b51](https://github.com/voidput/starorg-codex/commit/8110b51c931256df6f721d170febee0fc68bbcec))
* **designer:** peak G and the coupled, G-safe and ESP state on the dashboards' ship page ([81491bc](https://github.com/voidput/starorg-codex/commit/81491bc6687dd5158e86d0db3b2cbb77ad4b42fb))
* **designer:** quantum and ground vehicle panels, Quantum travel and Ground vehicle screens ([46aacf5](https://github.com/voidput/starorg-codex/commit/46aacf5989fc98765d3c9521d11da072feb81f34))
* **designer:** ready-made designs in Screens and Cockpit view, and designs that follow the ship's maker ([ffb0cda](https://github.com/voidput/starorg-codex/commit/ffb0cda5d495391e6161a6c596f34062b26ced5c))
* **designer:** rule shape with validateRule and evalRule over a shared fixture ([3dd60f2](https://github.com/voidput/starorg-codex/commit/3dd60f2c093ea06918c2a1b21a70fbb00e2fadb3))
* **designer:** Rust twin of the rule shape and the overlay projection of a panel ([0dc0c9e](https://github.com/voidput/starorg-codex/commit/0dc0c9e094fd8dfcc6a92a0bccc4d2c4bc277555))
* **designer:** screen designs in the layouts document, sharing with import preview and codes, item saves with stale handling ([817b8dd](https://github.com/voidput/starorg-codex/commit/817b8dd8a1373b378debe84899de9bcb17502a67))
* **designer:** screen shapes, arrangements per shape, input kinds and the touch check ([31833d9](https://github.com/voidput/starorg-codex/commit/31833d99211e2da7aa3bc739007b0bcdf309a113))
* **designer:** seventeen built-in panels that show the new instruments and controls ([87cfc0c](https://github.com/voidput/starorg-codex/commit/87cfc0cfa504189e8aca2b0d2d5b7ee27bf8ea30))
* **designer:** ship systems panels and screen: reserves, warning lights, power, switched off, trends ([569d333](https://github.com/voidput/starorg-codex/commit/569d33378468734d9880b4ea15ad39ca15439da8))
* **designer:** signal values, one refcounted 5 Hz poller, the layouts store and 16 built-in panels ([54973b5](https://github.com/voidput/starorg-codex/commit/54973b5bfee33080716aa7c1e455c12455bd108b))
* **designer:** state words in the inspector and where a panel shows; docs for step U3 ([8f51c04](https://github.com/voidput/starorg-codex/commit/8f51c049cfa99f0322794a1cde3f154d11a4a183))
* **designer:** status panels and the Session and server screen ([0aa6917](https://github.com/voidput/starorg-codex/commit/0aa6917be00ab4b9c0ef26f7799f5dd72f82c28f))
* **designer:** text sizes, type that grows with the screen, and small cells that keep a figure's name ([ec0a319](https://github.com/voidput/starorg-codex/commit/ec0a31936de7a0d504c42317f5bd73ac64e7173c))
* **designer:** twelve more element kinds, buttons with states, distances in short units ([5433c76](https://github.com/voidput/starorg-codex/commit/5433c760576a5a29e14613c15aadf9fe9360683e))
* **designer:** TypeScript mirror of the signal catalogue, generated from the golden file ([5ed39f6](https://github.com/voidput/starorg-codex/commit/5ed39f6ef2a92d3508917dcfc1adb08606a5b74d))
* **designer:** Use as overlay, the panel overlay source list and per-binding overlay reasons ([6b23a43](https://github.com/voidput/starorg-codex/commit/6b23a431f5e3487a784ee9ad356b75e3e727597e))
* **devices:** allowlisted report shape for the Virpil interface, a driver opened hook and mock units of any identity (2.x V1) ([e38cb27](https://github.com/voidput/starorg-codex/commit/e38cb27f862f404b0fae2ccbda43345cdce0eb5d))
* **devices:** HID transport over hidapi behind the off-by-default hid feature (2.x D5) ([aef4e10](https://github.com/voidput/starorg-codex/commit/aef4e10ef17ff970279a91729959d37cdb7355c2))
* **devices:** starorg-devices crate with identity, kinds, registry, write guard and mock device (2.x D3, D4, D6) ([73536a0](https://github.com/voidput/starorg-codex/commit/73536a0dd94685f4ae58e3a43a39d6b18b93d288))
* **display:** three telemetry display windows, each with its own open, mode and stream hold ([d560f13](https://github.com/voidput/starorg-codex/commit/d560f1373c52874e8962e2b7f8a6c8f97465338c))
* **gamedata:** datasets declare every archive entry they read, and every read is checked ([62c751e](https://github.com/voidput/starorg-codex/commit/62c751ebb9590ecc7543e7454ea868c3095f63e5))
* **gamedata:** localization keys and name status in the dataset port ([0e6e932](https://github.com/voidput/starorg-codex/commit/0e6e9329f701755ef32c384b410fbb083b6e75d5))
* **gamedata:** query where harvestables grow and what crafting quality does ([fcf3f60](https://github.com/voidput/starorg-codex/commit/fcf3f604ec80399b86df4661ac3fb1756172370e))
* **gamedata:** read blueprint slot quality modifiers ([b27f74b](https://github.com/voidput/starorg-codex/commit/b27f74bc9fd6aded6ba7338f74e4a3419e4a80f2))
* **joysticks:** read joystick slots from the game's files and work out the fewest swaps ([5ae91a2](https://github.com/voidput/starorg-codex/commit/5ae91a27b5ba2794b0e5e07df7076e9fb9da8fdc))
* **lan:** a paired device opens the screen the PC set, once ([af42472](https://github.com/voidput/starorg-codex/commit/af42472c7cff706c71af82d6ac9641691dee4d77))
* **lan:** cockpit screens on paired phones and tablets ([0287ba1](https://github.com/voidput/starorg-codex/commit/0287ba14f8e098bd8af46fdaed595573cee657cf))
* **lan:** the PC sets a cockpit screen per paired device ([3e9b26a](https://github.com/voidput/starorg-codex/commit/3e9b26ace791e711064fc55b6fc080b603ccab1e))
* **mcp:** contract tool with reputation requirements and rewards ([7f34538](https://github.com/voidput/starorg-codex/commit/7f34538763c8db1b4c4171ae584d313530e29600))
* **mcp:** crafted stats for armour and weapon fire modes ([2c6abfb](https://github.com/voidput/starorg-codex/commit/2c6abfbaa733aad289bfa208e6367003baaeb680))
* **mcp:** crafted stats for ship components, with an estimated flag ([2610e59](https://github.com/voidput/starorg-codex/commit/2610e59a5608c429e3166a97818b4e614160d4aa))
* **mcp:** harvestables, full FPS weapon stats and crafted stat ranges ([d2ac7c3](https://github.com/voidput/starorg-codex/commit/d2ac7c3f36eedc1baf442b7dfe9a78bf78406dc3))
* **mcp:** planet tool with ground layers and what spawns on them ([553db13](https://github.com/voidput/starorg-codex/commit/553db1339d886a1cafa13ee455076a0aadbc2e53))
* **mcp:** reputation, law, refine, travel, cargo and rules tools ([0fa1b40](https://github.com/voidput/starorg-codex/commit/0fa1b408a4748c0537debe31ae941bc4124be894))
* **mcp:** reward_pools tool, pool odds on mission blueprints, UEX token fallback ([6fbd3a6](https://github.com/voidput/starorg-codex/commit/6fbd3a649555b851f195084e6fc39de3a06c19c6))
* **mcp:** scan_signature tool and crafted values at real material quality ([dab96e8](https://github.com/voidput/starorg-codex/commit/dab96e84be5d0f5b21cc54a23b3e43c084f8ca0c))
* **mcp:** StarOrg Labs map links on planet, travel, law and where_mined ([537e615](https://github.com/voidput/starorg-codex/commit/537e615c093e0b5017447e7419d7c3d5bfb28c18))
* **mcp:** starorg-codex://open links to the app's blueprint, loot, shop and mining screens ([b9f1d48](https://github.com/voidput/starorg-codex/commit/b9f1d488eb00ce4814b8605ad5d277ed1eeb0df4))
* **mcp:** uex_marketplace answers what players ask for an item ([c7d61d5](https://github.com/voidput/starorg-codex/commit/c7d61d5834ab4a9598a2cfc9a19823d51aabfcfc))
* **mcp:** voice_guide tool with the build's player-facing names ([8ddc52c](https://github.com/voidput/starorg-codex/commit/8ddc52c9073049dd047b938e6bef8faf270fef19))
* **mcp:** where_mined answers a misspelt ore with the closest ore name ([ad2f2c2](https://github.com/voidput/starorg-codex/commit/ad2f2c2b21699322047d14e90a79200c987a58ce))
* **mcp:** where_to_buy and how_to_obtain answer ship and vehicle sellers ([bb9a04e](https://github.com/voidput/starorg-codex/commit/bb9a04e6f03c120f1548c2e80e3f120865639d19))
* **mining:** look up a scan signature on the Mining screen ([305641a](https://github.com/voidput/starorg-codex/commit/305641af565b832ed445cbc0403558485da388f0))
* one Cockpits page, and marking a blueprint as owned by hand ([b8dcbfa](https://github.com/voidput/starorg-codex/commit/b8dcbfa18cb70d52eb2af33305e06376020926a6))
* **overlay:** a panel element's text size passes the projection by allowlist ([d7e2216](https://github.com/voidput/starorg-codex/commit/d7e2216e9093c6f006dabd1e72716b8f91a8951d))
* **overlay:** Add to OBS takes a panel overlay source at its own address and size ([da14991](https://github.com/voidput/starorg-codex/commit/da149913db8e20f70eb0d23cc37844e75a6207e9))
* **overlay:** serve panel overlay sources with only the signals each panel binds ([47fe835](https://github.com/voidput/starorg-codex/commit/47fe83568c534a073f0727a88c8b1e98365db5d9))
* **overlay:** serve the new instruments, and controls as their states ([5537961](https://github.com/voidput/starorg-codex/commit/5537961536e2ff336f2a0de7c71da70bc39565ee))
* **overlay:** the panel overlay page and panel sources in the layouts document ([b876410](https://github.com/voidput/starorg-codex/commit/b876410b70d7d9d8fd338b4142ed709bc5424111))
* **packs:** choose pack sounds in the pickers; review of the pack trust boundary ([920a414](https://github.com/voidput/starorg-codex/commit/920a4146a3535e169c4eccc77d0587f29ff86993))
* **packs:** contract commands on the real and mock backends (2.x K1, K2) ([e02aeef](https://github.com/voidput/starorg-codex/commit/e02aeef7311b16dee0bc843378bf6affd59c03f9))
* **packs:** pack container, reader and store (2.x K1, K2) ([134d580](https://github.com/voidput/starorg-codex/commit/134d58007daffd90720778ff258f484e10715700))
* **packs:** pack sounds and added voice packs in the alert sound resolution ([074cdf4](https://github.com/voidput/starorg-codex/commit/074cdf4a0319cd00eb4d001b6173dda8a0a6cb9a))
* **packs:** preview documents, looks and panels in an export, dangling references read by field, a packs event ([7ca1318](https://github.com/voidput/starorg-codex/commit/7ca131876516f215a3160c4f6492cc1dbb80b468))
* **packs:** the pack preview draws its looks and panels, and Export a pack takes your own ([ef54189](https://github.com/voidput/starorg-codex/commit/ef541898f19a65cd113ff893c757fa3d4a89d653))
* **packs:** whole screens in packs, with Open and Duplicate, and an export with version, author and licence ([71d6323](https://github.com/voidput/starorg-codex/commit/71d6323a9b34da63c1a96a7ad602b3f8263279cd))
* **plugin-api:** empty starorg-plugin-api crate, kept out of the CLI and MCP trees (2.x H1) ([ffd19d7](https://github.com/voidput/starorg-codex/commit/ffd19d7ffc1f5104ffaba0efd1d54984e16dc501))
* **plugin-api:** manifest types and a strict parser that names the key (2.x H2) ([d9f63e6](https://github.com/voidput/starorg-codex/commit/d9f63e69722f7f5c36b7524eeed7e186b9b32478))
* **plugin-api:** Plugin trait, PluginCtx and the state, reason and report types (2.x H3) ([6ff449e](https://github.com/voidput/starorg-codex/commit/6ff449ec32a1de6aeea4c427f81b2da7bd115982))
* **plugin-host:** action service with host-built presses, per-press switch read and audit (2.x H15) ([1163f72](https://github.com/voidput/starorg-codex/commit/1163f7245d5ac93715dde8a30397b4cf12d54991))
* **plugin-host:** binding engine with defaults, priority, nearest colour, blink, sources, idle, the stream hold and releases (2.x D9, D10, D11, D18) ([9bac8a5](https://github.com/voidput/starorg-codex/commit/9bac8a50701de21db1241fc8e4810b78239d2b3b))
* **plugin-host:** capability broker, implicit grants and the audit ring (2.x H8) ([db23eff](https://github.com/voidput/starorg-codex/commit/db23eff2e9b73454be8b3e6f3bfab788cd8ddf24))
* **plugin-host:** empty starorg-plugin-host crate, kept out of the CLI and MCP trees (2.x H4) ([0bc8307](https://github.com/voidput/starorg-codex/commit/0bc8307af8ac7b6f349c5238a036100406d74e8c))
* **plugin-host:** per-plugin capped key-value storage behind the storage capability (2.x H16) ([b51fb4e](https://github.com/voidput/starorg-codex/commit/b51fb4e79496fc691a5f9657919ca76c489cabe4))
* **plugin-host:** reconciler thread, state evaluation, holds and demand (2.x H6, H7) ([531f452](https://github.com/voidput/starorg-codex/commit/531f4524daa06b203fb258d5359a13b3550ec9d6))
* **plugin-host:** registry, seal and start order over the plugin graph (2.x H5) ([88ae542](https://github.com/voidput/starorg-codex/commit/88ae542e7927d23c2d6d15de4877cdefc02cad2b))
* **plugin-host:** stored bindings, the [devices] table of profile schema 4 (2.x D8) ([495e6fc](https://github.com/voidput/starorg-codex/commit/495e6fc89593ee56cd5cec6c245210deb05f2dcc))
* **plugin-host:** Test lights one output white for 2 s; a yes/no signal answers to ON and OFF in a map ([63372b7](https://github.com/voidput/starorg-codex/commit/63372b776ae6185fef88aa9932754c5ec1163846))
* **plugins:** built-in plugin ids move from com.voidput.* to tools.starorg.* ([047af8b](https://github.com/voidput/starorg-codex/commit/047af8b213569495526bdc485572f9c9b1ddcfa3))
* **plugins:** contract half for the Plugins list, mock over the real host, TS types and samples (2.x H9) ([a675d80](https://github.com/voidput/starorg-codex/commit/a675d80fe59e3048e74153a4ea1a22e8c3c908d6))
* **plugins:** Joystick slots, a built-in plugin that is off by default ([b20f5fb](https://github.com/voidput/starorg-codex/commit/b20f5fbd3ccd885fe4653c8b8312fa47a84588c3))
* **plugins:** Live telemetry, the bridge and the MCP server registered as built-in plugins (2.x H11) ([627da17](https://github.com/voidput/starorg-codex/commit/627da17188cebc7863386903b4a5e2daa49917c9))
* **plugins:** plugin host in the real backend, plugins event in setup, host shutdown at exit (2.x H10) ([5dfcf79](https://github.com/voidput/starorg-codex/commit/5dfcf796a1d53bb9b9ea0aec48b34fcbeb399edc))
* **plugins:** plugin states and audit counts in the diagnostics report (2.x H13) ([9d98406](https://github.com/voidput/starorg-codex/commit/9d9840620fc4c688f1f525cdd670c4129aa59d3e))
* **plugins:** set up, sign in, start and stop the relay from its plugin row ([735ab03](https://github.com/voidput/starorg-codex/commit/735ab03ee4d03f2f954507800afc4e23bffb8693))
* **plugins:** the relay plugin has its own switch; off, the app shows one line and nothing of the relay runs ([1eafe62](https://github.com/voidput/starorg-codex/commit/1eafe62dd6c8fa21b3ee34bf289a70f6a87e4326))
* **plugins:** the telemetry relay is a built-in plugin and ships in every build ([baa9503](https://github.com/voidput/starorg-codex/commit/baa95031318048c77cc112f0efd8a450614db3b9))
* **signals:** catalogue version 2, the body, flight, power, guns, jump and session counts ([b8e9132](https://github.com/voidput/starorg-codex/commit/b8e9132243a9bfb6756e3d81a995d84084628eb4))
* **signals:** the signal catalogue and bus, filled by every telemetry stream (2.x P1) ([b4d0ad7](https://github.com/voidput/starorg-codex/commit/b4d0ad7077e5dad20802005ae04fe995bd48be3c))
* StarOrg Codex 2.0: plugins, cockpit screens, designer, packs, several displays ([e2117c5](https://github.com/voidput/starorg-codex/commit/e2117c5e9e56a84fcda79dfa91388f40067fb130))
* **telemetry:** a fired alert is named on the display, a phone's screen and Cockpit view ([34f816f](https://github.com/voidput/starorg-codex/commit/34f816f5b3a854629bd4615f2b4606450335332c))
* **telemetry:** game log events and log watches as signals, catalogue version 3 ([90b5bc8](https://github.com/voidput/starorg-codex/commit/90b5bc8195b43ad9b396100260e3eae371e02a36))
* **telemetry:** publish mission.* from the Game.log missions fold ([dbfe7e2](https://github.com/voidput/starorg-codex/commit/dbfe7e2169fda74bd900e6d03bb8d8162e35162f))
* **telemetry:** pull up and heart rate alerts ([a0e311f](https://github.com/voidput/starorg-codex/commit/a0e311ff85dc744ec3ca687c08deb9d10bf89240))
* **telemetry:** the fitted guns by name, on the cockpit and the Combat and Gunner screens ([8551ee9](https://github.com/voidput/starorg-codex/commit/8551ee9744fe8e3542c7efc6ce5c46120afe1c1a))
* **telemetry:** the Helmet key warns and asks where there is no air ([7caf4b5](https://github.com/voidput/starorg-codex/commit/7caf4b56ae9e60976e412c6cea7760b85ab041f1))
* themes for whole cockpits, several of them in more than one colour ([f46d8db](https://github.com/voidput/starorg-codex/commit/f46d8db39d124244c483a038ce0a06f90a6144a8))
* **virpil:** Virpil LEDs plugin crate: codec, device table, session, host registration (2.x V1 to V8, V10) ([8fd9376](https://github.com/voidput/starorg-codex/commit/8fd937665cf410c94ca89dc8096d76b1d732e09b))


### Bug Fixes

* **app:** "I own this" sits in the detail's head; marks queue and keep the focus ([8fcbdd9](https://github.com/voidput/starorg-codex/commit/8fcbdd93e50381dd79ed5960aa981879cd24d548))
* **app:** a blank callout counts as none in Rust as in the webview ([93ab60c](https://github.com/voidput/starorg-codex/commit/93ab60c7e971e44fcc64eee0c73d30856699d97e))
* **app:** a caution beside several accents carries a mark, tracks stay apart from fills, keys go by whole words ([b109d1e](https://github.com/voidput/starorg-codex/commit/b109d1e321d841d506ad8ad7bda2bcc5e1856b6e))
* **app:** a late queue timer in a hidden window no longer drops waiting alerts ([3a6a992](https://github.com/voidput/starorg-codex/commit/3a6a99288b07ae4a5c9f01e91b92dade6576ad51))
* **app:** a theme that is gone changes no copy and no caption, and a blocked store says so ([ad69c2e](https://github.com/voidput/starorg-codex/commit/ad69c2efee99daf3fd90511b059de235af72d8df))
* **app:** Add to OBS has one deadline and keeps settings and passwords honest ([fb6a2fc](https://github.com/voidput/starorg-codex/commit/fb6a2fc166f64584c793c88c1049a4ed3415da7b))
* **app:** after a stand-in tone the alert queue no longer waits for words that were never spoken ([45e0a92](https://github.com/voidput/starorg-codex/commit/45e0a924f8b3ad72640ff8abe37c85397a2addc2))
* **app:** alert audio resumes before it plays and whenever it stops ([48583ab](https://github.com/voidput/starorg-codex/commit/48583ab2b466e84f2423e0e2f70643d854f1edbb))
* **app:** alert rule fields stay inside their card in a small window, and the render checks it ([c8c1327](https://github.com/voidput/starorg-codex/commit/c8c1327f69cf5454ac097aca1e6afdd64ca9c415))
* **app:** an alert that cannot be spoken plays its tone instead of nothing ([ecb1b6f](https://github.com/voidput/starorg-codex/commit/ecb1b6f02392da48fe367d4d23f02e6c1bdcb8fd))
* **app:** bounded auto-resume, speech after cancel, and slow voice lines kept ([a297e72](https://github.com/voidput/starorg-codex/commit/a297e72e546be9e0f411ac0c75a9bd2dc626bbc0))
* **app:** Cockpits settings show what a display opens with, links land on them, blocked storage says so ([c58e8fb](https://github.com/voidput/starorg-codex/commit/c58e8fb9182f5761643fb47092aa9ec8d3924fd6))
* **app:** every name in the sidebar's Cockpit tree fits at the default width ([4e7df24](https://github.com/voidput/starorg-codex/commit/4e7df24d3e117f1ac36fa26e9ec802cae050c62e))
* **app:** four shield faces are drawn and named front, back, left and right ([8d4c2ec](https://github.com/voidput/starorg-codex/commit/8d4c2ecd8aa48bb270da3291a09242642069100a))
* **app:** Guns panel, quick bar reason and alert rules fit small windows; Sharing render expects its three rows ([bbd9505](https://github.com/voidput/starorg-codex/commit/bbd950592cfa58061791727df8a57bd1c527dd4e))
* **app:** lamp names stay readable and state words whole in every maker look ([28c290a](https://github.com/voidput/starorg-codex/commit/28c290a486becc38597666ac066ad75e3060bdee))
* **app:** late-timer credit is capped, so no alert plays minutes late after a sleep ([9a2f618](https://github.com/voidput/starorg-codex/commit/9a2f618430199cfe6e12af6e0a151f4b6c6d2c71))
* **app:** nothing asked about closing the game when nothing waits to be applied; missing telemetry lines added in one click ([c6b0368](https://github.com/voidput/starorg-codex/commit/c6b0368fa04c33262cf13ec96097268ffacc13bb))
* **app:** pin WebView2's no-gesture autoplay for every app window ([9b64f9b](https://github.com/voidput/starorg-codex/commit/9b64f9b4987ab5c4159bbd86da733d75a40f2d83))
* **app:** saves of config.toml take turns ([29b49ef](https://github.com/voidput/starorg-codex/commit/29b49ef9211e09e18eab86087d61e16e3dbadc30))
* **app:** the Devices screen's effects follow primitive keys only (untrack around the loads) ([d18548a](https://github.com/voidput/starorg-codex/commit/d18548aad1300212d71864a04b1cba760e634427))
* **app:** the devices tick sleeps until woken while devices are off, so nothing is read every 2 s ([6ad341c](https://github.com/voidput/starorg-codex/commit/6ad341cf17921a9fdfb60bcb0897f44febf0a99b))
* **app:** the display window holds the stream and keeps its bar in design mode; Cockpit view asks before dangerous presses; full window is a modal dialog ([b2f0bf1](https://github.com/voidput/starorg-codex/commit/b2f0bf14030b7928d10540fdf59bead61d9b93e4))
* **app:** the keyboard keeps its place after buttons that go away, one sign for places, narrow-window fits, and a test of the update from 1.13 ([7521ac2](https://github.com/voidput/starorg-codex/commit/7521ac292a81eb704405f6be659a6e797a79500a))
* **app:** the main window holds audio only while a stream runs; the display retakes sound ([b567331](https://github.com/voidput/starorg-codex/commit/b567331256127373eb964fe9253c8502cf872b75))
* **app:** the main window plays while the display window's audio is not running ([8e5ffbf](https://github.com/voidput/starorg-codex/commit/8e5ffbfda7243b17b42f3b16c07034bd2f27a7cb))
* **app:** the no-voice hint counts spoken Game.log events, follows critical alerts only and never goes blank ([173d175](https://github.com/voidput/starorg-codex/commit/173d175d552c1e811d0133e8600d6a9f8e7e542b))
* **app:** the OBS card clears the typed password and warns about two overlays playing ([8000111](https://github.com/voidput/starorg-codex/commit/8000111d4ca20ff705f6cd425de2be9ebeba9773))
* **app:** the OBS password file is read back exactly, spaces kept ([cdc549c](https://github.com/voidput/starorg-codex/commit/cdc549cbcd523e3ee3a10dfbff50b48e1119ab15))
* **app:** the plugin switches follow the real state, one row at a time ([f27d0a8](https://github.com/voidput/starorg-codex/commit/f27d0a84886293a42ab1301fcd891d96406b9514))
* **app:** the Settings section marker is measured again when a section arrives late ([e049ad3](https://github.com/voidput/starorg-codex/commit/e049ad3762889ff67843c266be8d09d8590979ed))
* **app:** the walk-through before 2.0: the cockpit no longer breaks on coming back to it, names of places, keyboard focus, the Explorer's record pane; release notes draft and store listing ([5489ba4](https://github.com/voidput/starorg-codex/commit/5489ba4575fdd1b769474f32c7bd671e2336a9c1))
* **app:** theme picker previews show a real ship maker, its notes fit, and the look editor's sample turns through the accents ([04ad7df](https://github.com/voidput/starorg-codex/commit/04ad7df748afc6cd7db4ca644c7f1853ecdbca6b))
* **app:** titles and names are larger on a display at arm's length, and fit in every built-in look ([7f63b5c](https://github.com/voidput/starorg-codex/commit/7f63b5cb0204fc2dcfc286a035532b15b83ea5a2))
* **app:** warm this computer's speech voices so a voice that loads late still speaks the first alert ([9d91bbc](https://github.com/voidput/starorg-codex/commit/9d91bbcbf3bfb68848b3f4f325947e841a0ee729))
* **app:** what looked or worked differently in WebKitGTK ([d8680f8](https://github.com/voidput/starorg-codex/commit/d8680f898a718ed521dcb711a2f062d88dda624a))
* **app:** wording of the share dialog ([e0e5e1d](https://github.com/voidput/starorg-codex/commit/e0e5e1d336eade34df21a9a7cc67fd1ec30a4080))
* **blueprints:** a mark by hand is removed, pushed and counted as exactly its blueprint ([13c79c9](https://github.com/voidput/starorg-codex/commit/13c79c9d6e9a8b3edb3aa7000ad69f6d83e2b75b))
* **cockpit:** grid ranges by own key and shape; the 64-panel cap keeps the moved panel ([f2d7fc0](https://github.com/voidput/starorg-codex/commit/f2d7fc0f087c34404693e15bedde605b26151eb6))
* **designer:** checkLook measures the surface over the bg actually seen ([8a50e4d](https://github.com/voidput/starorg-codex/commit/8a50e4def0ad3adafc76b8336ab887fcfe83ef46))
* **designer:** humanName reads its word tables by own key ([b597d59](https://github.com/voidput/starorg-codex/commit/b597d596f2eb1225c4ecd4533581750eadcbfe1e))
* **designer:** id dedupe, clock steps, per-design pages, code and kind caps, preview buttons, poll timeout, touch catalogue drag ([9ec0284](https://github.com/voidput/starorg-codex/commit/9ec0284ea09fa69d0678be910df804712961c65d))
* **designer:** names never contradict a state, a plain action stays a normal key, one icon per action ([160f6f8](https://github.com/voidput/starorg-codex/commit/160f6f8e38b910a5ed9336ac507490d2ed163a13))
* **designer:** one text cleaner, bounded reports and safer parsing in panel, look and rules ([44891c1](https://github.com/voidput/starorg-codex/commit/44891c1594dfb8ce20f0e26e247e65137cea46ed))
* **designer:** readouts, buttons, shield totals, tapes and lamps fit small cells; Conduit replaces the rail console look ([eb49555](https://github.com/voidput/starorg-codex/commit/eb495559f3b21eb8063147b8c34859d840f669dc))
* **designer:** the signals mirror reads verified and needs_ship from the golden file ([25f5669](https://github.com/voidput/starorg-codex/commit/25f5669a595ef12af31681521171ff8adf0b859a))
* **designer:** the warning line is readable at a glance on every shape ([fa335af](https://github.com/voidput/starorg-codex/commit/fa335af5e2c44194bbd73f6ce3ebd975a961cb38))
* **designer:** unread panels and looks, and unknown element kinds, survive every save; a damaged file is named and every copy kept ([6ffaf10](https://github.com/voidput/starorg-codex/commit/6ffaf101a63c83d82f5c4ef243f579b700a06825))
* **devices:** a device unplugged during a write reads as not connected, not as one that stopped answering ([1d089c9](https://github.com/voidput/starorg-codex/commit/1d089c9e1b98659d23586a618f39d52e225d233a))
* **devices:** a driver grant no longer outlives its plugin ([5ef9f0b](https://github.com/voidput/starorg-codex/commit/5ef9f0bea867335749ce04a87c0495f5a17aee18))
* **devices:** a driver panic or a stopped worker gives the outputs back ([0bf8279](https://github.com/voidput/starorg-codex/commit/0bf827935134f9f58440e1fbc00106b8c769d85f))
* **devices:** a hung driver no longer wedges the registry or app exit ([7ce8dd3](https://github.com/voidput/starorg-codex/commit/7ce8dd31f41d3816d46cd4583ebce79172975c8e))
* **devices:** cap the devices kept and refuse two owners on one interface ([cb466ca](https://github.com/voidput/starorg-codex/commit/cb466ca2de469ab2161ee7af59ab4ff93b3901a6))
* **devices:** closing a unit whose worker already ended is not logged as a hung driver ([3cc4a80](https://github.com/voidput/starorg-codex/commit/3cc4a801edbaf2504b67c46a21393f0ce61c4b96))
* **devices:** nothing is listed while off, no write is lost, and no text promises working lights ([76daf46](https://github.com/voidput/starorg-codex/commit/76daf4678c21d553581b895125be12db1b83b58c))
* **devices:** refuse report id 0 for every tier ([9078510](https://github.com/voidput/starorg-codex/commit/9078510a8e868c0edf90572b54e850e8d5b58351))
* **devices:** the write cap's token bucket saturates on a large clock jump ([5cbaf7a](https://github.com/voidput/starorg-codex/commit/5cbaf7ae7575b658f43b75964abf1766872d2e4a))
* findings of the 2.0 display review ([c711fb8](https://github.com/voidput/starorg-codex/commit/c711fb87ab372b36167b2315a7ebf91403156f05))
* **gamedata:** a misspelt ore is the one that starts with the same letter ([f6b3860](https://github.com/voidput/starorg-codex/commit/f6b3860b6d8d44fc1eeb8b8e8805725204fb61e8))
* **gamedata:** an unknown nameStatus in a published dump reads as unknown instead of refusing the file ([801c373](https://github.com/voidput/starorg-codex/commit/801c373ece5d64b0ae64af4b593b029b4dfb144b))
* **gamedata:** guns that cannot cool between shots overheat ([4c9575e](https://github.com/voidput/starorg-codex/commit/4c9575e80709ac52efe5fa2d16572731e0ad9bac))
* **gamedata:** scrap pickups such as Compboard are found where spawn tables roll them ([e3e9eee](https://github.com/voidput/starorg-codex/commit/e3e9eeea69d5907638acc048894de8df25fdb34b))
* **gamedata:** the commodities dataset's cache key covers its quality and label code ([f365a0f](https://github.com/voidput/starorg-codex/commit/f365a0f814724bb8ef0fac535822c539b7e34df1))
* **gamedata:** torpedoes of a rack that brings its own ([6409112](https://github.com/voidput/starorg-codex/commit/64091127476f2eed8413272937576c91d527b02e))
* **lan:** a phone gets the running game's channel, and a refresh keeps a pairing going ([a58d6c2](https://github.com/voidput/starorg-codex/commit/a58d6c2b29d99324b90e945d5b5703601422301a))
* **lan:** paired devices get the guns without the number of the item ([f350a52](https://github.com/voidput/starorg-codex/commit/f350a523a9939300bd340091d83fd93cf088c6ad))
* **mcp:** --online lists the dumps from the releases feed when the API refuses ([60538c5](https://github.com/voidput/starorg-codex/commit/60538c5787d19fe59e30e1cc2618707fd2f5eaf8))
* **mcp:** --online survives a GitHub rate limit and fetches UEX shop prices ([584783f](https://github.com/voidput/starorg-codex/commit/584783f07e23bd5b62cf70baf39c874cd11c9515))
* **mcp:** a broken line or a failing tool does not end the server ([2878e35](https://github.com/voidput/starorg-codex/commit/2878e3560a20b9b25dfcd80dc1131a1dfd55d6bb))
* **mcp:** a closed stderr does not end the server ([bf29fc4](https://github.com/voidput/starorg-codex/commit/bf29fc4c9c662bf681d24fc61f6d2578aa8e1553))
* **mcp:** a game patch that changes no file the datasets read keeps the cached game data ([a897b75](https://github.com/voidput/starorg-codex/commit/a897b750ab8cf38efce98c4ad62af28468a809a7))
* **mcp:** a ninth request at once waits instead of being cut off ([7503e3d](https://github.com/voidput/starorg-codex/commit/7503e3daf0f67fd07d2ef2ae28c61e0ada271a68))
* **mcp:** a plant comes before the commodity boxes that share its name ([364349f](https://github.com/voidput/starorg-codex/commit/364349f9bd0cde6cf898c4e6635218a665f3e719))
* **mcp:** answers are about the thing asked, and odd arguments are said ([9b9f365](https://github.com/voidput/starorg-codex/commit/9b9f36534faf5d286e6b3f8d73b4b58616a2071c))
* **mcp:** mission rows carry the contract's title and an unreleased flag ([daa46cc](https://github.com/voidput/starorg-codex/commit/daa46cca5450ca8a49d4ca1697dbc22876d15a18))
* **mcp:** salvage in a spawn table is not a harvestable ([65a5054](https://github.com/voidput/starorg-codex/commit/65a50542e7f305f3608468f287dffce4ffc81a5b))
* **mcp:** starting the game no longer makes the MCP server read all game data again ([70765fd](https://github.com/voidput/starorg-codex/commit/70765fda268dc38febd97e916bad38db3d29840d))
* **mining:** asking the same signature again after an error asks again ([7c179ce](https://github.com/voidput/starorg-codex/commit/7c179ceb53e6c7238ffd0b8055e30495770f6222))
* **overlay:** a panel page drops its values when its stream ends, and its panel after a failed reconnect ([34f25c5](https://github.com/voidput/starorg-codex/commit/34f25c5165741717dc87671c495fc280e2d20ba0))
* **overlay:** panel sources follow their switches, sample data and the page count, at a bounded cost ([6547a41](https://github.com/voidput/starorg-codex/commit/6547a41f73e21341e5a2b994caa60a9087d92fb6))
* **overlay:** the Guns by name panel works on the stream overlay ([840ccd3](https://github.com/voidput/starorg-codex/commit/840ccd397a524bec9e49a373608d998c3ae37f56))
* **packs:** a list that does not read is kept, only what the store wrote is deleted, previews stay in the main window ([9a4fcd8](https://github.com/voidput/starorg-codex/commit/9a4fcd80f2d1760f2e9bcca7ba3b6435f3ffef75))
* **packs:** a pack's own words are never spoken or sent on ([ee52cd5](https://github.com/voidput/starorg-codex/commit/ee52cd5b7efe124ccb03f1455e45bb26474b8035))
* **packs:** an exported sound carries no tags ([e8a919c](https://github.com/voidput/starorg-codex/commit/e8a919caacba5024ef72135ff0dde83b460bded7))
* **packs:** no tag passes as audio in an exported sound, with a seeded mutation test ([b5fba43](https://github.com/voidput/starorg-codex/commit/b5fba43a16e8fb8b4ba400ccb280a5a5cbe1067f))
* **packs:** sharing a design names the packs it copies from and can leave them out ([5de1a7f](https://github.com/voidput/starorg-codex/commit/5de1a7f4819ec20692dd3f37227f4892cfe3c18d))
* **packs:** the preview names the settings that name the pack's id already ([d51eb3b](https://github.com/voidput/starorg-codex/commit/d51eb3b395c10e533024fb123cb206a249cbabbf))
* **packs:** the store's own names, a crash-safe install, and nothing deleted that is not ours ([0892cac](https://github.com/voidput/starorg-codex/commit/0892cacc8b26d3a49e35f28e11b59a21b031af70))
* **plugin-api:** a Windows device name is not a plugin id label ([469862e](https://github.com/voidput/starorg-codex/commit/469862e8f0a847fffc983c7efaeb5d193aac6c87))
* **plugin-host:** a flood of refusals cannot evict the audit list, and reports are bounded ([66a3d46](https://github.com/voidput/starorg-codex/commit/66a3d46a48777a2fb3515aa5b449825d7b426555))
* **plugin-host:** a press is always audited, a refused hold is retried, log lines lose format characters ([4c7eb50](https://github.com/voidput/starorg-codex/commit/4c7eb50f1916a632fde3de814ec72694cefb5c5f))
* **plugin-host:** bindings format 1 is an allowlist, an action key anywhere fails the load, one entry per device ([28087ad](https://github.com/voidput/starorg-codex/commit/28087ad2b1b4e24486bed5038912fb3aa49f1fd2))
* **plugin-host:** ctx.dependency reads the reconciler's current pass and never panics ([62a9ccd](https://github.com/voidput/starorg-codex/commit/62a9ccd70f89d56e5d4b3bc6763b61399304e2f1))
* **plugin-host:** end every subscription and publisher of a start when the plugin stops ([ce78b7d](https://github.com/voidput/starorg-codex/commit/ce78b7d0c8e8ef10b3e84b5044bbd6f53e25414f))
* **plugin-host:** frame taps, action ports and device drivers are minted from the plugin's own context ([e7f656a](https://github.com/voidput/starorg-codex/commit/e7f656adbe9091b5328e4d4e84df92f50c9b5829))
* **plugin-host:** storage caps at what the host reads; writes are synced, never through a planted link, never after stop ([73bbc1f](https://github.com/voidput/starorg-codex/commit/73bbc1f154815594c6843f8824359035d69b9c84))
* **relay:** a relay that welcomes and closes gets the backoff, and no send outlives a stop ([1343567](https://github.com/voidput/starorg-codex/commit/1343567d7248f741cffe6a77f19de2e8b541adf2))
* **relay:** an update never resumes sharing, sign out ends it, Activity gets codes only, a join dialog keeps its link ([6401b27](https://github.com/voidput/starorg-codex/commit/6401b27ea2af307f02ff0e1d5087cb3d5a6f5236))
* **relay:** say so when the sign-in was not allowed in the browser ([5b1498e](https://github.com/voidput/starorg-codex/commit/5b1498e99a4ef52dd5d345899e9a2601b24f5ee9))
* **relay:** the plugin row no longer misses a sign-out read at the same moment as the status ([df0b4a8](https://github.com/voidput/starorg-codex/commit/df0b4a81a44e212bea6fb9c94d45003bd162eb95))
* **signals:** a publisher or subscription can be revoked from outside its holder ([8559488](https://github.com/voidput/starorg-codex/commit/85594888a3a13a263e625bddb927a186cbfea4e5))
* **telemetry:** a held switch-off never swallows the next press; only the alert line's X takes taps ([577f07e](https://github.com/voidput/starorg-codex/commit/577f07e62047ec6f3ab304bd50a0236f465fb3fd))
* **telemetry:** alerts show on the user's own screens with Notifications off; honest words for what is switched off ([6011a02](https://github.com/voidput/starorg-codex/commit/6011a0247d29ca5b75cb6475e1332db0c8d628c8))
* **telemetry:** no hint to switch on Game.log while it is read, or in a recording ([40c4630](https://github.com/voidput/starorg-codex/commit/40c4630007daca5cf23dc4778e1c0fb283d9c3b8))
* **telemetry:** six and twelve guns with long names fit the cockpit, Combat and Gunner ([8a77779](https://github.com/voidput/starorg-codex/commit/8a77779763748f708ede1cd0316d342334703614))
* **telemetry:** the gun list moves to the ship column, so the cockpit fits 2560x720 again ([6733093](https://github.com/voidput/starorg-codex/commit/67330938e39e1c2e7f9ef2d6c6be9ea90b64b0c9))
* **telemetry:** the helmet action can be pressed: the game spells it with capitals ([7d69ff5](https://github.com/voidput/starorg-codex/commit/7d69ff5a4256cc1df3baac389dba360f3212156a))


### Performance Improvements

* **app:** the overlay server reads a voice line only when it is first asked for ([04be6e0](https://github.com/voidput/starorg-codex/commit/04be6e0665c0dc706cd2c5355a4c11a2fbbb868b))
* **designer:** a full dashboard costs half the CPU ([5e2365f](https://github.com/voidput/starorg-codex/commit/5e2365f994e1ad3bae749ece2edc47bbf8287541))

## [1.13.0](https://github.com/voidput/starorg-codex/compare/v1.12.0...v1.13.0) (2026-12-23)


### Features

* **app:** [BP Owned] hint says titles keep [BP] until an owned set is known ([c60f35c](https://github.com/voidput/starorg-codex/commit/c60f35c3042ae5dd322c7e640493e304fcb4add1))
* **app:** a Callout voice picker plays recorded voice pack lines instead of the computer's voice ([4acf6e8](https://github.com/voidput/starorg-codex/commit/4acf6e8cb7778d80a6ae26695ce79830b1831c22))
* **app:** a Narrator voice pack that tells each alert as a movie trailer ([2ddcc8e](https://github.com/voidput/starorg-codex/commit/2ddcc8e0538bc8d399ce6c6e34b9a15bf99fee7d))
* **app:** a quantum jump's speed in the cockpit's speed cell ([6c90ef9](https://github.com/voidput/starorg-codex/commit/6c90ef99f97e3d73e0272976314060e3ec78ce76))
* **app:** a Santa voice pack with a line for every spoken alert ([b5cc4db](https://github.com/voidput/starorg-codex/commit/b5cc4db35cfdedaf6b580b4f455c5f8e77acee97))
* **app:** every live and replayed frame carries its body's quantum floor ([b37522b](https://github.com/voidput/starorg-codex/commit/b37522b6e0d3dc7a722b6a13723d36c5017ddb86))
* **app:** four recorded voice packs that cover every spoken alert ([4ea1522](https://github.com/voidput/starorg-codex/commit/4ea152257c07fd13d9700d8485231545e4ceabe8))
* **app:** HOTFIX shows LIVE's blueprints with a note ([36b217c](https://github.com/voidput/starorg-codex/commit/36b217c34b6bac2938de2273817965a8830848fa))
* **app:** LAN view and the stream overlay as titled cards in Settings &gt; Live telemetry ([600403d](https://github.com/voidput/starorg-codex/commit/600403da1e5ce10838566ccc88702e92c0cddeea))
* **app:** LAN view and the stream overlay in every build, off until turned on ([5a48c1d](https://github.com/voidput/starorg-codex/commit/5a48c1dbd951f49c00936beed86f7fc6bac6e1b7))
* **app:** LAN view, the stream overlay and the display in the Telemetry settings drawer ([45a7928](https://github.com/voidput/starorg-codex/commit/45a7928e2fb10290227b67bd16bab0826258b561))
* **apply:** say why carried-by lines are missing in a note, not a warning ([eb252ef](https://github.com/voidput/starorg-codex/commit/eb252efe6ed08a9fff57bc36b3edf5aae126aff6))
* **app:** overlay Look editor for size, corner, theme, plate, scale and states; honest privacy switches ([7507a0a](https://github.com/voidput/starorg-codex/commit/7507a0aa1823b43b59b64264b276242f3ec7fc6d))
* **app:** ship LAN view and the OBS stream overlay, with their controls on the Live telemetry page ([e7ca2a1](https://github.com/voidput/starorg-codex/commit/e7ca2a1a89c5facb3654080c56a8b0ec3aefd0db))
* **app:** the Altitude tooltip points to Read game data while the build's bodies are not read ([4becdac](https://github.com/voidput/starorg-codex/commit/4becdac52b22808278bf56544f98fe375b2743fe))
* **app:** the cockpit shows the quantum floor under Altitude and a Too low phase on the quantum card ([80b9851](https://github.com/voidput/starorg-codex/commit/80b9851d0844e0dd329d632f72d88eefb146fb49))
* **app:** the LAN view and overlay cards say what they are, not "later release" ([b02dddb](https://github.com/voidput/starorg-codex/commit/b02dddb8038a37769a89f1fd8efded26b90e3f48))
* **app:** the re-apply banner says what changed and why; fewer false re-applies ([082a5f6](https://github.com/voidput/starorg-codex/commit/082a5f64213cdbb9cc847b4b5b96111a61008c22))
* **app:** the re-apply box lists what changed and names the cause ([6e19d79](https://github.com/voidput/starorg-codex/commit/6e19d7946e8025752cdea9566f7e8bfefd1ac460))
* **app:** the stream overlay's words for qt_available, and the contract samples with the new rule ([e4e43e6](https://github.com/voidput/starorg-codex/commit/e4e43e6b26cff150a630ef487afb438a3d2e096b))
* **app:** three missile alert stages and ten recorded voice packs ([112e398](https://github.com/voidput/starorg-codex/commit/112e398ad00d9c79f56d2860182017e2ad227fe8))
* **cockpit:** damage flash on the Hull and Shields gauges ([05d7f6a](https://github.com/voidput/starorg-codex/commit/05d7f6a39152d8335aad70ae1409d443e39b6394))
* **enhance:** [BP Owned] title tag on by default ([d3e6996](https://github.com/voidput/starorg-codex/commit/d3e699640042bf357cfd1e7e42a8e6f3499e2f1a))
* **enhance:** [BP Owned] title tag on by default ([aa6fd34](https://github.com/voidput/starorg-codex/commit/aa6fd344dc5c5be0602e7949c6132ed0bfbb14cb))
* **enhance:** output version 20 for the [BP Owned] default ([24b5410](https://github.com/voidput/starorg-codex/commit/24b54108c61a3068af1676b4adffe55b531beee6))
* **gamedata:** NPCs that carry a body-loot archetype by their record's name ([1fa42d1](https://github.com/voidput/starorg-codex/commit/1fa42d148f96829fe235d615db9aa6314ac3b14a))
* **lan:** Full screen button on the paired page's bar ([40e04fa](https://github.com/voidput/starorg-codex/commit/40e04fa186e0ea8eecd9cc316693ddf0a6e4a1fa))
* **loot:** enemy drops on the Loot screen, with Containers, Loose and NPCs switches ([c3eacc4](https://github.com/voidput/starorg-codex/commit/c3eacc4f5814c07e42d55da9f4a3c4b5b238ca30))
* **mcp:** NPCs that carry an item in where_found, how_to_obtain and the hints ([bc22df4](https://github.com/voidput/starorg-codex/commit/bc22df4e22dd443a6819c550a044d07835c9a8e7))
* **obtain:** Carried by line in WHERE TO GET ([e5c3a3c](https://github.com/voidput/starorg-codex/commit/e5c3a3cb79cb6ffffaecbdfe8ae65ce4815d0798))
* **obtain:** Carried by line, NPC carriers in MCP and the Loot screen ([e2ee2a2](https://github.com/voidput/starorg-codex/commit/e2ee2a2c562283d8ccbec860b2ab02a7e229c476))
* **overlay:** Look editor, honest switches, docs for the overlay and LAN view ([b45dd6a](https://github.com/voidput/starorg-codex/commit/b45dd6a608e63f8981eb88f3e9a4d4c62f0a9125))
* **scripts:** voice_packs.py build and check make a pack from raw recordings ([bc81e3b](https://github.com/voidput/starorg-codex/commit/bc81e3b3084da4f6fa96d4c72bdda9e611373a44))
* **telemetry:** alert edge frame on the display window and LAN view ([d070ef5](https://github.com/voidput/starorg-codex/commit/d070ef57714c8165803cc0e3280ec724fc804d92))
* **telemetry:** alert edge, full screen on the LAN page, link diagram, damage flash ([2b1eb75](https://github.com/voidput/starorg-codex/commit/2b1eb75593cd66ebe0b0495c85646100a7031187))
* **telemetry:** bundled voice packs for spoken callouts, resolved on the PC ([9925e13](https://github.com/voidput/starorg-codex/commit/9925e13fa3166b92282ca327dc41c15dda4fa292))
* **telemetry:** estimated minimum altitude for quantum travel, and quantum jump speed ([69ed945](https://github.com/voidput/starorg-codex/commit/69ed9450fd25aa0de47a2e6d154db8c7f1d6da6f))
* **telemetry:** PC app to game link diagram under the standby ([0d05895](https://github.com/voidput/starorg-codex/commit/0d058951a33f7291c731f755f440bfecac4a08b3))
* **telemetry:** quantum floor per planet and moon from game-bodies, and the qt_available alert ([5d05c02](https://github.com/voidput/starorg-codex/commit/5d05c023c9d2a6a0fe5185afc5927d88c3f3261f))
* **telemetry:** three missile alert stages (lock, locked, inbound) replace the missile warning ([0d8bade](https://github.com/voidput/starorg-codex/commit/0d8bade9c9b5098f78379f06839890ccecd62c92))


### Bug Fixes

* **app:** a higher missile stage goes ahead of an older alert of its severity in the sound queue ([0f3bca8](https://github.com/voidput/starorg-codex/commit/0f3bca8e7350d23313ad8079ddd5aa13175d815c))
* **app:** a voice line speaks the words when audio is not running, and its hold counts the load ([1e9f29e](https://github.com/voidput/starorg-codex/commit/1e9f29e75b026fdf009271b016c8dc8b53978a72))
* **app:** a window's start never lands inside the background stream's start and let-go ([7ec792d](https://github.com/voidput/starorg-codex/commit/7ec792df30fa05a2d3e29404fd727eb34b074ed9))
* **app:** an alert raised as a stream opens reaches it however late the pump starts ([6c0df0f](https://github.com/voidput/starorg-codex/commit/6c0df0f2ad4311af610a42144d117d6b6ea0b54a))
* **app:** callouts default to this computer's voice; missile inbound cuts off any line ([a9b632d](https://github.com/voidput/starorg-codex/commit/a9b632d379294c97c396bfdc89c8a1c48b682427))
* **app:** cockpit quantum floor wording and jump speed plausibility ([e1ee1b4](https://github.com/voidput/starorg-codex/commit/e1ee1b4c82a67adde054b018c06be065837a783f))
* **app:** forget marks the shared setting, one auto-sync per store, setting warning on the Blueprints screen ([52cb1d6](https://github.com/voidput/starorg-codex/commit/52cb1d66bb941002256e026cfc9cfe29f8ef1ecb))
* **app:** HOTFIX shares LIVE's character setting and StarOrg sync; PTU never syncs ([6e0da28](https://github.com/voidput/starorg-codex/commit/6e0da286ed37c1deb374e3188bc9fb4224a2e5cb))
* **app:** overlay editor keyed per overlay, answers applied in request order, page count worded as pages ([bc7d22a](https://github.com/voidput/starorg-codex/commit/bc7d22adff6114cbbd2c596ce295008e07cdbb8a))
* **app:** quantum spool and calibration percent cut, not rounded, so 100% shows only when done ([27e7182](https://github.com/voidput/starorg-codex/commit/27e7182404e6042b2ca5ec570c630d55abfec7f8))
* **app:** replays get the selected channel's quantum floors; LAN test with a floor ([e6f152c](https://github.com/voidput/starorg-codex/commit/e6f152ce0a542901a42095f648e92e3e0506bb61))
* **app:** say the WHERE TO GET lines were not ready instead of "changed since the last apply" ([7b797ec](https://github.com/voidput/starorg-codex/commit/7b797ec58a80ff378db070c1343fd3cca254181e))
* **app:** the LAN view plays alert sounds one at a time through the same queue as the app ([f361b46](https://github.com/voidput/starorg-codex/commit/f361b46fe24378b1bb2f279c736aed0d915ca80c))
* **app:** the pairing link wraps inside its card, and LAN view wording after the release review ([4f28c85](https://github.com/voidput/starorg-codex/commit/4f28c85fbde8ee61cefbb1427e3a419b7527cb94))
* **app:** window start vs background stream race, alert baseline; deflake tests ([866faf0](https://github.com/voidput/starorg-codex/commit/866faf03fc0e050527a30464d783a7628f72a512))
* **blueprints:** a marker that does not read merges nothing; prune merge backups when saved ([fe9d8c1](https://github.com/voidput/starorg-codex/commit/fe9d8c1c5aacfeb081f76622ae95f920f30681bf))
* **blueprints:** HOTFIX blueprints count for LIVE ([805ea3d](https://github.com/voidput/starorg-codex/commit/805ea3d51b05e0821e50f8f18af3ce2f83b503a7))
* **blueprints:** HOTFIX blueprints count for LIVE ([860b9cd](https://github.com/voidput/starorg-codex/commit/860b9cdec4d786d4f4c8a6b4ab99cb8740980d53))
* **blueprints:** the HOTFIX merge keeps LIVE's entries and brings only names never merged ([0408594](https://github.com/voidput/starorg-codex/commit/04085945ceb90e96f13b118db5cbf098a6892397))
* **blueprints:** the next scan reports a HOTFIX merge a read did ([86c8a24](https://github.com/voidput/starorg-codex/commit/86c8a24737a2218fbcbd70ddb71a9faf739badc5))
* **cli,mcp:** shared character setting, LIVE-only sync note, read-only MCP owned reads ([a71aea6](https://github.com/voidput/starorg-codex/commit/a71aea6e91bf4a7885522f0d2ad2b04991d58553))
* **cli:** HOTFIX takes LIVE's blueprint lock and says it shares LIVE's blueprints ([2ac8054](https://github.com/voidput/starorg-codex/commit/2ac80545dec6c53cedc830a4a27f95b05709502e))
* **cockpit:** hull critical hysteresis, a rate-safe blink and a readable small hit ([0229491](https://github.com/voidput/starorg-codex/commit/022949161d7811154026924ef8169c398b1006bd))
* **core:** colour variants sharing a description keep the carriers they share ([bf5cac8](https://github.com/voidput/starorg-codex/commit/bf5cac86f04f9bf35eb3efbbc53df816b6fa0e01))
* **core:** count a file hard-linked twice in a cache folder once ([d4cb620](https://github.com/voidput/starorg-codex/commit/d4cb62026696e0e2c7295f57fcd75ba2b294f86b))
* **core:** description blocks stay out of names; variants keep shared carriers ([a86145d](https://github.com/voidput/starorg-codex/commit/a86145d6a9037f4e5b08b03477be37ef7bf7ec15))
* **core:** no stat block or WHERE TO GET in a key the game shows as a name ([883a19e](https://github.com/voidput/starorg-codex/commit/883a19e2c16ba90486269cae7d2068cf07ce148e))
* **core:** no title tag on a contract title key that also names a vehicle ([a1cadd7](https://github.com/voidput/starorg-codex/commit/a1cadd7df296591fe14b318ae3b5ba1ad5c5ba8b))
* **core:** one character setting for LIVE and HOTFIX, LIVE-only StarOrg sync ([174ee3b](https://github.com/voidput/starorg-codex/commit/174ee3bfab84f5edcb871692b6b012bbd3e17ac9))
* **core:** one owned-blueprint predicate for status and generator; truthful notes ([6c27ed6](https://github.com/voidput/starorg-codex/commit/6c27ed6858e6a08a0b8ed7a747d4e7bfd89f1db8))
* **core:** say why a channel needs a re-apply; drop false patch and owned reasons ([3404eae](https://github.com/voidput/starorg-codex/commit/3404eae4bf1ab4a5f1688b8fc14fdef73af13073))
* **core:** treat &lt;-=MISSING=-&gt; as placeholder text ([70595e3](https://github.com/voidput/starorg-codex/commit/70595e32134bc5277b4d8530e76b82bf99ac53af))
* **gamedata:** keep inventory items NPC loadouts carry ([b9e8639](https://github.com/voidput/starorg-codex/commit/b9e86391f4cc8ca62fc9b546139b904ab2d3297d))
* **lan:** a Remove the list could not save says so beside the device list, notes it in Activity and is saved by the next write ([c822a62](https://github.com/voidput/starorg-codex/commit/c822a62625b861e0cb9a784824b3dcddc439e356))
* **lan:** LAN view refuses the stream overlay's port ([157d152](https://github.com/voidput/starorg-codex/commit/157d15240806b135d401159f0b74a559f200d249))
* **lan:** no old alert edge after removal; a failed full screen exit says so ([e9677f9](https://github.com/voidput/starorg-codex/commit/e9677f9e7261b0564e8457cc2362b0c6f67d8400))
* **lan:** Remove ends the device's sessions and streams even when the device list cannot be saved ([add088c](https://github.com/voidput/starorg-codex/commit/add088c19560c11381a290f36f075a302fdb2080))
* **loot:** a carried row says can spawn carrying when grouped by slot ([4dd56bb](https://github.com/voidput/starorg-codex/commit/4dd56bb0992bd370bf59277843af289e97b4bdce))
* **loot:** carried drops count as on an NPC, not worn; contract unions and clippy ([86b2feb](https://github.com/voidput/starorg-codex/commit/86b2feb90d751ab71289ee2a7a6842c57e1a1607))
* **mcp:** app versions sharing a cache keep each other's datasets and WHERE TO GET hints ([a800056](https://github.com/voidput/starorg-codex/commit/a800056fec0833e93670cbe32a57025a049a1b1c))
* **mcp:** app versions sharing a cache keep each other's datasets and WHERE TO GET hints ([9315ac6](https://github.com/voidput/starorg-codex/commit/9315ac6f313390e1bf383fd7683206b09f394556))
* **mcp:** carrier groups by name, enemy gangs named, a bar for a line alone ([4e665a7](https://github.com/voidput/starorg-codex/commit/4e665a7540359354c364b77ff2ee4c9a1addddce))
* **mcp:** carriers from loadouts only, grouped by combatant gang ([b102ba3](https://github.com/voidput/starorg-codex/commit/b102ba3cf1b3e8c56b62daff385c3f1c7d46f504))
* **mcp:** keep another version's datasets while its hooks read only the stored hints ([9be1ba0](https://github.com/voidput/starorg-codex/commit/9be1ba01e874115897469feb6d2d233920bf9e80))
* **mcp:** obtain hints watch the keyed loadouts file after the merge ([aee153d](https://github.com/voidput/starorg-codex/commit/aee153d63edfb78261d11c93cf8bc088c175d2b1))
* **mcp:** take over earlier files cheaply and never touch another version's dataset ([9378fe1](https://github.com/voidput/starorg-codex/commit/9378fe1caff81c3c6d673e03da9d75b9712de764))
* **overlay:** do not list your handle in Shows or the warning while nothing serves it ([b8face2](https://github.com/voidput/starorg-codex/commit/b8face2672bb56b11edfa58cd7cb9f282e39acf2))
* **overlay:** serve the quantum spool cut to whole percent and the handle only once a source exists ([f830a6c](https://github.com/voidput/starorg-codex/commit/f830a6c45ab28050f821e476d562146d545455f9))
* **telemetry:** alert edge blinks at most 3 times a second, with a visible dim step ([b3b81f1](https://github.com/voidput/starorg-codex/commit/b3b81f1440c1b0274ae12bcb3bee899fedb585a4))
* **telemetry:** hold the last body's quantum floor; qt_available starts over on a new body ([a0c9220](https://github.com/voidput/starorg-codex/commit/a0c9220a9f0e27df8483dcfd9797f6903c61f4c4))
* **telemetry:** iterate the voice pack lines by key in the index test ([e20002b](https://github.com/voidput/starorg-codex/commit/e20002b1c62c1649bfaab6c4f201dd3faad580f6))
* **telemetry:** link diagram draws a missing USER.cfg line as broken, with a × ([c69681c](https://github.com/voidput/starorg-codex/commit/c69681cc618216a7f41932a786531056a8968151))
* **telemetry:** missile inbound cools down for 2 s, so a second missile is called out at once ([16b894c](https://github.com/voidput/starorg-codex/commit/16b894c270c7fb624f5ebeee5a74b102f38e2ea9))
* **telemetry:** no quantum floor at a gas giant or its orbital stations ([d94be96](https://github.com/voidput/starorg-codex/commit/d94be96057b82d152758fd628c04b647b3bb13b9))

## [1.12.0](https://github.com/voidput/starorg-codex/compare/v1.11.0...v1.12.0) (2026-12-22)


### Features

* Added in, the game version that added a blueprint or mission ([9afc22c](https://github.com/voidput/starorg-codex/commit/9afc22c6b05d357fcfc195827c8e243b50133f58))
* **app:** a developer-only LAN view card, hidden in every shipped build ([c8b3ce9](https://github.com/voidput/starorg-codex/commit/c8b3ce9b6a59eb32244e8e515a97b90289fb5fc7))
* **app:** a telemetry display window opens from the Live telemetry page ([1484ffa](https://github.com/voidput/starorg-codex/commit/1484ffa3cb5d36fa5c4c1ea16307dd9b1a5a5a59)), refs [#104](https://github.com/voidput/starorg-codex/issues/104)
* **app:** Added in chip, New in filter and Added in sort on Blueprints ([40a1abd](https://github.com/voidput/starorg-codex/commit/40a1abd3d1458df88f7502c221ad9b3951d9c7a9))
* **app:** alert sound library commands and contract ([7b40124](https://github.com/voidput/starorg-codex/commit/7b401240a8bcd683d886aaf4bd34f832e7c27e1e))
* **app:** blueprint finder missions show every faction's reputation change ([66d0283](https://github.com/voidput/starorg-codex/commit/66d028376b34cf32ceee97686510a9f4f89b5123))
* **app:** COCKPIT group, Pair a device, Follow what I'm doing, refinery orders, Plan materials, ship model ([ccfa6a9](https://github.com/voidput/starorg-codex/commit/ccfa6a900fe544ab64aaf6f37431796ebc3bff03))
* **app:** COCKPIT sidebar group, Pair a device, Follow what I'm doing ([69ff461](https://github.com/voidput/starorg-codex/commit/69ff461fab4b6b0ba4ddbb7f6cc784f65bd1c13b))
* **app:** farm and cooldown stage helpers, the mock farm and a quiet demo state ([50d65b5](https://github.com/voidput/starorg-codex/commit/50d65b54f98814cb6cca79fc2488053ef3c86614))
* **app:** Farming now, cooldown stages and window bars, quiet mode on the Missions tab ([fbe5716](https://github.com/voidput/starorg-codex/commit/fbe5716c008b16188195371a49156d4126a1b4cf))
* **app:** find the game's port and passphrase on every attempt, typed passphrase in memory ([d3a1ca7](https://github.com/voidput/starorg-codex/commit/d3a1ca7aefa8a592c64bfdea7aea9345075ae588))
* **app:** finder and telemetry list each faction's affinity ([1daa236](https://github.com/voidput/starorg-codex/commit/1daa23629433732695caaebf0a12eb5308b54d93))
* **app:** hand-written HMAC and the device side of LAN view pairing ([c853e43](https://github.com/voidput/starorg-codex/commit/c853e4396182e9e8b2c388f53a5c9131382909d5))
* **app:** lamps, quantum strip, place and seat on the Now tab and the glance bar ([f744970](https://github.com/voidput/starorg-codex/commit/f744970dfad723a3c846a4e41158016e8315e41e))
* **app:** LAN and display actions, ship maker theme, cache handling, apply on game close, cockpit stage 1 ([888c364](https://github.com/voidput/starorg-codex/commit/888c36416b04cc4bb0fb95dc594492416167a42c))
* **app:** LAN view host with pairing and signed sessions, unavailable in shipped builds ([c8314d2](https://github.com/voidput/starorg-codex/commit/c8314d23b91c8f7b2850bc2086cae8010a0d7a19))
* **app:** LAN view's paired page as a second Vite entry ([4b229b8](https://github.com/voidput/starorg-codex/commit/4b229b8e815f9773f4c2df851cdf8399f6faf9d3))
* **app:** passphrase refused is its own state, with a field to type it ([f982355](https://github.com/voidput/starorg-codex/commit/f9823553f77e5cd6b1639b144056a7ae91b2635b))
* **app:** Play time and Ships on the Stats tab, the away view and arena chip on Now ([0f0ef6c](https://github.com/voidput/starorg-codex/commit/0f0ef6c84490259f9ca9fc280e292d9c34ebb8ab))
* **app:** play time, ships, seats and away view logic, and the store's totals ([c80be02](https://github.com/voidput/starorg-codex/commit/c80be02c9eb646949509cf91ca90b1bb12d5f058))
* **app:** refinery events in the Session timeline and the ATC hint in the Where line ([bf828e6](https://github.com/voidput/starorg-codex/commit/bf828e6ee1066111efd0fc1c47610e6e51296019))
* **app:** session card, server and timeline logic, and the mock's summary ([b8972ee](https://github.com/voidput/starorg-codex/commit/b8972ee572bfe92085ee42c74582298a0dd4b4ce))
* **app:** Session tab with This session and Server cards and a highlights timeline ([badc111](https://github.com/voidput/starorg-codex/commit/badc11113007075312fd262ae6f450c232d70ec4))
* **app:** Settings as a tree, Live telemetry quick settings, bridge root page ([575c60d](https://github.com/voidput/starorg-codex/commit/575c60d9aee39d2763dc37ad117ba7070c137eb2))
* **app:** show the displayinfo line in Settings and this PC's fps on the Server card ([ef474c4](https://github.com/voidput/starorg-codex/commit/ef474c4a8af7dc51959e6a953e8f528071c61a11))
* **app:** Sounds settings, playback engine and quick Mute ([3214db8](https://github.com/voidput/starorg-codex/commit/3214db83f43330455668a779c735cc99332b56f7))
* **app:** telemetry display in Windowed, Borderless or Fullscreen ([fec065a](https://github.com/voidput/starorg-codex/commit/fec065a47ddc718901c99920c32a0e0d980f1f9e))
* **app:** telemetry display window for the Xeneon Edge (touch) ([9cf66b5](https://github.com/voidput/starorg-codex/commit/9cf66b5cbdada380c20b0359e8bc095c8039dd58))
* **app:** the display's wide cockpit layout ([367c97e](https://github.com/voidput/starorg-codex/commit/367c97ec4c62ad9d756b9e692806cbc2ec6737cb)), refs [#104](https://github.com/voidput/starorg-codex/issues/104)
* **app:** the pairing screen says QR is safer and carries the unofficial line ([2d5850b](https://github.com/voidput/starorg-codex/commit/2d5850bf817cbdfbeb6a7d844bd89a828430a5cc))
* **app:** the Store build asks the Microsoft Store whether an update is waiting ([058ad94](https://github.com/voidput/starorg-codex/commit/058ad94ae4dab8eb7e46efccb79c00785a3765db))
* **app:** the Store build asks the Microsoft Store whether an update is waiting ([d866d3b](https://github.com/voidput/starorg-codex/commit/d866d3b8c204b9064787996a3d8eea8da1b2ba9d)), refs [#110](https://github.com/voidput/starorg-codex/issues/110)
* **app:** when blueprints and missions were added, in the finder contract ([77ab590](https://github.com/voidput/starorg-codex/commit/77ab590a45467c32cd5febb0234a63b8a2f64848))
* **blueprints:** finder missions carry their contract ids ([da79ce0](https://github.com/voidput/starorg-codex/commit/da79ce01d573fac1e1cb081c104462521f09a637))
* **blueprints:** summed materials for the Plan list, owned blueprints left out ([009e0ff](https://github.com/voidput/starorg-codex/commit/009e0ff1991344695171b285294513dadf6b2aaa))
* **cockpit:** hold and arm state machine, cockpit control map, Cockpit buttons setting ([f115471](https://github.com/voidput/starorg-codex/commit/f11547141f8addd8ca79ebff5998fd03706be2ab))
* **cockpit:** the cockpit's lamps and readouts are buttons, with press and hold ([e6f6e91](https://github.com/voidput/starorg-codex/commit/e6f6e9171bb6f62ebc3f65ddc20b0de5c383f704))
* configurable alert sounds (app side) ([863cf6a](https://github.com/voidput/starorg-codex/commit/863cf6a746612d33899083e89a9bfb3f95d75e1d))
* **core:** [lan] settings for the LAN view ([1caaec5](https://github.com/voidput/starorg-codex/commit/1caaec511cfaed47091cadca198566d4d7243b79))
* **core:** alert sound choices, plans and an own-sound library ([4b2e0d4](https://github.com/voidput/starorg-codex/commit/4b2e0d405ce5ec448edf076bfbe20a1e4612615a))
* **core:** first-seen index, local record and their merge ([0bac102](https://github.com/voidput/starorg-codex/commit/0bac102c6a3b91662ef9ff885204bf5335be8bfe))
* **core:** manage the game's displayinfo line in USER.cfg with telemetry ([b038ff7](https://github.com/voidput/starorg-codex/commit/b038ff7f7d7d9304f094c6e4e129333fa9df195e))
* **core:** passphrase candidates, port 2942 and the game's own address from Game.log ([e131686](https://github.com/voidput/starorg-codex/commit/e131686b98476579f703a817e49da8494a9e4049))
* **core:** reputation per faction and outcome, in a fixed order ([5b51317](https://github.com/voidput/starorg-codex/commit/5b51317b549fce50dfafe64e7399df2a184b55aa))
* **display:** compact bar, dense Actions pad, on-foot buttons, and the display starts the stream itself ([7095408](https://github.com/voidput/starorg-codex/commit/7095408de80b5d1942401e883277207211eac136))
* **display:** open the telemetry display when the game starts, without taking focus ([e32f602](https://github.com/voidput/starorg-codex/commit/e32f6024d46a69a7b125e5d02cc681cbc57c8762))
* **enhance:** MISSION DETAILS lists every faction's reputation ([d92b4b6](https://github.com/voidput/starorg-codex/commit/d92b4b6f831a5ea17bdfc44aa8b9f73bdd04516a))
* **gamedata:** read the reputation scope of every contract reputation entry ([9888dd5](https://github.com/voidput/starorg-codex/commit/9888dd5c5c1abb9f3b2723ab21c13bf9c8dfc637))
* LAN view stages 1-3, unavailable in shipped builds ([fe4a0fe](https://github.com/voidput/starorg-codex/commit/fe4a0fe0bed633dacdb76183e51fb4c7d7402947))
* **lan:** pairing QR code on the developer LAN card ([419d715](https://github.com/voidput/starorg-codex/commit/419d715b057886840b57b5bb5225e3b6c9c5bdd3))
* **lan:** pairing refusal reasons, New code, a stream held for a paired device ([11ec4c8](https://github.com/voidput/starorg-codex/commit/11ec4c8562d24e446d9b6600e411be0c63209009))
* **lan:** starorg-lan transport crate for the LAN view ([a273c72](https://github.com/voidput/starorg-codex/commit/a273c724b9369717344fe7d0a0fadfdf763701af))
* **lan:** the address is automatic, a typed one only on request ([7153a0d](https://github.com/voidput/starorg-codex/commit/7153a0d22b9e5a18eb8d5f7a6c43631ff17bec90))
* manage the game's displayinfo USER.cfg line and show this PC's fps ([1270bba](https://github.com/voidput/starorg-codex/commit/1270bba968cbd7d31c0d45f0e4d9390bbe7390e3))
* **mining:** refinery orders with countdowns, marked READY from the Game.log notice ([cdbd228](https://github.com/voidput/starorg-codex/commit/cdbd2288c630a27c8bcb7c6541755ea61cdb1a7d))
* mission reputation for every faction a contract changes ([1ff5269](https://github.com/voidput/starorg-codex/commit/1ff52695b677b9a24973136189c0c23f28309fd9))
* **missions:** per-faction reputation title tag and affinity lines ([0ca9805](https://github.com/voidput/starorg-codex/commit/0ca980530e3ef11182875c44d2ac43cc4b0cc646))
* **missions:** per-faction reputation title tag and affinity lines, each a setting ([0d76f96](https://github.com/voidput/starorg-codex/commit/0d76f96daae9043de28f94ff70d303f4525b39ec))
* **net:** read first-seen.json from the dumps repository's main branch ([8b56408](https://github.com/voidput/starorg-codex/commit/8b564086fda7dacd18e602d7f2f6a2b44a253cae))
* **overlay:** OBS browser-source overlays with graphic style ([a86d0d3](https://github.com/voidput/starorg-codex/commit/a86d0d3b6b487920b8e57ac6c7424a39f4a46d58))
* **overlay:** the overlay holds the stream only while a page is connected ([418e187](https://github.com/voidput/starorg-codex/commit/418e1872bd1abe1ba13205a6c7ab86b296bd790b))
* **remote:** the paired phone view adapts to upright and lying phones ([32352c1](https://github.com/voidput/starorg-codex/commit/32352c12dcebedd7d961baa8b35c9564affb73eb))
* **telemetry:** 3D model of the current ship on the Cockpit, closed by default ([fc74594](https://github.com/voidput/starorg-codex/commit/fc74594122f9918006fe5776108f033d6f09a0a3))
* **telemetry:** ask which port counts, and remember a typed passphrase on request ([99c1fe6](https://github.com/voidput/starorg-codex/commit/99c1fe6f8c2ff1eba97c6f862a79ba0ac99b1ef6))
* **telemetry:** dial loop tries addresses and passphrases, refusal is its own state ([ff3a187](https://github.com/voidput/starorg-codex/commit/ff3a187cdf1233b172674476f98a3d9d13ff8569))
* **telemetry:** farm rows, cooldown stages and the contract ready alert (package B fold, host, contract) ([55b7693](https://github.com/voidput/starorg-codex/commit/55b76935760515f42be7c4c48b92fea01ac79da4))
* **telemetry:** long-term totals: menu and arena time, launches, seat time and flights ([fe87d0b](https://github.com/voidput/starorg-codex/commit/fe87d0b317163ebffd607248f466f19cf721fc00))
* **telemetry:** missile lock alert when the MISL lamp goes minor ([65762a9](https://github.com/voidput/starorg-codex/commit/65762a9d4b640f5930a254a9e5318948de815e1f))
* **telemetry:** more live info on the telemetry page (ship, location, farm, session, long-term stats) ([2d73115](https://github.com/voidput/starorg-codex/commit/2d73115a312b139ccd2e43d6f88742fdade01726))
* **telemetry:** port notice (Use / Keep) and opt-in Remember passphrase ([4299a99](https://github.com/voidput/starorg-codex/commit/4299a99253e943354b1a2fe00a8ec146a0887137))
* **telemetry:** read this PC's fps, frame and GPU time and shard from game.debug ([7c52493](https://github.com/voidput/starorg-codex/commit/7c524930ef87bcb660f634965093ea1e9cc22dba))
* **telemetry:** refinery done event and ATC place hint from Game.log ([37f6de4](https://github.com/voidput/starorg-codex/commit/37f6de48af0e465075d41c5b6c2131061d22ef0b))
* **telemetry:** refinery done event and ATC place hint from Game.log ([2047a8b](https://github.com/voidput/starorg-codex/commit/2047a8bca6278e5668953ff3a607758fb58e7aa9))
* **telemetry:** session summary, server debug values and shard instance from Game.log ([c672937](https://github.com/voidput/starorg-codex/commit/c67293729a1a4252aac432262f2eeaf261e06839))
* **telemetry:** ship and place values from the frame (package A fold, contract, mock) ([6e846fc](https://github.com/voidput/starorg-codex/commit/6e846fce967fae907c228fd2f140612fc1ae595a))
* **telemetry:** sound plans on alerts and Game.log event sounds ([2be0038](https://github.com/voidput/starorg-codex/commit/2be0038283d81d8488052794423961ee679e7d81))
* **telemetry:** the player's context from a snapshot, with a hold before a page follows it ([b95480d](https://github.com/voidput/starorg-codex/commit/b95480d641c3af8ae1431822702365ccc0c1fe75))
* **telemetry:** windows hold the stream; release and a status event ([2e3fb0c](https://github.com/voidput/starorg-codex/commit/2e3fb0cc17c046cd8f69d68ea4e7c9d9cbffc07b)), refs [#104](https://github.com/voidput/starorg-codex/issues/104)


### Bug Fixes

* **app:** a paired device shows no dialling notes or passphrase field ([ba58566](https://github.com/voidput/starorg-codex/commit/ba58566fcfc5f3c7854feac1704a289e2e65840d))
* **app:** a relay Sign out that leaves the keyring copy says it signed out ([6859d34](https://github.com/voidput/starorg-codex/commit/6859d3404da03d4b6ba0140c7c7ed429beb988a6))
* **app:** a UEX token removal the keyring refused says the token is no longer used, and the card shows it ([f1a14b5](https://github.com/voidput/starorg-codex/commit/f1a14b55f1f3c86f9e5a168289db5a361ccdfbc0))
* **app:** compact Added chip in lists and tiles, Mission new in, re-ask while the index downloads ([e0d1bce](https://github.com/voidput/starorg-codex/commit/e0d1bcee1a0f620c7df9597859453b76c04dd8e5))
* **app:** display swipe, page focus, wide Missions and Session, replay frames ([2003f57](https://github.com/voidput/starorg-codex/commit/2003f57ce49c5198b88d8d81c065527da2e46c04))
* **app:** one sound owner across windows, a mute-only command, playback that stops ([df517b6](https://github.com/voidput/starorg-codex/commit/df517b68c365483ce417457619d7bcf91843fb04))
* **app:** opening the Microsoft Store link logs the Store app, not the browser ([cb1b661](https://github.com/voidput/starorg-codex/commit/cb1b661d00d29d1287e90b42bcc6674be9bd45b0)), refs [#110](https://github.com/voidput/starorg-codex/issues/110)
* **app:** render-display filter matches plain text, never a pattern from argv ([9822a1e](https://github.com/voidput/starorg-codex/commit/9822a1ea913602946fac184fcbc0996aa480a3b8))
* **app:** settings search lands on its control, rail is all tab stops, Live telemetry wording ([9660bae](https://github.com/voidput/starorg-codex/commit/9660bae75434b78935841196547c049b43ccb155))
* **app:** Settings update renders open Online and privacy before waiting ([9a8316d](https://github.com/voidput/starorg-codex/commit/9a8316d54a2ea11a25c4df499aea56e547cea624))
* **app:** Sounds settings: 44 px touch targets, aligned sliders, library hints ([bdfc52c](https://github.com/voidput/starorg-codex/commit/bdfc52c917eeb32549c6097d1d2039f49236abf1))
* **app:** Store "could not tell" keeps the Windows error code for Activity ([168517b](https://github.com/voidput/starorg-codex/commit/168517bf60cbe40dfcc7771720128725bbc52f13)), refs [#110](https://github.com/voidput/starorg-codex/issues/110)
* **app:** the away block's Contracts completed follows the run history ([d0c9dba](https://github.com/voidput/starorg-codex/commit/d0c9dbacfb87243274251a7d6e4474120852e998))
* **app:** the away card announces only its state, not the duration every 15 s ([d130f58](https://github.com/voidput/starorg-codex/commit/d130f5837e5d3d232fc6e123691c8ba8d74c9887))
* **app:** the blind seat rule on the glance bar and the warnings, and speed only when it reads 0 ([4fcc7f8](https://github.com/voidput/starorg-codex/commit/4fcc7f8b40d60445928cc1da22ddedee0a3d36ad))
* **app:** the developer LAN card stops polling once LAN view is unavailable ([dfee56c](https://github.com/voidput/starorg-codex/commit/dfee56cd61bf7e99d22be71fa4d77bb9eafe162b))
* **app:** the display restores fullscreen only where it can place itself ([e27be92](https://github.com/voidput/starorg-codex/commit/e27be925c9443025953c32691017b99e3515ac71))
* **app:** the finder says when the first-seen index is still downloading ([536a444](https://github.com/voidput/starorg-codex/commit/536a4442568cddbfa71994fca8f9ff8c7d3e6fd0))
* **app:** the glance bar keeps the CrimeStat chip and the warning count in a narrow window ([1725a96](https://github.com/voidput/starorg-codex/commit/1725a964b832bdc439f714ad9477b18921e46b94))
* **app:** the last disconnect reads connected for, not server up ([e3d18f2](https://github.com/voidput/starorg-codex/commit/e3d18f28dbafc6cd12d961a8b986b20120c3a719))
* **app:** the paired page has no Start, shows a reconnect banner and says when it was removed ([bbefed4](https://github.com/voidput/starorg-codex/commit/bbefed4aeab23bd568e9241977b69a28e8c7b9b7))
* **app:** the relay card says checking while the keyring is read for another step ([ce5a686](https://github.com/voidput/starorg-codex/commit/ce5a686311b04af79c6b8ed93444bdba0173d25c))
* **app:** the Sessions Clear says on screen that it empties the Play time and Ships totals ([1cad378](https://github.com/voidput/starorg-codex/commit/1cad3783b4ce754632125530ec5b09bde56212ea))
* **app:** the settings preview names the guild and the company its Rep tag lists ([d16f8ad](https://github.com/voidput/starorg-codex/commit/d16f8ad1fb6a16308d7fd9e3c7fc65a8c59ab20c))
* **app:** the setup hero wins over 'The game is closed' when it has an action or a problem ([37d75fc](https://github.com/voidput/starorg-codex/commit/37d75fc86f5ae1c06cadd6002acca3d65ea80318))
* **app:** the ship model render script filters shots by substring, not a regex from argv ([66fab08](https://github.com/voidput/starorg-codex/commit/66fab087c0e22dca0df9078d9cc4a4768f10cbb6))
* **app:** This PC on the Now tab without the Server card; the displayinfo hint keeps the away card ([f30d872](https://github.com/voidput/starorg-codex/commit/f30d872a1d973740d980818ec4e60b704ffaec43))
* **blueprints:** never remove a cut name that is a blueprint of its own ([8f514b9](https://github.com/voidput/starorg-codex/commit/8f514b9b9958adaa81f55ec0cf3967b877bfb8f6)), refs [#118](https://github.com/voidput/starorg-codex/issues/118)
* **blueprints:** read Game.log blueprint names that hold quotes ([8c48a61](https://github.com/voidput/starorg-codex/commit/8c48a619c2c6f6df3882070e5721bd788fd62ce4))
* **blueprints:** read Game.log blueprint names that hold quotes ([0cc6f99](https://github.com/voidput/starorg-codex/commit/0cc6f99271d65e5ee06ab2571fb65534769371aa)), refs [#118](https://github.com/voidput/starorg-codex/issues/118)
* **cockpit:** one press per touch on the display, a swipe or lost release sends nothing ([8b6c804](https://github.com/voidput/starorg-codex/commit/8b6c8048cb1161b98b328453a09b353be5a3dcba))
* combined-branch merge corrections ([a28784d](https://github.com/voidput/starorg-codex/commit/a28784d5c082c1685ad3c68b26474119d905d682))
* **core:** a faction's first reputation entry counts, not its largest ([dc0f838](https://github.com/voidput/starorg-codex/commit/dc0f838588cc43b2de63f11eb8015641723757ae))
* **core:** first-seen local record orders builds by version; missions merge over contracts ([882406b](https://github.com/voidput/starorg-codex/commit/882406bb7da57598580c75d4f1f1c12d5bfc3ade))
* **core:** sound lengths read as a decoder reads them; one lock on the library index ([a735cc0](https://github.com/voidput/starorg-codex/commit/a735cc0104d32a7baeec1f0487cb64910fc5041c))
* **core:** the USER.cfg reference copy never keeps a passphrase; a BOM before a line is not part of its name ([f849dcc](https://github.com/voidput/starorg-codex/commit/f849dccb422e6c2f95da1915a7582076c5488479))
* **core:** USER.cfg with a BOM, saved as UTF-16, or read-only on Windows ([a724f63](https://github.com/voidput/starorg-codex/commit/a724f6360fb6a631a73d92f40b33ba9e403ffe94))
* **lan:** a never-connected device says so once, beside its name ([390dc93](https://github.com/voidput/starorg-codex/commit/390dc935288471aa01a98cc0e3f5af85079c8356))
* **lan:** answer over-cap connections off the accept thread ([662333c](https://github.com/voidput/starorg-codex/commit/662333cf8185905554c54a9e3b89f5e1bcc05bf2))
* **lan:** device names drop format and separator characters ([ba96eee](https://github.com/voidput/starorg-codex/commit/ba96eee3319afc1580fd5c58537a8b4b8415fad5))
* **lan:** honest VPN limits, a tested retry, "in use" only while listening ([20531c5](https://github.com/voidput/starorg-codex/commit/20531c501c29775df59ccbb96c7831cbf37ffa19))
* **lan:** one-time session challenges, signed pairing polls, no handles ([dce7b71](https://github.com/voidput/starorg-codex/commit/dce7b714708d2df29598cbb172a81a6126baa749))
* **lan:** replayed and alert frames go through the frame cap; no event built without a stream ([10d273b](https://github.com/voidput/starorg-codex/commit/10d273b38c8aff713742f193b5dbd6eb01d7cd9c))
* **lan:** serve the paired page's static imports only ([671f30c](https://github.com/voidput/starorg-codex/commit/671f30c31d46cffff00335f4b1b8107ba94891a6))
* **missions:** the per-faction Rep tag counts paying factions; affinity-only contracts keep their tag ([842b8d4](https://github.com/voidput/starorg-codex/commit/842b8d41c29300407b4a7c0bfad5a38ba59ac286))
* **relay:** a command answers with the real status, never 'checking' ([99ad432](https://github.com/voidput/starorg-codex/commit/99ad43285ca2773fd9707d9c494394208e0de987))
* **relay:** a hello stuck past the drop's wait is cut off, never sent after the stop ([4d937ca](https://github.com/voidput/starorg-codex/commit/4d937ca53c333f3e273c2b878dfbc5ca49b09ee0))
* **relay:** a kept token whose relay was never read marks every relay at Sign out ([48c274e](https://github.com/voidput/starorg-codex/commit/48c274e2f66a38b03eb3726bfbb7e064b7f6baa2))
* **relay:** a publisher whose watcher cannot start is stopped, never left unwatched ([1e0f582](https://github.com/voidput/starorg-codex/commit/1e0f582c04eb3635b154c9edacba61b6bb269b50))
* **relay:** a renewal kept during a reconcile reaches the publisher it starts; a sign-in ask during another renewal is renewed ([feb0be5](https://github.com/voidput/starorg-codex/commit/feb0be575844afd564f874ab10d9524b83449ff3))
* **relay:** a renewal sends nothing once its publisher is gone and reaches the next one ([89cbd77](https://github.com/voidput/starorg-codex/commit/89cbd7772126f31ae1a35510add8af3e44d61392))
* **relay:** a Sign out over an unread token removes every let-in ([79267b2](https://github.com/voidput/starorg-codex/commit/79267b228e32a950a59fad732cd4e8647206d6e1))
* **relay:** a sign-in of another account with no publisher running holds every start until written ([a446ca5](https://github.com/voidput/starorg-codex/commit/a446ca5c075417c2f38c81ac136f80973fb298fd))
* **relay:** a sign-in to one relay never signs every other relay back in ([b029372](https://github.com/voidput/starorg-codex/commit/b0293722fb17128d5564ea4dee1a67466171a5ca))
* **relay:** a token read from the app folder's file is no known relay at Sign out ([85ded9a](https://github.com/voidput/starorg-codex/commit/85ded9a6220f45f48bdaa385953a75fa7db0d7de))
* **relay:** no hello after a stop, no old account behind a prompt, no switch left on ([62e3af5](https://github.com/voidput/starorg-codex/commit/62e3af5dec57f4a02274ac801ab2bd9374a8d9f1))
* **relay:** remaining stop and sign-out gaps before the relay is switched on ([a6811bf](https://github.com/voidput/starorg-codex/commit/a6811bf539be7f13570643a5419092249d82832d))
* **relay:** Sign out keeps its mark in a second folder when the first refuses it ([ed69da7](https://github.com/voidput/starorg-codex/commit/ed69da764b758e7456d01e63f3dd8a8432ef866c))
* **relay:** Sign out never undone, stops never wait for a renewal or a keyring prompt ([607180e](https://github.com/voidput/starorg-codex/commit/607180e97812f867e6cffb73b60f69bfa638764b))
* **relay:** Sign out reports success only with its mark saved, and names every place that kept the token ([4e71a1f](https://github.com/voidput/starorg-codex/commit/4e71a1f084c31470532191d68875a14f1dcfdfc7))
* **relay:** Sign out says what a sign-out mark that cannot be saved means ([c4b4601](https://github.com/voidput/starorg-codex/commit/c4b4601379cb8972204766324f1875e179ed6a67))
* **relay:** sign-out marks every relay when the kept token is unknown ([b82948b](https://github.com/voidput/starorg-codex/commit/b82948b116c9ae0f3819ecb1227cfdfc266a7b7b))
* **relay:** sign-out marks every relay when the kept token is unknown; watcher starts first ([08a2f71](https://github.com/voidput/starorg-codex/commit/08a2f71cc03be3e7f979bc83764307ad6c23f339))
* **relay:** the watcher starts before the publisher ([a63d81d](https://github.com/voidput/starorg-codex/commit/a63d81d5588813d794ad49d69c7d21b26d22c228))
* **relay:** the watcher's epoch is consumed as soon as the watcher starts ([85ca8ab](https://github.com/voidput/starorg-codex/commit/85ca8abb5d4f97c63551ce3a5487e4314046ca4a))
* **relay:** unreadable sign-out marks ignore a kept token and leave it ([8900827](https://github.com/voidput/starorg-codex/commit/8900827a7f994236237d6e541571a4084b0a1e43))
* review corrections for the overlay hold and cockpit stage 1 ([faf5fe1](https://github.com/voidput/starorg-codex/commit/faf5fe1b61d596694a03beb83fa0eb0275306407))
* **starorg:** a keyring that keeps the old token never blocks the environment switch ([7a741c1](https://github.com/voidput/starorg-codex/commit/7a741c104c226ddbb214386dad4711c360304fd2))
* **telemetry:** a game.debug value that rounds to 0 is no value ([8387d30](https://github.com/voidput/starorg-codex/commit/8387d3072a097a218db51939403397c22e912bcf))
* **telemetry:** a Game.log line without a time plays no event sound ([7c1cd51](https://github.com/voidput/starorg-codex/commit/7c1cd510dec97ab17f1c65876b9956f9acb7f0f2))
* **telemetry:** a joining window gets the current state; a replay is held by its player ([c29e328](https://github.com/voidput/starorg-codex/commit/c29e3283c1c93e4a2dec1940467a63fa42981996))
* **telemetry:** ATC hint ends on a respawn; ATC names keep their own digits ([af1de3e](https://github.com/voidput/starorg-codex/commit/af1de3ef3e28ac436139ecb0bd8d944daccf9042))
* **telemetry:** backups to read are counted before the Game.log reader starts ([ec1b9a5](https://github.com/voidput/starorg-codex/commit/ec1b9a5786e1a9bff45261b16fa59a8b137c33d4))
* **telemetry:** catching up on an old Game.log is not a fresh write ([457dd90](https://github.com/voidput/starorg-codex/commit/457dd904c739b1056ac439b9c655f92dafaf830d))
* **telemetry:** connect to every candidate port at once, so a game that is not running shows in seconds on Windows ([b05120c](https://github.com/voidput/starorg-codex/commit/b05120cc6c6f458e541660a8f845da1a706f7c8d))
* **telemetry:** find the game's port and passphrase; detect the launcher port variable ([8016992](https://github.com/voidput/starorg-codex/commit/801699235b51a4cf19bfff04b782ba17cb5c7034))
* **telemetry:** LAN devices get no passphrase memory or kept port; tests print no memory status ([8817f88](https://github.com/voidput/starorg-codex/commit/8817f88cf1a835f000b79d6368367c7a6759b2fd))
* **telemetry:** mission details show one reputation row per faction in mission text order ([aec4962](https://github.com/voidput/starorg-codex/commit/aec4962edde4b39ac9542c62d58530f331ac882d))
* **telemetry:** pace passphrase tries, trust the log address only while the game runs ([d6f4e66](https://github.com/voidput/starorg-codex/commit/d6f4e6656acf696c7dabcd42022dda31deaa7f47))
* **telemetry:** played time stops at the leave while at the menu ([9bf6fc6](https://github.com/voidput/starorg-codex/commit/9bf6fc6aa8ee07d32057c825dfd42e0a2afa867f))
* **telemetry:** readable action names, and no state shown where the game does not report it ([9ec7a9c](https://github.com/voidput/starorg-codex/commit/9ec7a9ca8048c10fb64dc5befc0b609e5ee9ea1a))
* **telemetry:** refinery_done toasts every notice (cooldown 0) ([69231ec](https://github.com/voidput/starorg-codex/commit/69231ec9748410d870ec978bc5c7e372db634e47))
* **telemetry:** review fixes for the port notice and the remembered passphrase ([49d3be9](https://github.com/voidput/starorg-codex/commit/49d3be9957efd606d5bdb56e710d22b3c0782614))
* **telemetry:** the mock joins before its farm runs, so This session covers them ([e80be68](https://github.com/voidput/starorg-codex/commit/e80be686b34ee8ef324a22ae2427381f39a6199c))
* **telemetry:** the ready alert stores again while the log or backups are read and with new timers ([3f2031e](https://github.com/voidput/starorg-codex/commit/3f2031e479ccda28b5d6d8aeb8e195c94c90b543))
* **tokens:** a system without any keyring service signs out again ([80456d7](https://github.com/voidput/starorg-codex/commit/80456d7aec615eda8a922d127726a70e0c0188b3))
* **tokens:** the D-Bus error name is a Linux-only constant ([6c678fd](https://github.com/voidput/starorg-codex/commit/6c678fd8cd6110fd002a0379631d59aeecd7a460))
* **tokens:** the place a token was kept in is typed, not read from error text ([f5b9120](https://github.com/voidput/starorg-codex/commit/f5b912053a89dc7d9c2fe309852eca37fb964c8e))

## [1.11.0](https://github.com/voidput/starorg-codex/compare/v1.10.0...v1.11.0) (2026-12-19)


### Features

* **app:** a Guaranteed colour token apart from the Owned green ([8e5ca51](https://github.com/voidput/starorg-codex/commit/8e5ca5163bb93593d65846b2048f87cbfc64fbf2))
* **app:** Backups as one timeline of applies, restores and backups ([276fa41](https://github.com/voidput/starorg-codex/commit/276fa4147733d035532029165e58a117283d405f))
* **app:** Blueprints page offers Table, Collection and Plan views ([3bf5194](https://github.com/voidput/starorg-codex/commit/3bf51947603767298d8af69e0f2f4e5b63016c53))
* **app:** Blueprints page with All / Owned modes, mission search and a detail panel ([8567a43](https://github.com/voidput/starorg-codex/commit/8567a43b8b6b681e8a0fe768a79c2e13740ff438))
* **app:** Blueprints Plan lists missions; review fixes for keys, focus, filters and jumps ([a2ab9fd](https://github.com/voidput/starorg-codex/commit/a2ab9fd2e84b9f06088102cf072e98a4ae9b5976))
* **app:** Commodities detail with fact tiles, side-by-side prices and a trade card ([e78e37c](https://github.com/voidput/starorg-codex/commit/e78e37c3136cdc38636bd08b1fd2b4af95160dbe))
* **app:** Diff as one tree of changed records with a field pane and a summary ([6efa23e](https://github.com/voidput/starorg-codex/commit/6efa23e250b2a441e6d40123662ebfea86f0945b))
* **app:** Diff offers the published LIVE builds in its A and B lists ([2d18037](https://github.com/voidput/starorg-codex/commit/2d1803748d10d9899cec5bf2c0fcda67c93c54b3))
* **app:** Diff offers the published LIVE builds in its A and B lists ([b09884e](https://github.com/voidput/starorg-codex/commit/b09884e2ad5edc8888b34032a8da117104f0d523))
* **app:** fleet import leads with the RSI+ export as the supported file ([0705937](https://github.com/voidput/starorg-codex/commit/0705937ecd851e4a1020ba0a81a471190a950fa7))
* **app:** hide channels older than LIVE unless Show older channels is on; header fits narrow windows ([771147a](https://github.com/voidput/starorg-codex/commit/771147a96aef5d47d669e2c9367e8e8fcf2c4e71))
* **app:** Home with one what-to-do-now box, other channels and recent activity ([ac41271](https://github.com/voidput/starorg-codex/commit/ac41271b0d1675c72e53f161981c811d3ab0743c))
* **app:** Live telemetry in six tabs with a glance bar ([b277a25](https://github.com/voidput/starorg-codex/commit/b277a2502d6ecf55c9f3a5803f592dad9f69c44a))
* **app:** new app icon and logo ([f5762e0](https://github.com/voidput/starorg-codex/commit/f5762e0df7bd653096da5e0a7dd78bb7a8fca847))
* **app:** rebuilt Live telemetry page, tray, interface size and narrow layouts ([83e21c6](https://github.com/voidput/starorg-codex/commit/83e21c65abd55e65931aba1cc250ead89c7cf104))
* **app:** Settings in five categories with search ([1048a01](https://github.com/voidput/starorg-codex/commit/1048a01d07e15767d5feb98e235dd81c917b7f7d))
* **app:** Shops opens on a search-first offer table ([a861583](https://github.com/voidput/starorg-codex/commit/a861583854199c589d0ca0b2c855bfe561f66e31))
* **app:** Strings in one Text column with the original struck through below ([93bc603](https://github.com/voidput/starorg-codex/commit/93bc60357fcfb0b080ff11c9914631c98d35d6d9))
* **app:** UI pass, Blueprints views, wizard tag placement and the placeholder fix ([fe5daf7](https://github.com/voidput/starorg-codex/commit/fe5daf7d5bbb285991b8c4ca133bef7fd1cea9cb))
* **app:** Wikelo trade list, recipe cards and a gather checklist kept per trade ([3a86c91](https://github.com/voidput/starorg-codex/commit/3a86c91e39f718f1bd86b122f691521eede552c1))
* **blueprints:** group the finder by mission, with owned and needed per mission ([f4b2a0b](https://github.com/voidput/starorg-codex/commit/f4b2a0b0d1ec6bba3b03da80032a0b47aa939a0e))
* **bridge:** local telemetry bridge for Stream Deck and dash clients ([c87a0a8](https://github.com/voidput/starorg-codex/commit/c87a0a81451692977b3627988b8c2787b15e63f3))
* **enhance:** self-repair time for ship components and weapons ([55aff68](https://github.com/voidput/starorg-codex/commit/55aff68370407744d11eb31f98d26c3e21544608))
* **enhance:** the Self-repair line is on in the Recommended preset ([f63129f](https://github.com/voidput/starorg-codex/commit/f63129f2c929ec5b7127f6216311b0e6bc1fa5ac))
* **enhance:** the Self-repair line is on in the Recommended preset ([d620708](https://github.com/voidput/starorg-codex/commit/d62070853036cdee8fd99d047841a5dc6d29102e))
* live telemetry page, relay sharing (switched off in this release), local bridge, missions from Game.log, patch op add ([33938b1](https://github.com/voidput/starorg-codex/commit/33938b1e8bd0d3014a00ba1c2323c7d0539e78e9))
* **missions:** reputation needed, crime-stat range, cooldown and respawn in MISSION DETAILS ([730a96c](https://github.com/voidput/starorg-codex/commit/730a96c0a39cd1d6087376edd6b8ec985705054a))
* **patches:** loc op add writes a key the stock file lacks ([81d1033](https://github.com/voidput/starorg-codex/commit/81d1033f74829701a5c931354d9435cc5fbcc659))
* **relay:** leave relay sharing out of release builds behind one switch ([2b6cc24](https://github.com/voidput/starorg-codex/commit/2b6cc24152a9084eb157e14aa0130a969f36a51c))
* **relay:** leave relay sharing out of release builds behind one switch ([dbc7b70](https://github.com/voidput/starorg-codex/commit/dbc7b7097c0f0816ce1ab67e675113c07c14e361))
* **telemetry:** missions, cooldown timers and stats from Game.log ([b6b6c4c](https://github.com/voidput/starorg-codex/commit/b6b6c4c837f4bc63dd3a92f4f4086c8c6d199ac9))
* **telemetry:** passphrase, control states, context, more alert rules and Game.log fields ([8857eb9](https://github.com/voidput/starorg-codex/commit/8857eb941b802509fc0e3541d184f69c06d758a1))
* **wizard:** ask where component name tags go (before or after the name) ([ecae385](https://github.com/voidput/starorg-codex/commit/ecae3852784efd1f61e1027dce09a73a1b70bd43))
* **wizard:** default component name tags to after the name ([40ea59a](https://github.com/voidput/starorg-codex/commit/40ea59ad0163c32a13122cbd3df48f71bc35d5b7))


### Not in this release: relay sharing

Sharing live telemetry with a team relay is switched off in 1.11.0: the app shows no relay controls, never connects to a relay and ignores `starorg-codex://relay/join` links. It returns in a later release. The work below is in the code but not reachable in this build.

* **app:** relay settings move to the Live telemetry page ([aa8018e](https://github.com/voidput/starorg-codex/commit/aa8018ef74d85fccb80312970757c1fabeec5d60))
* **app:** relay setup wizard, opened from the Live telemetry settings and page ([71bf981](https://github.com/voidput/starorg-codex/commit/71bf9815efddf8e9e25d62d129e4f46a4bf78e71))
* **app:** Start sharing and Stop sharing buttons replace the relay switch ([1565613](https://github.com/voidput/starorg-codex/commit/15656133816cf84904d01bc3a4b2b158a52552f9))
* **app:** telemetry relay sharing and the starorg-codex:// join link ([4a34d6d](https://github.com/voidput/starorg-codex/commit/4a34d6d2a4ab904ed3baff3f8e84983eb05762b6))
* **relay:** publisher core for a team's own telemetry relay ([65ce06a](https://github.com/voidput/starorg-codex/commit/65ce06abc8696e7f64025499cd2d10853099819f))
* **relay:** Stop sharing keeps the relay sign-in; only Sign out removes it ([76f1c1b](https://github.com/voidput/starorg-codex/commit/76f1c1b2b42f857657354c764eccd2005a7a6bdb))
* **app:** a labelled Relay settings button with a gear on the Live telemetry page ([79b37b6](https://github.com/voidput/starorg-codex/commit/79b37b65e35e7b462d9a48028e232ba22f5c0734))
* **config:** a whole-file save never writes [relay] back ([1e71b0c](https://github.com/voidput/starorg-codex/commit/1e71b0c47bfdc8715ad2db2aab3f3efeb44de2f4))
* **relay:** a failed config save still reconciles after the keyring changed ([022984e](https://github.com/voidput/starorg-codex/commit/022984e9fb441aa73f22f2bd786046a545cfb0c4))
* **relay:** a link, frame or Game.log value of an ended stream is dropped ([b6f8e93](https://github.com/voidput/starorg-codex/commit/b6f8e937c68ecd0c4a7f08be00d4f9ea4c568995))
* **relay:** a publisher stopped while connecting never sends its hello ([eb117c2](https://github.com/voidput/starorg-codex/commit/eb117c28dbe22fc93fb7cc4fecf541b5faec671c))
* **relay:** a reconcile in flight never restarts sharing after the stream ended ([4a99f54](https://github.com/voidput/starorg-codex/commit/4a99f549f224bdc8e149ec861b84cd8d8a537e69))
* **relay:** a reconcile whose inputs never settle stops, and grace expiry counts ([6ea3a07](https://github.com/voidput/starorg-codex/commit/6ea3a076037f4768b30d31ae4d865285056a1d96))
* **relay:** a renewal or sign-in in flight never undoes Sign out ([2bf3818](https://github.com/voidput/starorg-codex/commit/2bf3818373f34ef7a59ec8371b452b93726c2773))
* **relay:** a sign-out that fails half way still reconciles ([d816ae2](https://github.com/voidput/starorg-codex/commit/d816ae2388279e9d2dd70700b2efd0dd0d1a3a4b))
* **relay:** a stop during a reconcile in flight is never undone ([300dda6](https://github.com/voidput/starorg-codex/commit/300dda6fb2a55445878fdf479eea9675c3847f87))
* **relay:** a stop never waits for a keyring prompt in flight ([55e5c84](https://github.com/voidput/starorg-codex/commit/55e5c841599798e6c2417e60fb0e08d864bff743))
* **relay:** a write and its reconcile are one step ([ac6171d](https://github.com/voidput/starorg-codex/commit/ac6171da0bbc98ad43eab726c0f444f4fd5d4250))
* **relay:** only the telemetry settings write the Live telemetry switch ([5e6dab8](https://github.com/voidput/starorg-codex/commit/5e6dab81682a0eb56a8ab5b43ad531a266feb96a))
* **relay:** shutdown is terminal ([ad10ff2](https://github.com/voidput/starorg-codex/commit/ad10ff2389d22451fbe0338995411024413a8dec))
* **relay:** the end of the link grace time stops before a renewal ([322b2ca](https://github.com/voidput/starorg-codex/commit/322b2cabfd54a742e1e34e3573347918e6c273f0))

### Bug Fixes

* **app:** a mission card counts the whole mission and names no pool, grouped like the Plan ([15e8717](https://github.com/voidput/starorg-codex/commit/15e871790ffa1b4cae7dd6a6cbf8d8a3e8ccd378))
* **app:** an owned blueprint's detail shows where it comes from, not a chance to win it ([29f2a82](https://github.com/voidput/starorg-codex/commit/29f2a826236f8c718d186ced99ff047453738633))
* **app:** app pages UI fixes and shared formats: fmtSize, fmtShortDate, buildText ([1a7af6f](https://github.com/voidput/starorg-codex/commit/1a7af6f948daab1dc35f86f0df0f421ff26e0e91))
* **app:** Blueprint detail says Preview changes, as the UI pass renamed the dry run ([89428a8](https://github.com/voidput/starorg-codex/commit/89428a8cf20cc5de824852ec622fdde6616b9b24))
* **app:** Blueprints page review fixes: search ranking, ownership in rows, keyboard and maybe-owned counts ([4c5dad6](https://github.com/voidput/starorg-codex/commit/4c5dad6db14bc3be4db229133a966e1efee3b386))
* **app:** contract presets match the core presets (repair_time, owned_em) ([37966b5](https://github.com/voidput/starorg-codex/commit/37966b5f1a4903df33c4f0dffecec5201f324107))
* **app:** Customize and Ships UI fixes: toolbars, Save & apply rule, plain hints ([9d84c0e](https://github.com/voidput/starorg-codex/commit/9d84c0e142b96e489471eb7bee118cf541f81bdd))
* **app:** Diff says why an older cached build cannot be compared ([63dbdeb](https://github.com/voidput/starorg-codex/commit/63dbdeb0b8c656a767a80cc187d1b51bf18b9c7a))
* **app:** Diff's download pick drops the stale comparison and survives a channel switch ([b83db0a](https://github.com/voidput/starorg-codex/commit/b83db0a99826505d3d751604569ee8ca173883d4))
* **app:** game pages UI fixes: focus rings, You pay / Shop pays, plain wording ([39c1a38](https://github.com/voidput/starorg-codex/commit/39c1a38d65e9b404c8995d1b36a2f1f80e5bd6c8))
* **app:** game status refreshes by itself, so Apply unlocks when the game closes ([fb90a99](https://github.com/voidput/starorg-codex/commit/fb90a997274e31753ed53fe9c2672ebadf326c56))
* **app:** Home, shell and wizard UI fixes: focus rings, wording, stepper labels ([5eb23dc](https://github.com/voidput/starorg-codex/commit/5eb23dc54925e604777d3646430913af9a90edd1))
* **apply:** the app waits a moment for a busy channel and says what holds it ([402c339](https://github.com/voidput/starorg-codex/commit/402c339aa212157295ab9b2672a87576fa51850d))
* **app:** plain page descriptions for Strings, Backups and Settings ([00d4f6a](https://github.com/voidput/starorg-codex/commit/00d4f6a17669cbeb5a67158c035d0637a13610aa))
* **app:** review fixes for the UI pass ([dd65353](https://github.com/voidput/starorg-codex/commit/dd65353cda71871bce2f6be1ec0bf284ed22d048))
* **app:** review fixes for the UI pass: warning sentences keep their subject, plain wording corrected ([df3d263](https://github.com/voidput/starorg-codex/commit/df3d2632beb16de35cd0d6d773b629ab211687c8))
* **app:** shared formats on Home, Shops and Commodities; shorter prebuilt notice ([1853b35](https://github.com/voidput/starorg-codex/commit/1853b35b1f8b396949aad1e90e4587d862ef8955))
* **app:** telemetry and developer pages UI fixes: glued words, Actions grid, overflow ([6626b2a](https://github.com/voidput/starorg-codex/commit/6626b2a235b5894272f827b54b712ae4a52704c3))
* **blueprints:** a log with one character and no current state still credits its blueprints ([ee6bc2d](https://github.com/voidput/starorg-codex/commit/ee6bc2df3b26a193950fad90ada3d18972ec768c))
* **blueprints:** the one-time log re-read only moves unattributed lines, backs up first and counts what a character holds ([de24e4e](https://github.com/voidput/starorg-codex/commit/de24e4ee364cb54a9986c4a7b5d67f88f30f2c05))
* **bridge:** a busy answer is read by the client before the socket closes ([e516f99](https://github.com/voidput/starorg-codex/commit/e516f99bb8add0cff31dadda379820c92e2e70d7))
* **deps:** serde_json 1.0.157 (RUSTSEC-2026-0649, RUSTSEC-2026-0650, RUSTSEC-2026-0659) ([a5e1130](https://github.com/voidput/starorg-codex/commit/a5e113047d4de78c4b8c57fb818509f59adcab0c))
* **enhance:** mission strings that are only a game placeholder are left untouched ([5cf7b4a](https://github.com/voidput/starorg-codex/commit/5cf7b4ac149e05cbe7ddfce734e560eae984f14c))
* **net:** rustls with the platform verifier outside Windows ([a8d7d69](https://github.com/voidput/starorg-codex/commit/a8d7d69ac85fdbaeb42e9003a3d4a3ae9bd58658))
* **telemetry:** the wallet privacy test compares figures whole, not as digits in a timestamp ([b9fa510](https://github.com/voidput/starorg-codex/commit/b9fa510dcbf43ecacaee80b83c25b17f357e1115))
* **telemetry:** wallet privacy test compares figures whole, not as digits in a timestamp ([359d44b](https://github.com/voidput/starorg-codex/commit/359d44bf1cfad69dad34b28b50cc8b9b99d85264))
* **tokens:** a keyring delete that was refused is not a sign-out ([e368b12](https://github.com/voidput/starorg-codex/commit/e368b12d1c6827271c90fb5bdf1deb1b75f535ff))
* **wizard:** tag placement keeps the preset; Review says which channels keep their settings ([a233b9b](https://github.com/voidput/starorg-codex/commit/a233b9b57872e29b5a60a6132a4319cc2b61a814))

## [1.10.0](https://github.com/voidput/starorg-codex/compare/v1.9.0...v1.10.0) (2026-12-01)


### Features

* **mcp:** standalone mode with --online: published dumps, UEX and the wikis ([a8cfb7d](https://github.com/voidput/starorg-codex/commit/a8cfb7d3b9ce37a9b7264f0a7e5ad94d662a21d0))


### Bug Fixes

* **app:** keep unix-only test imports inside the unix test ([428466c](https://github.com/voidput/starorg-codex/commit/428466cc56ddc91a4948521de817a09712a5ae5f))
* **blueprints:** anchor Game.log blueprint and login markers to the tag ([e063700](https://github.com/voidput/starorg-codex/commit/e063700332484ce888bd6c086addb61c51030488))
* **core:** refuse elevated runs, fail closed, guard every protected writer ([bed3123](https://github.com/voidput/starorg-codex/commit/bed3123539054d82ef8b28a1d3001d991b13868b))
* **mcp:** pre-auth deadline, token kept out of prompts, pinned bridge ([5d698f2](https://github.com/voidput/starorg-codex/commit/5d698f2160e7e3bd14c94685e2c5988561671adc))
* **net:** no redirects with tokens, pin the dumps repo, sturdier sign-in ([8c183fb](https://github.com/voidput/starorg-codex/commit/8c183fb05e4f84c6ebf08c15cc13b927ef591f3e))
* **patch-repos:** fetch .patch2.toml, apply only reviewed files, bind CLI accept to a commit ([cdff68f](https://github.com/voidput/starorg-codex/commit/cdff68f29aec94ec7f59c920d0bdbfb90b460d55))

## [1.9.0](https://github.com/voidput/starorg-codex/compare/v1.8.0...v1.9.0) (2026-12-01)


### Features

* **app:** game data reads show their progress ([63cea47](https://github.com/voidput/starorg-codex/commit/63cea470f07fc0a157fa79f9b6bb5d96928ec318))
* **app:** Wikelo screen, Mining by place, and Nyx I ground types ([0532672](https://github.com/voidput/starorg-codex/commit/0532672b2e31e286e70e55c5597dcda4ec0ef1dc))
* **blueprints:** reset a character's owned blueprints after a wipe ([7dc0788](https://github.com/voidput/starorg-codex/commit/7dc0788e8046cbe59f34365784139acde00dbac3))
* **mcp:** serve over HTTP from the command line, and setup prompts for Claude ([3c7c617](https://github.com/voidput/starorg-codex/commit/3c7c617ba2258d089adff8ce9a73377e62ca50ec))
* **patches:** options inside a patch, min_app and .patch2.toml ([3e98a85](https://github.com/voidput/starorg-codex/commit/3e98a852deacf7da952d751662070cd157ecd6f9))
* Wikelo screen, Mining by place, patch options, blueprint reset, read progress, MCP over HTTP ([751e35f](https://github.com/voidput/starorg-codex/commit/751e35fab6d728a23bef66aaf836320abc7228bf))


### Bug Fixes

* **app:** Read game data's six steps in the progress test; Wikelo shows the read's bar ([3d168a7](https://github.com/voidput/starorg-codex/commit/3d168a780430fbf38ebfdd282b740c54cde22575))

## [1.8.0](https://github.com/voidput/starorg-codex/compare/v1.7.0...v1.8.0) (2026-11-30)


### Features

* **app:** Mining table ranks places and shows patches, air, gravity and the climb to quantum ([32fccab](https://github.com/voidput/starorg-codex/commit/32fccab3f6f336e9cf5b2dad13d3ab075c8bcaab))
* **data:** patch sizes on mining spawns and the game-bodies dataset ([8efedec](https://github.com/voidput/starorg-codex/commit/8efedecd0efb11f6dec75ed9df249304005e88a2))
* Mining table ranks places with patches, air, gravity and the climb to quantum; game-bodies dataset ([54625f5](https://github.com/voidput/starorg-codex/commit/54625f58f0873a5de8d5a2bfdf194da0d8fac55a))


### Bug Fixes

* **app:** Commodities waits for the install list before it says No game channel ([98a57e7](https://github.com/voidput/starorg-codex/commit/98a57e7db823edbb3eefa36e9905075a06cdc8dd))
* **core:** WHERE TO GET on ship items has no colour tags ([ce25c4e](https://github.com/voidput/starorg-codex/commit/ce25c4e6b1f10854a360322983174943346b732f))

## [1.7.0](https://github.com/voidput/starorg-codex/compare/v1.6.0...v1.7.0) (2026-11-29)


### Features

* **app:** name the patch that overrides another ([fd9c2f4](https://github.com/voidput/starorg-codex/commit/fd9c2f42dc9d412eea2e2be9cc084b594053f141))
* **app:** patch repos contract, real backend and mocks ([9f5eddd](https://github.com/voidput/starorg-codex/commit/9f5eddd300c659f20617ec6549f6268be6cea03f))
* **app:** patch repos on the Patches screen, Settings and setup ([f39ee3a](https://github.com/voidput/starorg-codex/commit/f39ee3acab811cae61e15f4a4d7108432f9bc207))
* **blueprints:** "missing for" compare and "Earn it" missions in the finder ([1f125e1](https://github.com/voidput/starorg-codex/commit/1f125e10a10ddc4b9b47290803c55fcee13cea41))
* **cli:** patches repos and patches check ([b0e3c54](https://github.com/voidput/starorg-codex/commit/b0e3c54b85b9795b9ce95cab047808074169496a))
* **core:** patch repos core (store, pins, order between tiers) ([6e0273f](https://github.com/voidput/starorg-codex/commit/6e0273fbe0edc80aabe3790334834a823bf0bea4))
* **data:** per-dataset cache stamps, cache tidying and prebuilt datasets ([63781b3](https://github.com/voidput/starorg-codex/commit/63781b3d376875b7d9651e96a9194a14e7104e2c))
* **data:** revision-aware dump stamps, background republish check, refining fill rules ([7ee5380](https://github.com/voidput/starorg-codex/commit/7ee5380cd1fc0a32a66421149740e6e76316626a))
* **loot:** NPC worn gear on the Loot screen, and "worn by" on items ([6ac6956](https://github.com/voidput/starorg-codex/commit/6ac6956b09cdbe09492bf5f46a53962941c6e078))
* **loot:** show NPC body loot on the Loot screen ([4ef1ad0](https://github.com/voidput/starorg-codex/commit/4ef1ad05580fbc51b4261d5571f9154aa6d41f76))
* mining tab, NPC loot and gear, mission variants and spawns, prebuilt datasets; StarOrg Tools sync needs no org ([41033da](https://github.com/voidput/starorg-codex/commit/41033da604c944c4291e7b4fc42593f1a6f14798))
* **mining:** Mining tab on the Commodities screen, and local-only telemetry wording ([cf51bb4](https://github.com/voidput/starorg-codex/commit/cf51bb4da0253db04dcdcf96d63244a19bb82d59))
* **mining:** quality first in a place's detail, no laser or ship pick ([6285b72](https://github.com/voidput/starorg-codex/commit/6285b7231de815a0485231e4825c7d758c87fa22))
* **missions:** per-variant mission details on shared descriptions ([32029c7](https://github.com/voidput/starorg-codex/commit/32029c771ca5fb06737c25b9731d85f3105e9a83))
* **missions:** SPAWNS section with the ships a contract spawns ([8408453](https://github.com/voidput/starorg-codex/commit/840845334ff811f3514757830c5bbc079557f30e))
* **net:** GitHub transport for patch repos ([7072e61](https://github.com/voidput/starorg-codex/commit/7072e61fff969aebb44a3bc5fba4ac16272b3b52))
* **patch-repos:** the official repo is live ([1b57508](https://github.com/voidput/starorg-codex/commit/1b57508eb4742e58cad1c56ebfe6c419f4b50da7))


### Bug Fixes

* **app:** no patch repo check on the start that shows the notice ([a9f7d5e](https://github.com/voidput/starorg-codex/commit/a9f7d5eeefa484cb46992558aae22a58f9ae1f1b))
* **cli:** escape patch text in apply and build warnings ([0ec7f6e](https://github.com/voidput/starorg-codex/commit/0ec7f6e44d7bd25c4a4de86467970c9a271a83cf))
* **gamedata:** NPC gear chances, contested-zone places, doubled belt shares ([8487dd0](https://github.com/voidput/starorg-codex/commit/8487dd0a7ab35564e4ecb0e0591e8657ab44bac5))
* **missions:** variant labels and shared-text counts in MISSION DETAILS ([9a7c401](https://github.com/voidput/starorg-codex/commit/9a7c401fd6badf42deff8aa9850d0fc6a86ec238))
* **obtain:** honour V3 entity-class loot entries ([3bb4923](https://github.com/voidput/starorg-codex/commit/3bb4923edde18b0ef7c39c4f0fbea127b1226112))
* **patch-repos:** review findings on restore, rate limits, locking and review gaps ([22538d8](https://github.com/voidput/starorg-codex/commit/22538d81a182b3d5822eb4668adc738fc97bb98b))
* **starorg:** blueprint sync needs no org choice ([b912be1](https://github.com/voidput/starorg-codex/commit/b912be15b23a72131659e300ccf0c4d1cf0ec854))

## [1.6.0](https://github.com/voidput/starorg-codex/compare/v1.5.0...v1.6.0) (2026-11-24)


### Features

* **dev:** Diff offers each channel's older cached builds as read-only sources ([8452630](https://github.com/voidput/starorg-codex/commit/84526300f9dc5ab11aaeea057dd4c089120db9be))
* **shops:** item search: every shop that sells or buys an item ([bb0c26c](https://github.com/voidput/starorg-codex/commit/bb0c26c0d8926c419f08582e1b4126d20072409e))
* **telemetry:** alerts over live frames behind their own Notifications choice ([e7dd314](https://github.com/voidput/starorg-codex/commit/e7dd3144eb90d2f892fdc1e3c12c43e7ccfb14d4))
* **telemetry:** experimental live telemetry crate (loopback gRPC, run-time schema) ([40f0e81](https://github.com/voidput/starorg-codex/commit/40f0e8169caf8289c78d27dbae6f8e03707baea0))
* **telemetry:** Game.log events and a local People panel (experimental, off) ([9a6372a](https://github.com/voidput/starorg-codex/commit/9a6372a82be743652a34947d11e2032d33328b16))
* **telemetry:** history graphs, session recording and replay ([17a9d04](https://github.com/voidput/starorg-codex/commit/17a9d0474b59e1c801e37614a8844e44e4d5a8ea))
* **telemetry:** live telemetry screen, settings section and Tauri backend (experimental, opt-in) ([dfb10e6](https://github.com/voidput/starorg-codex/commit/dfb10e68e2a64d50e6886d228bb41319c20c0af4))
* **telemetry:** one choice in Settings: Off, Metrics or Metrics + actions; notifications get their own switch later ([aa79947](https://github.com/voidput/starorg-codex/commit/aa79947f0e11b56ce16e41ca68be6b4097ae589c))
* **telemetry:** opt-in gate for live telemetry, managed USER.cfg lines and launcher env help ([732113e](https://github.com/voidput/starorg-codex/commit/732113e18d2b2cb768f3f8c6db4b75f9e7494a0c))
* **telemetry:** shard join history, and a coherent phase 2 screen and settings ([a970aca](https://github.com/voidput/starorg-codex/commit/a970aca4c4fb1ffd4f790cf5741f28f25d913f34))


### Bug Fixes

* **app:** say restart when the app file was replaced while open, instead of a bare worker start error ([cf1e76f](https://github.com/voidput/starorg-codex/commit/cf1e76f8b06f10029fa74b611073704864511d2a))
* **dev:** cached-build Diff compares shared datasets only, shared reading locks beside the folder, stale picks re-picked ([15d2b40](https://github.com/voidput/starorg-codex/commit/15d2b405fda9e5ee77059c1bbc5e522982a6026a))
* **hooks:** bound launch hooks to their timeout and run all work at low priority ([8292c95](https://github.com/voidput/starorg-codex/commit/8292c95baf975f055c03c8c29cc44ff47c727f45))
* launch hooks stay in their time limit and run at low priority; live telemetry phase 2, shops item search ([d4fc2a7](https://github.com/voidput/starorg-codex/commit/d4fc2a7e91946104e0a790a9bb64f76f88563547))
* **mcp:** Windows: release a reading lock before deleting it, open folders for mtime in tests with backup semantics ([6df1e9f](https://github.com/voidput/starorg-codex/commit/6df1e9f45d75a62ce576814adf011ae3429a13f5))
* **shops:** item search merges a shop's rows of one item, names only match names ([9f9808a](https://github.com/voidput/starorg-codex/commit/9f9808a390abbb41330f645c603c0aefaf8624b7))
* **telemetry:** one channel carries the USER.cfg lines, config only after USER.cfg, review fixes ([8708cc8](https://github.com/voidput/starorg-codex/commit/8708cc8bdb6e070c90b0667f9d6f03c74702ca3c))
* **telemetry:** shard history gets its own switch and a Clear that stays cleared ([bdabe70](https://github.com/voidput/starorg-codex/commit/bdabe706f9ac25c9cf8ec6270e4778b186df6840))

## [1.5.0](https://github.com/voidput/starorg-codex/compare/v1.4.0...v1.5.0) (2026-11-23)


### Features

* **app:** Backups and Activity move to an App group with Settings ([8d3334b](https://github.com/voidput/starorg-codex/commit/8d3334b4408dad5fffb5d8a5426c7b119d1aec82))
* **app:** Commodities tab with lazy list and per-resource detail ([e5c3f1f](https://github.com/voidput/starorg-codex/commit/e5c3f1f1c3243ddf7b4e857110e82e2b874b64c1))
* **app:** Fix missing item names switch, counts, preview and docs ([f3d5a24](https://github.com/voidput/starorg-codex/commit/f3d5a241ff54936230658c01d16eba506760b4b4))
* **app:** link ship items on the Shops screen after Read game data ([b20e362](https://github.com/voidput/starorg-codex/commit/b20e362207eaf6ec408c07e5a721d59b0367fc78))
* **app:** Loot screen with what drops where ([c98aa8b](https://github.com/voidput/starorg-codex/commit/c98aa8b304abb59580a02645801851a3e29ba070))
* **app:** preview shows the open section's examples and can read game data ([2ee7c65](https://github.com/voidput/starorg-codex/commit/2ee7c65f7d8aa70af726e42a6330e1b842311cdc))
* **app:** read_game_data command and preview examples per section ([a68df95](https://github.com/voidput/starorg-codex/commit/a68df95d62e6207aa840e78a57cac08af28a37c1))
* **app:** Shops screen listing what each shop sells ([95f02ac](https://github.com/voidput/starorg-codex/commit/95f02ac10fe77785d7d5849432284f2852bac4c6))
* **app:** UEX token in Settings and Fetch now for UEX market data ([cd20aab](https://github.com/voidput/starorg-codex/commit/cd20aabc472cef34f1da2e5bf1bfb171ea921d51))
* **app:** Where to get tab, obtain preview samples, UEX status, counts and docs ([622fbfd](https://github.com/voidput/starorg-codex/commit/622fbfd6a0b9dc8c0e8bead1ec472fd1a8b81fdd))
* Commodities and Loot, trade calculator, WHERE TO GET, Shops, missing names, disk limits, faster loading ([304418e](https://github.com/voidput/starorg-codex/commit/304418e017210cd56a3ffb15d1192a6c07c7de6c))
* **commodities:** buy/sell trade calculator in the commodity detail ([ffd8add](https://github.com/voidput/starorg-codex/commit/ffd8addd175922596cab96fd7c01c2df1f54fa33))
* **enhance:** fix missing item names and guard generated text against raw keys ([c5e7c3d](https://github.com/voidput/starorg-codex/commit/c5e7c3d4c933a23e3f03f4240d5496e2439337e9))
* **enhance:** name missing variants after their base item ([19b9bc6](https://github.com/voidput/starorg-codex/commit/19b9bc6793d3564b79aa01095ab42d23e95eb0c7))
* **enhance:** obtain hints core: WHERE TO GET generator, engine extend, profile modes ([349932b](https://github.com/voidput/starorg-codex/commit/349932b726551162c69093bf8d2f9a4acb56f422))
* **enhance:** obtain hints data: desc keys pass, bulk obtain filler, apply/CLI/app wiring ([5dd400a](https://github.com/voidput/starorg-codex/commit/5dd400a817dee6aed0c5d50d4d03eeb2c22a4535))
* **enhance:** one name chain for items; curated names feed variants ([565b3cd](https://github.com/voidput/starorg-codex/commit/565b3cd526a431148f7f22a3891eac610ca99548))
* **enhance:** sibling descriptions for description keys stock lacks ([591e87f](https://github.com/voidput/starorg-codex/commit/591e87fea05541995d14786756f1c906df3e513a))
* **explorer:** ore quality ranges on the Sources card and where_mined ([f380be7](https://github.com/voidput/starorg-codex/commit/f380be7de0a947c0120e4d5578cf77b6b4dd6c15))
* **explorer:** Sources card with shops, loot containers and mining places ([f8b71c6](https://github.com/voidput/starorg-codex/commit/f8b71c666aeba241f3eb963eb4e0d3ee69264fc5))
* **fleet:** cargo grid SCU per hull in fleet_view ([f129d49](https://github.com/voidput/starorg-codex/commit/f129d490935d42900c53cf1d7e8e69b4710b4a8f))
* **loot:** collapsible area and item trees, readable unique area names, drops filter ([e0c08db](https://github.com/voidput/starorg-codex/commit/e0c08db10ca83abc7811dc1fc326665cfbf78a30))
* **loot:** group detail drops by where in it or place, lazy per-group rows ([98832ef](https://github.com/voidput/starorg-codex/commit/98832ef798be9355bbe73eecf7d9e0191d34c125))
* **mcp:** shop_inventory tool over a categorised UEX shop index ([c7f99e6](https://github.com/voidput/starorg-codex/commit/c7f99e627a84d701cfe97ca57ed5d951acce06a2))
* **net:** UEX market data client writing the files WHERE TO GET reads ([457f4b0](https://github.com/voidput/starorg-codex/commit/457f4b0f309880b14760e863ee5d75ddc8c7e028))
* **obtain:** best commodity sell prices in the Sources card and in game ([bea1829](https://github.com/voidput/starorg-codex/commit/bea18297e281fb1164e4166392f22ddf02e6d758))
* **patch:** curated names for added keys and a tidier readable fallback ([c1afbfa](https://github.com/voidput/starorg-codex/commit/c1afbfa2533c0d325ce06e8ca4299551b8dd4e16))
* **patches:** real name for the Reclaimer Showdown paint ([6eb5930](https://github.com/voidput/starorg-codex/commit/6eb5930526be581105b6b101b45beceb3d2db783))
* **patches:** real names for the OMNI-AFS-Sapphire flight suit colours ([0183d4c](https://github.com/voidput/starorg-codex/commit/0183d4cdeb91193242819a13f56869fb2cceceb2))
* **storage:** bound what the app keeps on disk ([df63e68](https://github.com/voidput/starorg-codex/commit/df63e68433740a5f3ec676aae00e877315690279))


### Bug Fixes

* **app:** finder waits for a running list_characters log scan ([6daecc1](https://github.com/voidput/starorg-codex/commit/6daecc1c959d7d1d278709ad53e564bd51e4f12d))
* **app:** preview says why it is empty (game data not read or cache stale) ([b0266bb](https://github.com/voidput/starorg-codex/commit/b0266bbb08d70ace79c9f89429230121381df4fc))
* **commodities:** hide the game's default density of 1, label density ([8e7abac](https://github.com/voidput/starorg-codex/commit/8e7abac3d5ed6a355103c92443bee33d6aee40fd))
* **deps:** bump url to 2.5.9 (RUSTSEC-2026-0592) ([dedaf31](https://github.com/voidput/starorg-codex/commit/dedaf31690167fefaa025ea800aaa4518c2f5b06))
* **deps:** cookie 0.18.3 (RUSTSEC-2026-0594) ([d8a3b4d](https://github.com/voidput/starorg-codex/commit/d8a3b4de2287b8b8e1fb0f1ba075b55d3bf0cf06))
* **explorer:** clear record spinner when channel switch drops in-flight load ([1c1dbdb](https://github.com/voidput/starorg-codex/commit/1c1dbdb8d85ac7dde09c2b544353d701dd7a2192))
* **loot:** a failed group load closes the group so reopening retries; blocked storage never throws ([d2baab3](https://github.com/voidput/starorg-codex/commit/d2baab3328ae92c86ef228c1e2f8079dd180b186))
* **mcp:** rebuild UEX-derived caches when the UEX files change ([c88ce40](https://github.com/voidput/starorg-codex/commit/c88ce405df391f784284f5618d72bfc0e3a46fb3))
* **memlimit:** first usage look before the worker starts ([577dd48](https://github.com/voidput/starorg-codex/commit/577dd4841c997d9cae29582d26925c557de011fb))
* **obtain:** Detailed shows what real data has ([bf1fc31](https://github.com/voidput/starorg-codex/commit/bf1fc31bea8111a22a7811badd24ce984b87270a))
* swapped Antium names, blueprint catalog uses patched names, obtain hints on disk ([ecd99c8](https://github.com/voidput/starorg-codex/commit/ecd99c886d169369dae06c8bbd201f420cfc4bee))


### Performance Improvements

* **app:** cache Strings queries, table inputs, discovery; Patches list first ([cee6bbc](https://github.com/voidput/starorg-codex/commit/cee6bbcc9a1cef1c49038ba19a0005925db6097b))
* **app:** Enhancements shows before the patch states; optimise core in debug builds ([465d677](https://github.com/voidput/starorg-codex/commit/465d6778c8dea90641ad89937df0a18a5e2a1c91))
* **app:** keep release list, storage sizes and blueprint scans warm ([8d024ba](https://github.com/voidput/starorg-codex/commit/8d024ba04b95a39055900a3da111cfac8c82e6f2))
* **app:** keep the last 3 preview tables, so toggling an option back does not rebuild ([e509917](https://github.com/voidput/starorg-codex/commit/e50991750cde2b983a6189094ab1ba89e6d8a259))
* **app:** lazy-open Explorer/Files workers, stale guards, windowed Diff/Files lists ([4e149da](https://github.com/voidput/starorg-codex/commit/4e149da6bb2575320cb77ba33fab0b4851adffd2))
* **core:** remember the global.ini hash by length and mtime in status ([a08f59d](https://github.com/voidput/starorg-codex/commit/a08f59d103ac544240dd4385fa1c8b9e2826bc06))
* optimise extraction in debug builds; key the dataset cache on extraction code, not the app version ([11b67b2](https://github.com/voidput/starorg-codex/commit/11b67b2f26b9ecadbd935de9e37a54c8fa66044e))

## [1.4.0](https://github.com/voidput/starorg-codex/compare/v1.3.0...v1.4.0) (2026-11-21)


### Features

* **explorer:** readable record view + combat card with weapon DPS ([#45](https://github.com/voidput/starorg-codex/issues/45)) ([8797161](https://github.com/voidput/starorg-codex/commit/87971613242b44a2423aa20a1cd303c4cfe57bfc))

## [1.3.0](https://github.com/voidput/starorg-codex/compare/v1.2.0...v1.3.0) (2026-11-20)


### Features

* **dev:** published LIVE builds for Diff; apply reads Data.p4k only ([#42](https://github.com/voidput/starorg-codex/issues/42)) ([f855898](https://github.com/voidput/starorg-codex/commit/f85589845c295452ef7a777f580412382a2e6f57))
* **model:** 3MF export + experimental 3D-print options ([#43](https://github.com/voidput/starorg-codex/issues/43)) ([799c383](https://github.com/voidput/starorg-codex/commit/799c38322423dac7643e013c4cbc47e88d0ba438))

## [1.2.0](https://github.com/voidput/starorg-codex/compare/v1.1.0...v1.2.0) (2026-11-17)


### Features

* **missions:** say why a [BP?] contract may not award a blueprint ([#39](https://github.com/voidput/starorg-codex/issues/39)) ([9a6dba9](https://github.com/voidput/starorg-codex/commit/9a6dba93fb1e3e0de77a89100b7f5283764f5018))

## [1.1.0](https://github.com/voidput/starorg-codex/compare/v1.0.0...v1.1.0) (2026-11-17)


### Features

* **app:** Datasets numbers with units, as the Diff shows them ([8b391d0](https://github.com/voidput/starorg-codex/commit/8b391d076f5f554e8085f55784e2e00ec2af21e4))
* **app:** Diff search across all tables and a filter on field changes ([685fd1a](https://github.com/voidput/starorg-codex/commit/685fd1aa5f8086e405ad387a8e274a3f53fa716c))
* **app:** jump between Diff and Datasets, and to the rows a record names ([6f61190](https://github.com/voidput/starorg-codex/commit/6f61190dce44112c0b426a4355f4a3ec43784c0b))
* **app:** Patreon link in the footer and About ([3d950c0](https://github.com/voidput/starorg-codex/commit/3d950c042914220277b28df097dbac51b30c0a38))
* **assets:** wear any paint and optional layer materials in a Full model export ([27ac131](https://github.com/voidput/starorg-codex/commit/27ac13125baf4484f955cd90cd5651f473cc613a))
* remove all ships first on a fleet import (prune) ([d6fe47f](https://github.com/voidput/starorg-codex/commit/d6fe47f05d1730818a623c5dcc43dc0e27d36a05))


### Bug Fixes

* **app:** link an item in every table it is in; check Diff before offering the jump ([ebe828d](https://github.com/voidput/starorg-codex/commit/ebe828d711b314ca984bbcaa59f884ae2e3133b9))
* **app:** row links on the line that names them, not as buttons on top ([41bbd2c](https://github.com/voidput/starorg-codex/commit/41bbd2c455294077c967ecd9210d8f2a1552d937))
* **app:** tell same-named diff records apart by record name; resizable record list ([2aca3f7](https://github.com/voidput/starorg-codex/commit/2aca3f705d78a9f532adbe08a4448f58aea37977))
* **blueprints:** Smart Citizen import asks for the file once ([29d3785](https://github.com/voidput/starorg-codex/commit/29d3785fed5954aff3b2f5910def038025f48194))


### Miscellaneous Chores

* release 1.1.0 ([e09e406](https://github.com/voidput/starorg-codex/commit/e09e4062dfb9dbcd62dc101f3bfa1596e8b79afe))

## [1.0.0](https://github.com/voidput/starorg-codex/compare/v0.3.0...v1.0.0) (2026-11-16)


### Features

* **app:** add a Model tab with a 3D viewer and a detail slider ([fb02da2](https://github.com/voidput/starorg-codex/commit/fb02da2a8f23906831c542fb90ba9104bebb9d19))
* **app:** add a Quest items tab to Enhancements ([9f08196](https://github.com/voidput/starorg-codex/commit/9f081967f80aeeb113fbe0c509b29ab80955edc7))
* **assets:** export the LODs a mesh has and count GLB triangles ([8b798dd](https://github.com/voidput/starorg-codex/commit/8b798ddb6fb8fc9faf65d4cc6908ec9adf5b76b9))
* **data:** extract quest items from mission spawns and hauling orders ([fc43063](https://github.com/voidput/starorg-codex/commit/fc4306303b0c7d0d5bd04f0bc3834dd35032765a))
* **enhance:** add "Used in" hints to quest items ([15266ed](https://github.com/voidput/starorg-codex/commit/15266edb46c3c7110b98676e917c72329acee160))
* **patches:** add quest-items pack for Vanduul-Tech Smugglers ([bacf14c](https://github.com/voidput/starorg-codex/commit/bacf14cc8af7edd376194180f209fac903bc36af))


### Bug Fixes

* **app:** honest detail slider, own-job Stop and a WebGL check first ([7041e45](https://github.com/voidput/starorg-codex/commit/7041e45fafd4fc7a0509d68c36f0812f4a7020b1))
* **assets:** keep a record's mesh LODs in the cache ([a77963b](https://github.com/voidput/starorg-codex/commit/a77963be82be13a7c632f774740d017b721d658b))
* **installer:** check for fusermount instead of libfuse.so.2 ([93e289a](https://github.com/voidput/starorg-codex/commit/93e289a0410d2ae1470966375bfc77fff15865c0))


### Miscellaneous Chores

* release 1.0.0 ([be540e9](https://github.com/voidput/starorg-codex/commit/be540e97bf5a898bc6e90715e4985c6b043c2127))

## [0.3.0](https://github.com/voidput/starorg-codex/compare/v0.2.0...v0.3.0) (2026-11-15)


### ⚠ BREAKING CHANGES

* the CLI is starorg-codex (starorg-strings stays an alias for 0.3.x only), the app binary is starorg-codex-app, release files are starorg-codex-v<v>-<target>, the app folders and identifier are renamed (moved automatically on first start), and hook blocks use new markers.

### Features

* **app:** blueprint finder with search, facets, sort, groups and channel colours ([ef424b4](https://github.com/voidput/starorg-codex/commit/ef424b48b571ac3eb42e5c20d8bd75bdccf0c978))
* **app:** clearer whose-blueprints hints; re-import and pull target the newest ([7e1f092](https://github.com/voidput/starorg-codex/commit/7e1f0928d4b1c58c3203c109ede44351cf9c03eb))
* **app:** collapsible Blueprints cards and finder groups ([87e74ad](https://github.com/voidput/starorg-codex/commit/87e74ad169d1001fd78aec81223e9b8ff6f9a86e))
* **app:** colour pickers, colour test and EM styles in the preview ([56094e6](https://github.com/voidput/starorg-codex/commit/56094e6d776b4bc32708743c47909d547f088730))
* **app:** dark is the default theme ([dd4c886](https://github.com/voidput/starorg-codex/commit/dd4c8863715c42c92edf8abc1cb6342eb93e52f5))
* **app:** Enhancements Blueprints tab and Markers in game card ([e2a3c08](https://github.com/voidput/starorg-codex/commit/e2a3c08cd0a16056038795e58d0d934a9d5bb8d9))
* **app:** Fix owned blueprints card with re-scan and re-import ([c1e9b3e](https://github.com/voidput/starorg-codex/commit/c1e9b3ea89d12d7eeb7cf60ff2d40d4a19315fcb))
* **app:** memory limit and dev CLI lines only with Developer mode on ([44db47a](https://github.com/voidput/starorg-codex/commit/44db47ab79ca6cff966ac669c375d43dcbe7f5fc))
* **app:** memory warning before Developer mode and MCP, limit slider ([4affae4](https://github.com/voidput/starorg-codex/commit/4affae488c0daf83faa76e5732d5b18a9e753478))
* **app:** owner fallback hint, same-name labels, picker fallback for re-import ([46c9be5](https://github.com/voidput/starorg-codex/commit/46c9be56d3326d21cc05b407f95969224fdc83a9))
* **app:** rescan_logs and Smart Citizen re-import in the contract; repair on first load ([58df117](https://github.com/voidput/starorg-codex/commit/58df117eaff495a9a930c6eb6021cac5abc1f9cf))
* **app:** Strings shows what each key is, with Show keys and shared owners ([be5e77c](https://github.com/voidput/starorg-codex/commit/be5e77c546a0309e527085af4e4ee37ab86823c1))
* **blueprints:** finder catalogue and per-channel ownership merge ([6b5b7fa](https://github.com/voidput/starorg-codex/commit/6b5b7fab89b29c382c7b583dbfe272f5c00ac04c))
* **cli:** blueprints rescan and reimport; scan reports merges and the repair ([29ce2c7](https://github.com/voidput/starorg-codex/commit/29ce2c75a0a83fc147274169aee03b574d8d2c5f))
* **contract:** blueprint_finder command with both mocks and samples ([185c0ed](https://github.com/voidput/starorg-codex/commit/185c0ed46cdef26267ccc64c625a68ccf7db1c52))
* **contract:** readable owners on Strings rows, owner search and sort ([5768746](https://github.com/voidput/starorg-codex/commit/57687466ad460ae30c632b8294bd2cc1647c6cf7))
* **core:** move the pre-0.3.0 app folders to the starorg-codex names ([56133c6](https://github.com/voidput/starorg-codex/commit/56133c62613810e35c535c286af0b19e0b46b73a))
* **dev-contract:** item finder list, sections tree, owner, compare and sound search commands ([2164ece](https://github.com/voidput/starorg-codex/commit/2164ece1a9e08c4ac296ce9e2e1529205a51441a))
* **dev-sections:** explorer sections, quick filters and media index in the dev worker ([b441e1b](https://github.com/voidput/starorg-codex/commit/b441e1be3a01759cafaa44503e2a71b6ddf73d06))
* **dev-sections:** readable sub-type labels; UNDEFINED is no sub-type facet ([90000d3](https://github.com/voidput/starorg-codex/commit/90000d3f3b2eaf477d53eaf6f9ae7e34a44338de))
* **enhance:** [Owned] is coloured by default (EM4, the game's blue) ([e702c63](https://github.com/voidput/starorg-codex/commit/e702c630c45e1a533347f4571c73568b972d233c))
* **enhance:** colour settings for mission markers and a colour test line ([996a31c](https://github.com/voidput/starorg-codex/commit/996a31cf4972d20c50b42deec9315ae318dd9fff))
* **explorer:** item finder with sections, facets, grouping, compare and sound search ([2ff0cdb](https://github.com/voidput/starorg-codex/commit/2ff0cdba0f8001a4f985caee27d3c67bcf6b9d2f))
* **memlimit:** memory limit for the Developer mode and MCP workers ([2ea65b8](https://github.com/voidput/starorg-codex/commit/2ea65b85918fcd286467c49af6fc02062da8ef69))
* rename starorg-strings to starorg-codex in binaries, packages and URLs ([3d98c30](https://github.com/voidput/starorg-codex/commit/3d98c3063def3371f875ea164d2e8ce716d7a2b2))
* **strings-owners:** key owner index from cached GameData and key shapes ([1c0cd33](https://github.com/voidput/starorg-codex/commit/1c0cd331a664d92ac494a88e7161f699d9bea17d))


### Bug Fixes

* **app:** allow blob: media in the CSP so sounds play ([700be6d](https://github.com/voidput/starorg-codex/commit/700be6d69d2d8e4ba94cad109d70e292e62af14f))
* **app:** an apply with warnings says what the warning is in Activity ([15fff45](https://github.com/voidput/starorg-codex/commit/15fff45017d9219a6cfdad6c0f4f310cb1d6bb98))
* **app:** blueprint warnings stay in view; finder collapse follow-ups ([aa12b0c](https://github.com/voidput/starorg-codex/commit/aa12b0c9b5e821dafbc815060a3fcd06b861106b))
* **app:** colour labels say the look is not verified; report via Support ([0337b32](https://github.com/voidput/starorg-codex/commit/0337b3245b25a45c6abaa95e8aeeb7fa38bf5937))
* **app:** draw display-font digits with Inter ([513670f](https://github.com/voidput/starorg-codex/commit/513670f9cd0f39ac576d441fb4ca50617f7d1122))
* **app:** finder shows ambiguous and maybe-owned rows, sits first on the screen ([a0fa4f3](https://github.com/voidput/starorg-codex/commit/a0fa4f340dbe3c92e936d1e7535398e44691dcfb))
* **app:** never point at Smart Citizen's folder; the picker opens in Downloads ([2f08c16](https://github.com/voidput/starorg-codex/commit/2f08c16df960e3b6ed335de55637709c0536fee3))
* **blueprints:** ambiguous names list candidates, unattributed set, record-name types ([c494dc4](https://github.com/voidput/starorg-codex/commit/c494dc45631c4fe32a560c7410cb29fd77eb9f46))
* **blueprints:** an unreadable set never fails auto, status or apply ([443562f](https://github.com/voidput/starorg-codex/commit/443562f158b20df755a1872b7987d49aa082367e))
* **blueprints:** auto falls back to an owner, settings follow merges, safer rescan ([3c08ff8](https://github.com/voidput/starorg-codex/commit/3c08ff83ba48aeba6dca0bb5114347f686fcd3f3))
* **blueprints:** one character per reset account, and a one-time store repair ([f66acb1](https://github.com/voidput/starorg-codex/commit/f66acb13ee5d0f50fc665f57ab0bfe99d2d7482d))
* **contract:** finder candidates, maybe owners and skipped sets; reading creates nothing ([21848ea](https://github.com/voidput/starorg-codex/commit/21848ea862fc10760a90cd2fc834c4d027289027))
* **dev-sections:** search passes, variant and section rules from review ([43c3059](https://github.com/voidput/starorg-codex/commit/43c3059377cbdf090cc222cc06cf5f56b5b8b516))
* **dev-sections:** Teach's Special ships and real display items are not variants ([eab7373](https://github.com/voidput/starorg-codex/commit/eab7373fbc7f6455d0a9b21d051a3c836bf643fe))
* **enhance:** bump OUTPUT_VERSION to 3 for per-blueprint ownership ([b0ed339](https://github.com/voidput/starorg-codex/commit/b0ed3397d1d033ae0573bbe65155ad127e217ddc))
* **enhance:** same-named blueprints never give a false [BP Owned] or marker ([f7260f0](https://github.com/voidput/starorg-codex/commit/f7260f0b9956f14062287901100d2984f588598b))
* **explorer:** matching notice, recent searches on confirm, sound cap, narrow layout ([2e1f428](https://github.com/voidput/starorg-codex/commit/2e1f42859464fc6fe957c838f7c991bad81618ab))
* **memlimit:** guard and fits use the watchdog's stop point; review fixes ([dcd3cca](https://github.com/voidput/starorg-codex/commit/dcd3cca50c3de0d8926189970be1309d541b5de8))
* **profile:** migrate old profile.toml files to only the changed settings ([5cb60df](https://github.com/voidput/starorg-codex/commit/5cb60df49494a9284339ad8aea1a67c93af38afd))
* **profile:** save a Medium tag style the preset sets otherwise ([80abb6a](https://github.com/voidput/starorg-codex/commit/80abb6a45b08529445e8c46ba003b832e4ef3613))
* **profile:** save only changed settings so new defaults reach everyone ([00fe713](https://github.com/voidput/starorg-codex/commit/00fe713c941da1ec75166ec7325848be29d90356))
* **sounds:** convert every WEM codec and say why a sound does not play ([046592d](https://github.com/voidput/starorg-codex/commit/046592d657f4f387b9837079fbebafe7f108c0c5))
* **strings-owners:** one owner per record, cleaner names, variant base names ([8377bcc](https://github.com/voidput/starorg-codex/commit/8377bcc2898dff6639da14977593e462deb458a4))
* **wizard:** explain the empty preview, show Review progress, warn before replacing another tool's file ([a900f3d](https://github.com/voidput/starorg-codex/commit/a900f3d4583d95d3073fbe81b32290ff80117abb))
* **wizard:** one game-data read at a time; Review blocks on unread data ([671ef1c](https://github.com/voidput/starorg-codex/commit/671ef1c01c3d01166aa7c986f0cc45c4eb2c6c25))


### Performance Improvements

* **dev-sections:** keep the dev worker near its old memory ([ce62317](https://github.com/voidput/starorg-codex/commit/ce623175f9af1b2e47ed5b541a7fb7c6345dbcf7))

## [0.2.0](https://github.com/voidput/starorg-strings/compare/v0.1.0...v0.2.0) (2026-11-15)


### Features

* **app:** Developer mode assets contract and backends ([eaf336a](https://github.com/voidput/starorg-strings/commit/eaf336a7bc4a8efaecdfc3411b04b01a3383a57c))
* **app:** Files browser, record sounds and model export, asset cache settings ([3f25f6b](https://github.com/voidput/starorg-strings/commit/3f25f6b9f76f2faf95c5a9ac91470e81ce381045))
* **cli:** dev extract, dev export-model, dev export-sounds ([66a8764](https://github.com/voidput/starorg-strings/commit/66a8764b1621e497dc623ade08864f24a70d5440))
* **core:** bounded, build-keyed asset cache for Developer mode ([3e4b57e](https://github.com/voidput/starorg-strings/commit/3e4b57e139037f56d9bee94f95609f33506c988e))
* **data:** asset worker for game files, sounds and models ([0c4a28b](https://github.com/voidput/starorg-strings/commit/0c4a28b991fc0ad30ef3a00576bb90bd967bcd08))


### Bug Fixes

* **core:** stop marking channels stale on app updates alone ([a8369db](https://github.com/voidput/starorg-strings/commit/a8369db59ff1d8ea6dbf557193a8aa051e89c914))
* **data:** keep a sound as WEM when ww2ogg cannot rebuild it ([ccd2c4e](https://github.com/voidput/starorg-strings/commit/ccd2c4ee2a4d6309ef62d7ef3c16492b9dce980e))
* **dev-assets:** cache never touches foreign files, checks at every use ([7cf4bb4](https://github.com/voidput/starorg-strings/commit/7cf4bb4552a3ee9d4006e10c449e2c4161cd9bdf))
* **enhance:** never write into shared LOC_* sentinel keys or placeholder text ([86592cd](https://github.com/voidput/starorg-strings/commit/86592cd610ee1fc4ad24046bf5d43eafdbcd4e11))

## [0.1.0](https://github.com/voidput/starorg-strings/compare/v0.0.2...v0.1.0) (2026-11-15)


### Features

* **app:** About dialog in the footer with license, notices and fan disclaimer ([e9df094](https://github.com/voidput/starorg-strings/commit/e9df0943dc63e8a4fffead9d60518f3776e6f478))
* **app:** group trees on the Datasets and Diff screens ([c33519a](https://github.com/voidput/starorg-strings/commit/c33519a42b45ed582a3da16d6f16c4bf1286ecc4)), closes [#15](https://github.com/voidput/starorg-strings/issues/15)
* **app:** Preferences step in the setup wizard ([7cfe586](https://github.com/voidput/starorg-strings/commit/7cfe586e2768732f13b3c2b00785a8d4b251ba7a))
* **app:** StarOrg Tools environment, What to sync switches and Sync now ([0d88223](https://github.com/voidput/starorg-strings/commit/0d88223850537060dda130f198ae9067659edda6)), closes [#15](https://github.com/voidput/starorg-strings/issues/15)
* **app:** StarOrg Tools sign-in, pull, push and hangar in the real backend ([5b2505f](https://github.com/voidput/starorg-strings/commit/5b2505f16524cbf5d189828e9c7478358ba05ffd)), closes [#15](https://github.com/voidput/starorg-strings/issues/15)
* **app:** Support and Buy me a coffee links in the footer and About ([254a06a](https://github.com/voidput/starorg-strings/commit/254a06ade4b2ab5a0bd3857419f040d570fa6e77))
* **contract:** dev_groups and dev_diff_groups for the group trees ([140f5af](https://github.com/voidput/starorg-strings/commit/140f5af132d7f324a73d74b1a15cc0e9651dd80d)), closes [#15](https://github.com/voidput/starorg-strings/issues/15)
* **scripts:** add a user-local Linux installer for the CLI and AppImage ([46ec8ea](https://github.com/voidput/starorg-strings/commit/46ec8ea5cd80029fa2765755ea868cb03233ef6d))


### Bug Fixes

* **dev:** name dataset values by record name; tell shared titles apart; name list positions ([ac55e0f](https://github.com/voidput/starorg-strings/commit/ac55e0f37ffe154107e608dd70dacb5673b2fdae)), closes [#15](https://github.com/voidput/starorg-strings/issues/15)
* **dev:** name records from their own name fields only; Show IDs hides inline stock text ([8523ece](https://github.com/voidput/starorg-strings/commit/8523ece66107609faab92adc10d4f0bc6b6c323a)), closes [#15](https://github.com/voidput/starorg-strings/issues/15)
* **dev:** total order for group-tree siblings; Diff tree follows Match by; fit 1024 ([b51dd16](https://github.com/voidput/starorg-strings/commit/b51dd16fbef06f7e6664875fdea804301bd4fa4c)), closes [#15](https://github.com/voidput/starorg-strings/issues/15)
* **starorg:** honest sign-out, STARORG_ENV only on a bare sync set, safer push times ([06057ce](https://github.com/voidput/starorg-strings/commit/06057ce4dbce254c0a4a40eb0b08f49a24129f95)), closes [#15](https://github.com/voidput/starorg-strings/issues/15)

## [0.0.2](https://github.com/voidput/starorg-strings/compare/v0.0.1...v0.0.2) (2026-11-15)


### ⚠ BREAKING CHANGES

* rename the app to StarOrg Codex

### Features

* **app:** Developer mode contract, dev-worker client and mock ([b3ca32d](https://github.com/voidput/starorg-strings/commit/b3ca32dc3eb70fcbf9faee4eb61765bfb0ce14c5)), closes [#15](https://github.com/voidput/starorg-strings/issues/15)
* **app:** Explorer, Datasets and Diff screens behind Developer mode ([92f4de8](https://github.com/voidput/starorg-strings/commit/92f4de80699df0a326933360f7e50caa82eb30d0)), closes [#15](https://github.com/voidput/starorg-strings/issues/15)
* **app:** Privacy button in the footer with what leaves the computer ([9262829](https://github.com/voidput/starorg-strings/commit/9262829cd02137e87ffc3af21ce695d7fbae5c2d)), closes [#15](https://github.com/voidput/starorg-strings/issues/15)
* **app:** Settings -&gt; Experimental -&gt; Local MCP server ([3ed8771](https://github.com/voidput/starorg-strings/commit/3ed87710a1f1a14d6d3775c4a846f38d415782b1)), closes [#15](https://github.com/voidput/starorg-strings/issues/15)
* **cli:** dev record, export-type and types ([544bba0](https://github.com/voidput/starorg-strings/commit/544bba01fab337327e16ff2108f9fde7e86a0e20)), closes [#15](https://github.com/voidput/starorg-strings/issues/15)
* **core:** explorer index, record replies, dataset shapes and diff for Developer mode ([e5dac63](https://github.com/voidput/starorg-strings/commit/e5dac63e272703be81c9d4beb9692a1e53a89863)), closes [#15](https://github.com/voidput/starorg-strings/issues/15)
* **data:** dev-worker protocol, explorer database and streamed exports ([dccd11a](https://github.com/voidput/starorg-strings/commit/dccd11a5675fdd54a2eda768d4109906471887f8)), closes [#15](https://github.com/voidput/starorg-strings/issues/15)
* **gamedata:** port sc-gamedata's query layer (fuzzy, obtain, where, shops) ([15e0beb](https://github.com/voidput/starorg-strings/commit/15e0beb6612e3ac4903ea2b54f9241d27d1a53ef)), closes [#15](https://github.com/voidput/starorg-strings/issues/15)
* **mcp:** experimental local MCP server, stdio in the CLI ([eb7f3b6](https://github.com/voidput/starorg-strings/commit/eb7f3b60a10bc338c9cf02cb7b78c4c70d828e94)), closes [#15](https://github.com/voidput/starorg-strings/issues/15)
* rename the app to StarOrg Codex ([2155578](https://github.com/voidput/starorg-strings/commit/2155578d6a24c6fbab235541a94a9137859320f1)), closes [#15](https://github.com/voidput/starorg-strings/issues/15)


### Bug Fixes

* **app:** bring back the Strings generator filter beside the group tree ([fcbbe46](https://github.com/voidput/starorg-strings/commit/fcbbe46e8f8924cc7c2bb94f1844fa3da2025074)), closes [#15](https://github.com/voidput/starorg-strings/issues/15)
* **app:** Privacy -&gt; Network settings opens Settings at the Network card ([224b8f7](https://github.com/voidput/starorg-strings/commit/224b8f76d9e81a97452ee119c5e4c7ef7a397e55)), closes [#15](https://github.com/voidput/starorg-strings/issues/15)
* **app:** Settings section links no longer shift the whole window ([56c7f74](https://github.com/voidput/starorg-strings/commit/56c7f74d308d929fbcc2ee69fa43a390595f0089)), closes [#15](https://github.com/voidput/starorg-strings/issues/15)
* **dev:** render ragged dataset rows without dropping columns ([2a83739](https://github.com/voidput/starorg-strings/commit/2a8373902ee8a3fcc071e435533dc46da08ca1e6)), closes [#15](https://github.com/voidput/starorg-strings/issues/15)
* **mcp:** mark inexact name matches; resolve ship weapons and components ([b861bc3](https://github.com/voidput/starorg-strings/commit/b861bc3bd010b604743de0ce43d62bb25c2054f2)), closes [#15](https://github.com/voidput/starorg-strings/issues/15)


### Performance Improvements

* **gamedata:** prune blueprint item records; count loot pools once per report ([9ecfaf4](https://github.com/voidput/starorg-strings/commit/9ecfaf4b391dae96076f002a1abce4a9ae432607)), closes [#15](https://github.com/voidput/starorg-strings/issues/15)
* **gamedata:** prune item records as they load in the three item-wide domains ([08bd33a](https://github.com/voidput/starorg-strings/commit/08bd33a160b6a7ab5ecec758d54fa60206f65ca3)), closes [#15](https://github.com/voidput/starorg-strings/issues/15)

## 0.0.1 (2026-11-15)


### Features

* **app:** all v1 screens on the mock backend (Refs [#15](https://github.com/voidput/starorg-strings/issues/15)) ([e066e3a](https://github.com/voidput/starorg-strings/commit/e066e3ab22e6b46953ddd0d0b52fe00e8b7612df))
* **app:** app frame and first-run setup wizard on the mock backend (Refs [#15](https://github.com/voidput/starorg-strings/issues/15)) ([5431ab9](https://github.com/voidput/starorg-strings/commit/5431ab951176805a727c73cce77689f95b92c299))
* **app:** check GitHub releases for updates; signed in-app install (Refs [#15](https://github.com/voidput/starorg-strings/issues/15)) ([63e7359](https://github.com/voidput/starorg-strings/commit/63e7359bb57110b9087148c6bdc3bbe1b1b21c7e))
* **app:** contract follows M1/M2: apply outcomes, remove allow_foreign, M2 profile, rule names, user patches (Refs [#15](https://github.com/voidput/starorg-strings/issues/15)) ([4fcba22](https://github.com/voidput/starorg-strings/commit/4fcba22dd05bd17ba611b6fa12b826fc38f57e1b))
* **app:** contract for patch detail, StarOrg pull/push, diagnostics, last apply (Refs [#15](https://github.com/voidput/starorg-strings/issues/15)) ([d11fa0e](https://github.com/voidput/starorg-strings/commit/d11fa0e4e3c3fb82354ec49f65a39ea0ff072075))
* **app:** contract gains save_diagnostics and not-implemented; presets and schema shared (Refs [#15](https://github.com/voidput/starorg-strings/issues/15)) ([dbab357](https://github.com/voidput/starorg-strings/commit/dbab357dd995c1b4bdb8241ae9261bd91c506b0b))
* **app:** fleet and ship-names contract, real backend and mocks (Refs [#15](https://github.com/voidput/starorg-strings/issues/15)) ([471b52d](https://github.com/voidput/starorg-strings/commit/471b52dec8ef309aa2531368c033092721251bc2))
* **app:** Microsoft Store flavour and Windows apply tests on elevated runners (Refs [#16](https://github.com/voidput/starorg-strings/issues/16)) ([22a87e7](https://github.com/voidput/starorg-strings/commit/22a87e7af7dd61e1674cca6bc1ed72e59d230454))
* **app:** real backend over starorg-core is the default (Refs [#15](https://github.com/voidput/starorg-strings/issues/15), Refs [#16](https://github.com/voidput/starorg-strings/issues/16)) ([11d3582](https://github.com/voidput/starorg-strings/commit/11d3582098992217b70ce6b8f39222feaf5242a7))
* **app:** Ships screen - import, order, groups and renames (Refs [#15](https://github.com/voidput/starorg-strings/issues/15)) ([70269d2](https://github.com/voidput/starorg-strings/commit/70269d2f99542ac32dff5a643dcf9fb953510a77))
* **app:** Strings group tree, group-by, chips and keyboard ([474fc12](https://github.com/voidput/starorg-strings/commit/474fc126b0eff13ea34c8ae91852f72c79330e43)), closes [#15](https://github.com/voidput/starorg-strings/issues/15)
* **app:** Tauri 2 + Svelte 5 app shell with StarOrg/RSI+ tokens ([f27b8cd](https://github.com/voidput/starorg-strings/commit/f27b8cd742e3d6b08b2f3c24ef85563ee967a510)), closes [#8](https://github.com/voidput/starorg-strings/issues/8)
* **app:** typed command contract with mock backend (Refs [#15](https://github.com/voidput/starorg-strings/issues/15)) ([9b4d110](https://github.com/voidput/starorg-strings/commit/9b4d110ae71742bdb0fec793e949b97fb40813c8))
* **app:** update banner and Check for updates settings (Refs [#15](https://github.com/voidput/starorg-strings/issues/15)) ([b479c75](https://github.com/voidput/starorg-strings/commit/b479c753e096b1fa23530ec6a327ffe61fdf6ab5))
* **app:** Windows wording in the setup wizard; Store settings render (Refs [#9](https://github.com/voidput/starorg-strings/issues/9)) ([1d12954](https://github.com/voidput/starorg-strings/commit/1d1295441317e27a5ecc9e8a2c55e67847ffa9ab))
* **cli:** build applies the enhancement profile and writes coverage ([11975c9](https://github.com/voidput/starorg-strings/commit/11975c9141446842417e1d299b2c79ebfc24561a)), closes [#13](https://github.com/voidput/starorg-strings/issues/13) [#14](https://github.com/voidput/starorg-strings/issues/14)
* **cli:** channels and build commands ([2e797dc](https://github.com/voidput/starorg-strings/commit/2e797dc09025ecd4fada03a8aff4f4fc3dca5306)), closes [#4](https://github.com/voidput/starorg-strings/issues/4) [#5](https://github.com/voidput/starorg-strings/issues/5)
* **cli:** fleet import, list, match and clear (Refs [#15](https://github.com/voidput/starorg-strings/issues/15)) ([9424d6e](https://github.com/voidput/starorg-strings/commit/9424d6e025dee590e80a93209f9ff65c06f0c4d3))
* **cli:** hook prelaunch|postexit|install|uninstall|status and blueprints commands ([f335f4c](https://github.com/voidput/starorg-strings/commit/f335f4c482a5f80cfb81cbbb51848b24a82cf1a6)), closes [#11](https://github.com/voidput/starorg-strings/issues/11) [#17](https://github.com/voidput/starorg-strings/issues/17)
* **cli:** setup/apply/status/remove/restore/backups/patches/doctor ([5fad7c0](https://github.com/voidput/starorg-strings/commit/5fad7c0e016be419f9ba0eef43fc30ab11a70f92)), closes [#10](https://github.com/voidput/starorg-strings/issues/10)
* **cli:** version prints version and build details, no network (Refs [#15](https://github.com/voidput/starorg-strings/issues/15)) ([99167d2](https://github.com/voidput/starorg-strings/commit/99167d2ed8ef5040b1694bb3707e0af2dafd8114))
* **contract:** group fields, group tree and read_string_groups ([8a90573](https://github.com/voidput/starorg-strings/commit/8a90573589fee08a694f8c5a64aed35f1634ff52)), closes [#15](https://github.com/voidput/starorg-strings/issues/15)
* **core,cli:** GameData names for the import matcher, owned store for [Owned] on apply ([3671a99](https://github.com/voidput/starorg-strings/commit/3671a99a341f833943befea503b5bd5305e9784b))
* **core,data:** strings grouping rules and the loc-reference pass ([7c4b3dd](https://github.com/voidput/starorg-strings/commit/7c4b3dd7cd1c9c615d5fc26dc58ff6c185bd92eb)), closes [#15](https://github.com/voidput/starorg-strings/issues/15)
* **core,net,cli:** published dumps source, gamedata command, Wine-prefix output guard ([be75b2c](https://github.com/voidput/starorg-strings/commit/be75b2caab864fa6f4d6b458e8b6bb2d06fdcb83)), closes [#12](https://github.com/voidput/starorg-strings/issues/12)
* **core:** apply core (spec 7): journal, locks, guards, validation, backups ([2349934](https://github.com/voidput/starorg-strings/commit/2349934ad2e945754ee3268b2c0a2bedaf788aed)), closes [#10](https://github.com/voidput/starorg-strings/issues/10)
* **core:** data patch entries and the built-in Hockrow patches ([9acbce5](https://github.com/voidput/starorg-strings/commit/9acbce562122247f8370eade8fc4a1dfdf5b48bc)), closes [#14](https://github.com/voidput/starorg-strings/issues/14)
* **core:** enhancement generators for stats, name tags and missions ([c7c0c4c](https://github.com/voidput/starorg-strings/commit/c7c0c4ceff4b74f62db1afaccc54fe3d5967dc87)), closes [#13](https://github.com/voidput/starorg-strings/issues/13) [#14](https://github.com/voidput/starorg-strings/issues/14)
* **core:** fleet import, hull catalogue and ship-names generator (Refs [#15](https://github.com/voidput/starorg-strings/issues/15)) ([35afa19](https://github.com/voidput/starorg-strings/commit/35afa194d6318e7ab2dae2b104337ae31c48894b))
* **core:** fleet listing with final names and override flags (Refs [#15](https://github.com/voidput/starorg-strings/issues/15)) ([6cff567](https://github.com/voidput/starorg-strings/commit/6cff567b844baa7c48ce290a518fb310615d67ab))
* **core:** GameSource trait, build identity, install discovery, resolve_ci ([cd68850](https://github.com/voidput/starorg-strings/commit/cd6885053f6e7c7abdbde2663e9d90b10c6533bb)), closes [#5](https://github.com/voidput/starorg-strings/issues/5)
* **core:** global.ini reader/writer with byte-identical round trip ([3d2f566](https://github.com/voidput/starorg-strings/commit/3d2f56629881120393ae6117bf41a42e14af4bc6)), closes [#4](https://github.com/voidput/starorg-strings/issues/4)
* **core:** native Windows install readiness (Refs [#9](https://github.com/voidput/starorg-strings/issues/9), [#10](https://github.com/voidput/starorg-strings/issues/10)) ([222e273](https://github.com/voidput/starorg-strings/commit/222e2730710e876779c6c58bea1ce3441c3cf403))
* **core:** per-character owned blueprints, log scan, Smart Citizen import, hook blocks ([7372bde](https://github.com/voidput/starorg-strings/commit/7372bde9c19051266c4235dd65af419726e004e2)), closes [#11](https://github.com/voidput/starorg-strings/issues/11) [#17](https://github.com/voidput/starorg-strings/issues/17)
* **data:** extraction worker with entry-count check (eocd.rs) ([a274aa3](https://github.com/voidput/starorg-strings/commit/a274aa3882ebf7d1fe5954bbcc4f4af5c186d289)), closes [#3](https://github.com/voidput/starorg-strings/issues/3)
* **data:** GameData model and local extraction from DataCore ([559ce65](https://github.com/voidput/starorg-strings/commit/559ce656346e5a8e6af0c264f5dab573a7ed7187)), closes [#12](https://github.com/voidput/starorg-strings/issues/12)
* **gamedata:** item helpers (item-common, tag index, Math.round) for the item domains ([46d1c4e](https://github.com/voidput/starorg-strings/commit/46d1c4ea2a39063e99d0a1c8fe3cc9c7ca1faf20)), closes [#12](https://github.com/voidput/starorg-strings/issues/12)
* **gamedata:** port ammo, byte-identical on LIVE 4.10.200 ([40b3ab6](https://github.com/voidput/starorg-strings/commit/40b3ab6608be8cca8d569de596279b05f0e7eef7)), closes [#12](https://github.com/voidput/starorg-strings/issues/12)
* **gamedata:** port armor, byte-identical on LIVE 4.10.200 ([10b4e68](https://github.com/voidput/starorg-strings/commit/10b4e68a753c1abdda69f9caed2897c110274fc1)), closes [#12](https://github.com/voidput/starorg-strings/issues/12)
* **gamedata:** port blueprints, byte-identical on LIVE ([6299551](https://github.com/voidput/starorg-strings/commit/629955195ab65bc4a29ee7fd799c6f9ddf28f637)), closes [#12](https://github.com/voidput/starorg-strings/issues/12)
* **gamedata:** port cargo, byte-identical on LIVE ([59a9c4d](https://github.com/voidput/starorg-strings/commit/59a9c4d0081aec53f92a0d2f6df474f0e65a4c3e)), closes [#12](https://github.com/voidput/starorg-strings/issues/12)
* **gamedata:** port commodities domain, byte-identical on LIVE ([0550389](https://github.com/voidput/starorg-strings/commit/0550389f8879bb07832a1d86f1465b3038c87d1f)), closes [#12](https://github.com/voidput/starorg-strings/issues/12)
* **gamedata:** port consumables, byte-identical on LIVE 4.10.200 ([6ac3024](https://github.com/voidput/starorg-strings/commit/6ac3024029a788c39ddc8811358fe2eefc1e8577)), closes [#12](https://github.com/voidput/starorg-strings/issues/12)
* **gamedata:** port fps-weapons; NBSP-aware localeCompare ([8f18f23](https://github.com/voidput/starorg-strings/commit/8f18f235f7b4bd557436388f719689c6b3a0a712)), closes [#12](https://github.com/voidput/starorg-strings/issues/12)
* **gamedata:** port game-search-index and report golden-only datasets ([9586653](https://github.com/voidput/starorg-strings/commit/9586653e9d1d9cfcae30bf0d336839074eec9de9)), closes [#12](https://github.com/voidput/starorg-strings/issues/12)
* **gamedata:** port item-sources, byte-identical on LIVE 4.10.200 ([b7f7a4c](https://github.com/voidput/starorg-strings/commit/b7f7a4c182480e1bd92bb09eec37f023f5b053b3)), closes [#12](https://github.com/voidput/starorg-strings/issues/12)
* **gamedata:** port item-tags ([f2aaa8d](https://github.com/voidput/starorg-strings/commit/f2aaa8d41b6448275fd92a7bee51bc0a70e1aeba)), closes [#12](https://github.com/voidput/starorg-strings/issues/12)
* **gamedata:** port law, byte-identical on LIVE ([095d536](https://github.com/voidput/starorg-strings/commit/095d53670aa6e8efef21310150a9a7a9949814e5)), closes [#12](https://github.com/voidput/starorg-strings/issues/12)
* **gamedata:** port loot, byte-identical on LIVE ([44df110](https://github.com/voidput/starorg-strings/commit/44df110cd8208238e339892f6a2f07a01d4ab21f)), closes [#12](https://github.com/voidput/starorg-strings/issues/12)
* **gamedata:** port mining domain, byte-identical on LIVE ([ffd2b4e](https://github.com/voidput/starorg-strings/commit/ffd2b4e957d652c776bd220b07a2f013ce234ace)), closes [#12](https://github.com/voidput/starorg-strings/issues/12)
* **gamedata:** port mining-spawns domain, byte-identical on LIVE ([cff8318](https://github.com/voidput/starorg-strings/commit/cff831833a5966838c8b55072c41831b65904bfa)), closes [#12](https://github.com/voidput/starorg-strings/issues/12)
* **gamedata:** port missions, byte-identical on LIVE ([b2c545b](https://github.com/voidput/starorg-strings/commit/b2c545b77b7dcdbb4b22a5cc16edce1b1c6adcfd)), closes [#12](https://github.com/voidput/starorg-strings/issues/12)
* **gamedata:** port quantum and containers, byte-identical on LIVE ([2570fe6](https://github.com/voidput/starorg-strings/commit/2570fe6c66ae61ab946ba43dbacbc2f324870302)), closes [#12](https://github.com/voidput/starorg-strings/issues/12)
* **gamedata:** port refining domain, byte-identical on LIVE ([579d8de](https://github.com/voidput/starorg-strings/commit/579d8de175ef9ded24367b884a3252254ac141a2)), closes [#12](https://github.com/voidput/starorg-strings/issues/12)
* **gamedata:** port reputation, byte-identical on LIVE ([36cb8ba](https://github.com/voidput/starorg-strings/commit/36cb8ba4d28ada7d543f9ed6e1544fcc516c3c8a)), closes [#12](https://github.com/voidput/starorg-strings/issues/12)
* **gamedata:** port salvage domain, identical on LIVE ([0b70784](https://github.com/voidput/starorg-strings/commit/0b70784d7767d59a2b63334f4bdf85f77ed21857)), closes [#12](https://github.com/voidput/starorg-strings/issues/12)
* **gamedata:** port ship-components, byte-identical on LIVE ([4729cd2](https://github.com/voidput/starorg-strings/commit/4729cd26febf744d9c87fb1b62405ebcb4587717)), closes [#12](https://github.com/voidput/starorg-strings/issues/12)
* **gamedata:** port ships; every vehicle identical on LIVE ([7734cc2](https://github.com/voidput/starorg-strings/commit/7734cc201b46be4f970f5ab40fa981ace0b6a056)), closes [#12](https://github.com/voidput/starorg-strings/issues/12)
* **gamedata:** port shops domain, byte-identical on LIVE ([bf575d0](https://github.com/voidput/starorg-strings/commit/bf575d0eaed54d5882cd42020fe220d599422f49)), closes [#12](https://github.com/voidput/starorg-strings/issues/12)
* **gamedata:** port starmap domain, byte-identical on LIVE ([b9722ee](https://github.com/voidput/starorg-strings/commit/b9722eee4d7aa39ab35c2327ee84df6157e03002)), closes [#12](https://github.com/voidput/starorg-strings/issues/12)
* **gamedata:** port the overlay pack registry and loading ([c1038ea](https://github.com/voidput/starorg-strings/commit/c1038eaadde01a24de5493c269b1bfc844809361)), closes [#12](https://github.com/voidput/starorg-strings/issues/12)
* **gamedata:** port the socpak object-container helper ([905fad1](https://github.com/voidput/starorg-strings/commit/905fad18477caf490b63d0c5fc2ded43b849d201)), closes [#12](https://github.com/voidput/starorg-strings/issues/12)
* **gamedata:** port weapons, byte-identical on LIVE 4.10.200 ([ddd5e2d](https://github.com/voidput/starorg-strings/commit/ddd5e2d217486f955c566d45995ec24c470e085e)), closes [#12](https://github.com/voidput/starorg-strings/issues/12)
* **gamedata:** port wikelo trades, byte-identical on LIVE ([0e2a409](https://github.com/voidput/starorg-strings/commit/0e2a4098807b2ce02b524913a802c56b75429a4b)), closes [#12](https://github.com/voidput/starorg-strings/issues/12)
* **gamedata:** scaffold the Rust port of sc-gamedata, manufacturers byte-identical ([d3c6c4f](https://github.com/voidput/starorg-strings/commit/d3c6c4fca10b77d9f76f9e9ae46b45833b9ccff1)), closes [#12](https://github.com/voidput/starorg-strings/issues/12)
* **net:** release list request for the app's update check (Refs [#15](https://github.com/voidput/starorg-strings/issues/15)) ([04a5333](https://github.com/voidput/starorg-strings/commit/04a5333ebcb1e9eeed926f8312e2f6e19e5b1445))


### Bug Fixes

* **app:** embed common-controls manifest for all Windows targets so tests run (Refs [#6](https://github.com/voidput/starorg-strings/issues/6)) ([99d135a](https://github.com/voidput/starorg-strings/commit/99d135adc891876e512684a60b2ea6a5bdb8d87a))
* **app:** import dialog fits the window; long name lists scroll (Refs [#15](https://github.com/voidput/starorg-strings/issues/15)) ([045d379](https://github.com/voidput/starorg-strings/commit/045d3796098794de44e383afb9a3666c7676dbd4))
* **app:** in-game preview no longer clipped; wider preview column on large windows (Refs [#15](https://github.com/voidput/starorg-strings/issues/15)) ([35ca53d](https://github.com/voidput/starorg-strings/commit/35ca53da5726ba90f38b57d91601e3ba7b0063b8))
* **app:** review fixes for outcomes, unsaved edits, jobs, dialogs and a11y (Refs [#15](https://github.com/voidput/starorg-strings/issues/15)) ([01e25c7](https://github.com/voidput/starorg-strings/commit/01e25c7da0e145d94786990457500fd9fbfcb9d3))
* **app:** setup again keeps profiles; unbuilt network switches off (Refs [#15](https://github.com/voidput/starorg-strings/issues/15)) ([4c86bf1](https://github.com/voidput/starorg-strings/commit/4c86bf1d7cfd9aa7c80871b35084714d4203ad8f))
* **app:** update switch waits for the settings save before checking ([589baee](https://github.com/voidput/starorg-strings/commit/589baeec3d4593c84ed01cb4ab7cae20d5a02e1a)), closes [#15](https://github.com/voidput/starorg-strings/issues/15)
* **core,cli:** no stale user.cfg write on a shared file; keep one-off picks and links ([a348152](https://github.com/voidput/starorg-strings/commit/a348152a9fc1d7cb382e16d7bcd120925c56810a))
* **core,cli:** normalise dangling USER.cfg links; kebab remove action; quiet exit on EPIPE (Refs [#10](https://github.com/voidput/starorg-strings/issues/10)) ([a8dd253](https://github.com/voidput/starorg-strings/commit/a8dd25325cc1bb4abc94d1dc73b82a056a0cff46))
* **core:** ambiguous owned names mark nothing ([1b898a2](https://github.com/voidput/starorg-strings/commit/1b898a2227ba2dd4c53fffb46bc6c2a345263eb9))
* **core:** hook block round trips without a final newline, keeps continued exits whole ([b8992f0](https://github.com/voidput/starorg-strings/commit/b8992f0e1157ad34d6e4ef53acef26ccb75efea8)), closes [#11](https://github.com/voidput/starorg-strings/issues/11)
* **core:** one validator for build and apply; BOM rule unconditional; no -1 sentinels ([766f9a4](https://github.com/voidput/starorg-strings/commit/766f9a4da0575ab41022d161b189e744ead78556))
* **core:** retry renames on Windows when a just-written file is held open (Refs [#10](https://github.com/voidput/starorg-strings/issues/10)) ([1c5f81f](https://github.com/voidput/starorg-strings/commit/1c5f81fba061e237d561f240aca47de4c4a8705d))
* **fleet:** verifier findings - CSV rows never stored as names, Wikelo hulls, short keys ([5e17db4](https://github.com/voidput/starorg-strings/commit/5e17db4165caa34af8a6ab3275fc6d616ca7308c)), closes [#15](https://github.com/voidput/starorg-strings/issues/15)
* **gamedata:** make the golden compare a byte compare ([2a7174d](https://github.com/voidput/starorg-strings/commit/2a7174d90d42125528e4af7d1fe788c6d8aadec8)), closes [#12](https://github.com/voidput/starorg-strings/issues/12)
* **groups:** prefixes beat entities that only display a key; facets only where they mean something ([149de5c](https://github.com/voidput/starorg-strings/commit/149de5cf615c27e0f5cf436b905e446e9ca5093d)), closes [#15](https://github.com/voidput/starorg-strings/issues/15)
* **release:** bump app crate lock entry and app package files with the workspace ([5d0c9ab](https://github.com/voidput/starorg-strings/commit/5d0c9ab78722ce90c4dd2924e4a93a16e9f8a99d)), closes [#7](https://github.com/voidput/starorg-strings/issues/7)
* **release:** bump starorg-net in Cargo.lock on release; CI checks every crate is covered ([f6d5de4](https://github.com/voidput/starorg-strings/commit/f6d5de4b5e6206fa1022a5778c56cbc7765552b1))
* **store:** no MSIX for 0.x versions, Store releases start at 1.0.0 (Refs [#16](https://github.com/voidput/starorg-strings/issues/16)) ([72efffb](https://github.com/voidput/starorg-strings/commit/72efffb899fef5d272a19d8d9c9b591508123ac1))
* **windows:** verify signatures, locate signtool, shorter access-denied retries (Refs [#16](https://github.com/voidput/starorg-strings/issues/16)) ([937b48c](https://github.com/voidput/starorg-strings/commit/937b48cb642658155988474e031ffb44e92687be))
