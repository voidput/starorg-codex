---
title: User guide
tags: [docs]
updated: 2026-12-31
---

# User guide

How to use StarOrg Codex once it is installed. Installing, paths and platform problems:
[Linux](linux.md) · [Windows](windows.md). What goes over the network (by default nothing):
[privacy](privacy.md).

StarOrg Codex writes one file per game channel, `Data/Localization/english/global.ini`, plus
one `g_language = english` line in that channel's `USER.cfg`. The game reads them at start.
Everything else (settings, backups, caches) stays in the app's own folders, and **Remove** puts
the game back to stock. Two things you turn on yourself write more there: Live telemetry adds lines
to `USER.cfg`, and [Settings backup](#settings-backup) writes your own files back when you ask for it.

## First run

Setup opens on the first start. With **Set up later** it stays closed from then on; Home and
**Settings > Game > Open setup** open it again. It asks what you want to use, and only the steps for that follow.
Nothing is changed before the last step, **Review**.

1. **What do you want to use?** Tick what you want:
   - **Better game text:** item stats in names, blueprint details and text fixes.
   - **Live telemetry (cockpit):** your ship, health and shields while you play. Under it, each of
     which needs it and ticks it too: **Extra screens and MFDs**, **Overlay over the game**
     (experimental), **Overlay for streaming (OBS)** and **Phone or tablet**.
   - More plugins that need setting up, such as the assistant server.

   **Use the recommended setup** takes better game text with the Recommended preset and goes to
   Review.
2. **Find your game:** it finds the game through the RSI Launcher's logs and the usual folders (on
   Linux inside your Wine prefix). Otherwise **Browse...** to the folder that contains `LIVE`.
3. For **better game text**:
   - **Choose channels:** tick the channels to set up (LIVE, PTU, EPTU, HOTFIX, ...). Setting up a
     channel is your consent to write its game text; channels you leave out are never touched by it.
   - **Pick enhancements:** a starting point, **Recommended**, **Minimal** or **Everything**, and
     whether to fix known CIG text bugs. **Component name tags** asks where the short class, size
     and grade tag goes: after the name (`Bracer [M-S2-C]`, the default) or before it
     (`[M-S2-C] Bracer`); the preview shows your choice. You can change every switch, and the tag
     placement, later under Enhancements. The tag placement is not part of a preset: Enhancements
     still shows the preset you picked, and picking a preset there keeps where the tags go.
4. For **Live telemetry**:
   - **Live telemetry:** which channel (game version 5.0 or newer), the one line it adds to that
     channel's `USER.cfg`, and whether it only reads or may also press game actions.
   - **Your cockpit:** say what you do most and pick the cockpit of the Live telemetry page.
   - **Screens and MFDs:** a map of your screens with a cockpit suggested for each one's shape. The
     main screen is left for the game. It is saved as a [display set](#several-displays-and-display-sets).
   - **Overlays and phone:** which overlay shows over the game and on which screen, and what is left
     to do for OBS or for pairing a device.
5. **Preferences** (first run only): appearance, the update check and StarOrg Tools (both off unless
   you switch them on).
6. **Starting up:** start StarOrg Codex when the PC starts (off), start it minimized, in the tray or
   on the taskbar, and what [opens with the game](#cockpit-display-second-screen): which displays,
   when, and whether they close with it.
7. **Review** lists everything setup will do, with a button beside each part to change it. Then **Set up and
   apply** (**Set up** without game text). The first apply reads the game data from `Data.p4k`,
   which takes a while; later applies use the cache.
8. **Result** says for each part whether it worked and has a button for what is left, such as
   adding the overlay to OBS or pairing a phone. **Try again** repeats only what failed.
9. Restart the game if it was running: it reads the text file and `USER.cfg` only at start.

Leave at any point: what you chose is kept, and setup goes on where you left it. Setup opened for
one part closes without asking while you have chosen nothing.

### Setup, any time

Open it again with **Setup** on Home, **Open setup** in Settings > Game, or Ctrl+K. It shows what is
on now and changes only what you change. **Change** beside a part goes over that part's steps again.

For one part only, use the link on its own page (**Set up my screens** on Cockpits, **Set up with the
guide** on Game overlay, Stream overlay, Phone or tablet and in Live telemetry's settings, **Set up
starting with your PC** in Settings > Look and window), or type *set up* in Ctrl+K. **Set up LIVE**
on Home opens the game text steps.

**Unticking a part switches it off and deletes nothing:**

| Unticked | What happens | What stays |
|---|---|---|
| Better game text | Nothing | The applied text. To take it out, use **Remove changes** on Home |
| Live telemetry | It goes off, with what needs it, and its line leaves `USER.cfg` | Cockpits, display sets, overlays |
| Extra screens and MFDs | Displays no longer open with the game | Saved display sets |
| Overlay over the game, overlay for streaming | It goes off | Your overlays |
| Phone or tablet | LAN view goes off | Paired devices |

Channels already set up keep their settings when you add another one, so the Enhancements choices
(preset, text fixes, tag placement) apply only to the new ones. The Enhancements step and Review say
which ticked channels keep theirs.

If you had the app before version 2.3, Home offers setup once. **Not now** puts it away for good.

## Applying and channel status

The channel switcher at the top picks the channel every screen works on, and **Apply to
<channel>** writes it. Home shows each channel's state:

| State | Meaning | What to do |
|---|---|---|
| Applied | The game file matches your settings and the game build | Nothing |
| Game updated / Stale | A patch, a settings change or a newer app changed what the file should be | Apply again |
| Changed by another tool | Another tool or the launcher replaced the file | Apply again (the other file is backed up first) or leave it |
| Not applied / Not set up | Nothing of ours is in that channel | Set it up, then apply |

**Home** is built around one box that says what to do now on the current channel: the most
urgent thing first (game running, not set up, an interrupted apply, another tool's file, a game
update, never applied, game version not read), each with its own button (**Re-apply now**,
**Apply again**, **Set up**, **Check again**, ...), and "Nothing to do" when all is well. Other
things that also need doing show as short lines in the same box. Under it: the game build,
the build your text was made for, the last apply (strings changed, warnings, edits left out),
and a folded **Install location** with the game folder. On the right (below on a narrow
window): **Other channels**, each with its state, build and last apply plus **Re-apply**,
**Set up** or **Switch to**, and **Recent activity**, the last five things that happened on this
channel or on all of them, in plain words; open a line for its detail and one action, or
**All activity** for the full log.

### Why it asks to re-apply

When the text in the game is no longer what StarOrg Codex would write now, Home's box lists
each thing that changed since the last apply, one line each, and its title names the cause.
**Re-apply to use your changes** appears only when you changed something yourself; otherwise
the title says what did (**Re-apply: the game updated to build ...**, **Re-apply: this version
writes new text**, **Re-apply: text fixes changed**, ...). A lower or unreadable build reads
**Re-apply: the game build is now ...** or **Re-apply: the game build changed** instead. The game keeps showing the old text
until you re-apply. `starorg-codex status` prints the same lines.

| Line | What changed |
|---|---|
| The game updated to *new build*; your text was made for *old build* | A game patch: what it added or changed shows stock text |
| The game files changed on disk (with the same build number, when known) | `Data.p4k` changed size or time, for example after a launcher repair or verify |
| This app version writes different text (text version *N*; yours is *M*). New since then: ... | An app update that changes the generated text; the lines under it say what is new (up to five, whole versions, newest first, then "and N more") |
| You changed your enhancement settings / your own text edits | Enhancements or Strings |
| Your ship names changed | The Ships screen, or ships a fleet import added |
| The text fixes (patches) changed: *2 added, 1 updated* | A text-fix update (the official repository updates by itself), a repository you added, or a fix switched on or off |
| Your owned blueprints changed (*14 now, 12 at the last apply*) | New blueprints from Game.log or StarOrg Tools, or another character picked: the `[Owned]`, `[Missing]` and `[BP Owned]` tags may change |
| The WHERE TO GET lines were not ready at the last apply | The game data was still being read (a quick apply before launch); the rest is in place |

An app update that leaves the generated text as it was asks for nothing. Text fixes count only
when what an apply runs changes: a repository update that changes no fix for your build, a fix
for another game version, or a switched-off fix changing leaves the channel **Applied**. A new
owned blueprint counts only while mission text can show ownership (missions on, and `[Owned]`,
`[Missing]` or `[BP Owned]` on): in Minimal, or with all three off, it changes nothing.

**Older channels are hidden.** A channel other than LIVE whose game version is older than
LIVE's (an old PTU or TECH-PREVIEW install left behind after LIVE moved on; the build number
decides when the versions are equal) is left out of the channel switcher, Home's other
channels, the channel lists and Diff. A HOTFIX on exactly the same version and build as LIVE is
left out too: it is the same game twice. It comes back by itself when a newer hotfix is
installed. Nothing is deleted and launch hooks still see it.
Settings > Game > **Show older channels** shows them again; the line under that switch names
each hidden channel and why ("PTU hidden: older than LIVE (4.9.1 < 4.10.0)").

**Preview changes** on Home shows what an apply would do and writes nothing. An apply never runs while
the game of that channel is running or while the launcher installs it; it says so and waits for
you.

**Apply when the game closes.** While the game of the channel runs and something waits to be
applied, the Apply button at the top
right turns yellow and says **Apply when game closes**. Click it and it says **Will apply when
LIVE closes**; click again to cancel. A few seconds after the game has closed, StarOrg Codex
applies once, exactly as if you had clicked Apply (same checks, a backup first, the progress at
the top), says what happened in a message and in Activity (`Applied automatically (game
closed)`), and does not try again if it failed. If nothing needs applying by then, it says so,
in a message and in Activity, and writes nothing. Home's "Close the game" box has the same
button, **Save & apply** on Enhancements and Ships becomes **Save & apply when game closes**,
and the footer says what is queued. Unsaved changes on the open screen are not part of it: the
button asks first, like Apply. Another tool's text file in place: it is not queued; close the
game and use Apply to choose. The queue lasts while the app runs (minimised or in the tray
too); closing the app forgets it. Apply, Remove or Restore by hand on that channel cancels it.

**Always apply automatically when needed** (Settings > Game > Install, off by default) goes one
step further: whenever a channel needs a re-apply (**Re-apply needed** or **Game updated**), it is
applied by itself once the game is closed: when the game closes, when the app starts and after
the launcher updated the game while the app runs. Never while the game runs, never over another
tool's text file, and only once per game build and set of changes while the app runs, so an
apply that fails is not repeated until something changes or the app starts again. An apply
stopped by a safety check (the launcher still installing, a launch hook holding the channel) is
not counted: it is tried again at the next game close, app start or game update. The header shows
**Automatic apply on LIVE: game closed** while it runs. Restoring an older backup of StarOrg
Codex's own text makes the channel **Re-apply needed**, so with this switch on it is applied
again at the next game close or app start; turn the switch off first if you want to keep the
older text. It works only while StarOrg Codex runs; with the app closed, the launch hooks (Linux)
do the re-apply after a game patch.

### After a game patch

A patch replaces `global.ini`, so the enhancements are gone until you apply again. Home shows
**Game updated**; press **Apply**. On Linux with LUG Helper, the launch hooks do this for you
before every start ([linux: launch hooks](linux.md#launch-hooks), Settings > Game > Launch hooks).
From the command line: `starorg-codex apply --all --if-stale`.

**What changed this patch** on Home lists what the new build changed for the ships in your fleet
and the blueprints your characters of that channel own (HOTFIX uses LIVE's), one closed line
each; open a line for the changes:

- ships: cargo, crew, speeds, turn rates, shields, armour, weapon and missile damage, power,
  fuel, size, and the stock loadout (weapons, missiles and components by name and count);
- blueprints: the numbers of the item it makes, the craft time, the recipe of one craft (first
  tier) and the missions that award it with their odds;
- a ship or blueprint that is new in the game files or left them.

It compares the build on screen with the build of that channel the app read before it; when
that one is the same for your ships and blueprints (a small hotfix), with the one before. It
uses only game data the app already read: after a game update, press **Read game data** on the
card (or apply, or open a screen that reads it). The first build the app reads has nothing to
compare with, and the card says so; after an app update it uses the older build whose game
data is still in the app's cache, when there is one. Recipes are compared when both builds'
recipes were read (**Read game data** reads them); otherwise the card says they were not
compared. When the UEX shop prices are downloaded (Settings > Online and privacy), a blueprint
whose cheapest shop price moved shows it as a short figure on its line, like `Shop price +8%`;
UEX prices are reported by players. A price needs UEX prices from while each build was the
current one; with prices for only one build the card says so in one line. **Hide until the
next build** hides it
for that channel on this PC until the game updates. **Developer tools > Diff** stays the full
comparison of two builds.

## Enhancements

Enhancements -> one tab per area; the **in-game preview** on the right shows before and after
for the open tab's samples only, with the game's own colours (EM styles) where they apply
("No example for ... with these settings" when that tab has none). It needs the build's game
data: when it is not read yet or the cache is from an older version (footer `cache stale`),
press **Read game data** in the preview (about 10 s; reads `Data.p4k` into the cache and
writes nothing to the game), no apply needed.

While a read runs, the top bar shows it: the step (`3 of 5`), how long it has run, and under
the bar the dataset being read and where from ("mining: downloading prebuilt data", "bodies:
reading the game files (2 read)"). A step can cover several datasets, so the step number may
stay while that line changes; the moving stripe on the bar only shows the app is working.
Screens that wait for the data (Commodities, Loot) show the same bar under their **Read game
data** button. A dataset that could not be read is named there and in Activity.

- **Ships, Components, Ship weapons, FPS weapons, Missiles:** a stats block in descriptions
  (speeds, shields, damage, fire rate, range, ...). Each line can be switched on or off.
  - `Self-repair: 91s` on components and ship weapons is how long one self-repair takes
    (**Add self-repair time** under General; on in Recommended and Everything). The
    **Self-repair time** line on the Components and Ship weapons pages switches it per kind.
  - **Add bombs, bomb racks and countermeasures** (Missiles page; on in Everything only) adds
    stats to more bombs, bomb slots and the launch delay to racks, and to flare and chaff
    launchers how many they hold and how long they last. Racks and launchers are components, so
    the Components switch must be on too.
- **Name tags:** short tags in item names, such as `[IND-S2-A]` (class, size, grade), built in
  the Tag Builder. Ship components can also show their self-repair time: tick **Self-repair
  time**, and the tag becomes `[IND-S2-A-91s]`. It is in no preset.
- **Missions:** tags in contract titles (reputation, `[BP]`) and sections in contract
  descriptions: item rewards, spawns, mission details, with colours for headers, labels and
  rewards. Missions whose title or description is filled in by the game at run time (the
  text in the game files is only a `~mission(...)` placeholder, as for many guild-hall Local
  missions) are left as the game has them: no tags and no sections on that text.
  - The game often uses one description for several contract variants (every difficulty of a
    salvage job, each system it runs in). When the variants pay differently, MISSION DETAILS
    says which pays what instead of only a range, merging variants that pay the same:
    `Reputation: 100 (Very Easy, Easy) · 150 (Medium)`. Failure, Requires and Blueprint
    reward get the same treatment. The variant name comes from the game data, in this order: a
    difficulty in the contract's name (`Hard`, `VeryHard`, or the codes `VE`/`E`/`M`/`H`/`VH`/`S`),
    its rank (`Rank 2`), the standing it requires (with the faction when two standings have the
    same name), or the one system it is offered in. When nothing in the data tells the variants
    apart the range stays. A required standing whose name the game files lack reads `not known`.
  - `Requires:` names the standing and the reputation it starts at
    (`Requires: Jr. Contractor, 800 rep`); a standing that starts at 0 shows its name only.
    `CrimeStat:` is the crime-stat range the contract is offered in (`up to 2`, or `1–5`),
    when the game files set one.
  - `Cooldown:` is how long you wait to be offered the contract again after completing it
    (`Cooldown: 1 h ± 5 min`), for contracts the game files give a personal cooldown.
    `Respawn:` is how long the game takes to generate the offer again once it is taken
    (`Respawn: 5 ± 2 min`). Both come from the game files, in minutes; the `±` part is the
    spread the game rolls around the time. In the game log the two add up: a contract with a
    1 h cooldown and a 5 min respawn came back 65 to 76 minutes after it was completed. A
    contract a party member shares with you skips your cooldown.
  - A giver's intro contracts (offered once, before its regular ones) get the same sections,
    and their item rewards count for the `Reward:` line of WHERE TO GET.
    The faction's in-game name follows `Reputation` when the game data has one.
  - A contract that changes reputation with several factions gets one line each: a guild-hall
    contract shows the guild and the company (`Reputation (<guild>): 150` then
    `Reputation (<company>): 175`), guilds first. Reputation a contract takes from a
    rival faction when you complete it reads `Reputation loss (Faction): 190,500`, after the
    gains. A contract that pays one faction keeps exactly the tag and line it had.
  - **Each faction's amount** (switch under Enhancements > Mission titles, on by default;
    `title_rep_factions` under `[enhance.mission]` in `profile.toml`): when a title's contracts
    pay two factions different amounts, the `[N Rep]` tag shows both, guild first:
    `[250 / 425 Rep]`, each with its own range over the variants (`[100–250 / 100–425 Rep]`).
    Equal amounts read as one (`[50 Rep]`), losses never go in the title, and with three or more
    paying factions (whatever their amounts), or when the title would get longer than 80
    characters (the game shows the title on one line), the tag shows the largest gain. Off:
    always the largest gain.
  - **Affinity** (switch under Enhancements > Mission descriptions, on by default;
    `rep_affinity`): many contracts pay a faction in two reputation tracks, its standing and
    its *affinity* (the game data's `Affinity` reputation scope). On, the affinity gets its own
    line under the faction's reputation line, with the same per-variant handling:
    `Reputation (<company>): 400` then `Affinity (<company>): 100`; the reputation line and the
    title tag then count the standing only, and a faction paid only affinity gets only the
    `Affinity` line. A contract that gains no standing at all (some mission-giver contracts)
    keeps its `[N Rep]` tag from its affinity, the same tag as with the switch off. Off: one
    line per faction with its first entry in the game data, whatever the track, as before. What
    affinity does in play is not verified.
  - `Systems: Stanton, Pyro, Nyx` lists the systems when the contracts with this description are
    offered in more than one (a single contract offered in two systems gets it too). A shared
    description also gets `Shared text: shown on 9 contracts (Very Easy, Easy, Medium)`, so you
    know the text is not only about the offer in front of you; the names in brackets are the
    ones the lines above are split by, and are left out when a line shows a range. Title tags
    keep the short range (`[100–200 Rep]`).
  - **SPAWNS** (switch *Spawns*, on by default; turn it off under Enhancements > Mission
    descriptions, or `spawns = false` under `[enhance.mission]` in `profile.toml`) says which
    ships the contract spawns, one line per group: `Salvage target: Aegis Gladius (smallest,
    light damage, cargo: low value)`, `Friendly: MISC Freelancer`, `Hostiles (Wave 1): 2 ships ·
    Anvil Arrow, Drake Cutlass Black and 9 more (pilot skill 40)`. The game does not name the
    ships: it asks for "a ship tagged Salvage › Available to salvage › Smallest" (or a tag below
    it) or "a Criminal ship of combat class Easy", and the app lists the ships in the game files
    that carry those tags: the game's AI and salvage versions when there are any, never test or
    template records, a special edition only when its base ship is not listed, up to six names
    (fewer when the list length setting is lower). When one option holds most of the odds the
    line says `mostly ...`; a query any ship answers reads `any ship`. The size, damage, cargo
    and pilot skill in brackets are what the game applies to the ship it spawns. When no ship in
    the files matches, the line says what the game picks from (`picked by the game from Salvage ›
    Available to salvage › Smallest`). Variants that spawn different ships get a line each, named
    as in MISSION DETAILS (`Salvage target (Hard): ...`, `Hostiles (Wave 2; Hard): ...`); a
    variant without the group is left off its line. The role (target, friendly, hostiles) comes
    from the names in the game data, so a rare group can land under `Ships`. A contract that
    can bring an ace pilot ends the section with its chance from the game data: `Ace pilot
    chance: 25%`, or a line per variant when they differ (`Ace pilot chance (Super): 33%`).
- **Blueprints** (right after Missions): what a contract can reward and whether you own it.
  - The **blueprint list** under a contract's text, optionally with name tags.
  - **[Owned]** marks a blueprint the chosen character owns (blue, EM4, by default; *Colour the
    whole line* colours the full line); **[Missing]** marks one they do not own (off by
    default, only when an owned set is known). A blueprint you own can lack [Owned] when the
    game log it was received in is gone.
  - In titles, **[BP]** when a contract can reward a blueprint, **[BP?]** when only some of its
    variants can, and **[BP Owned]** when you own every blueprint it can award (on by default;
    it needs an owned set, so until one is known titles keep [BP] / [BP?]). A **[BP?]**
    contract also says why under its BLUEPRINTS list: "Not every offer with this title awards
    one" (only some variants award a blueprint) or "Awarded by chance: 25–50%".
  - In titles, **[Ace]** when an ace pilot can join the contract's fight: its own switch
    under In contract titles, off by default. The tag carries no number (the game does not
    take a percent sign inside a title); the chance is the `Ace pilot chance` line under SPAWNS.
  - Which character counts is set on the Blueprints screen (below).
- **Quest items:** two switches. *Add "Used in" to items missions use* adds
  `Used in: <contract> · <system>` to items the game data ties to a mission (ores, food, armour
  and Wikelo trades are left alone). *Add mission hints the game data does not have* is the
  built-in `quest-items` text pack with hand-written hints, starting with Vanduul-Tech Smugglers
  (Nyx): where the access card, the decryption keys and the passcode disk are found and where to
  use them. Each hint is skipped when CIG changes that item's text.
- **Where to get:** a WHERE TO GET block after the description (and after its stats block) of
  items and commodities, from the game files: loot containers, the NPCs that carry the item,
  crafting from a blueprint, contract rewards, mining places and ore quality. Names are never
  changed: an item whose description in the game files is its own name (a few mining modules)
  gets no block, so its name stays clean in lists and in the "Received Blueprint" notification.
  On ship components, ship weapons and missiles the block has no colours: the vehicle loadout
  screen prints colour tags as written.
  - *Detail*: **Short** is one line, `Get: Loot (Rare) · Carried by NPCs · Craft [BP] · Reward`;
    **Normal** is the header and one line per source with the top 3 places, `+N` for the rest
    (`Loot: Weapons rack (Rare) at Bunkers, Locker (Common) at Caves +3`); **Detailed** adds
    star systems, rough odds per box (`· 21%`, estimates), the quality spread and places with
    their own quality range.
  - **Carried by** names the NPC groups whose bodies can hold the item, outlaws before
    security, likeliest first (`Carried by: First Legion, Outlaws, Covalex +8`). Detailed marks
    security companies, says how many of a group's NPC types carry it when not all do, and
    adds the estimated chance per body when under 100% (`up to` when they differ):
    `Covalex (security)`, `First Legion (5 of 28 types) · 17%`, `Outlaws (3 of 12 types) · up
    to 50%`. A group is the gang or company a combatant's record names (its name from the
    game's text when there is one, else the record's words: `FirstLegion` -> `First Legion`;
    the generic ones are `Outlaws` and `Security`; enemies whose gang nothing names are
    `Hostile NPCs`), else the NPC's faction; a faction and a gang of the same name are one
    group. It covers what an
    NPC's loadout gives it (worn, wielded, or in its backpack: the security passes, each
    elite door-keycard combatant carrying the pass of its level) and what its body loot table
    rolls. Town NPCs (civilians, shop staff) and groups under 1% are left out of the line; an
    item only they carry gets no line. An item with no other source gets a block from this
    line only when its best chance is at least 25% (clothing) or 10% (armour, weapons, the
    rest). Where these NPCs spawn is not in the game data, so the line names no place. It
    needs the NPC loadouts, which **Read game data** and an apply extract; when they are not
    there yet the apply says so in a note (`where to get: carried-by lines left out`).
    Colours of one item that share a description show only the groups that carry every
    colour.
  - Each line (*Loot containers*, *Carried by NPCs*, *Crafting from a blueprint*, *Contract rewards*, *Mining
    places*, *Ore quality*, and the shops and sell prices below) can be switched off; a line with nothing to say is left out, and an
    item with no source gets no block.
  - *Add shops from my UEX files* (off by default): shop stock is in no game file, so shop names
    come from UEX files in the UEX folder (`uex-item-prices.json` and `uex-terminals.json`; the
    tab shows the folder and each file's age). They are downloaded when you turn on Settings >
    Online and privacy > *Download UEX market prices* and press **Fetch now** (there or on this tab), or you
    put them there yourself. Names only, never prices.
  - *Add best sell prices for commodities* (off by default, on in Everything): a **Sell** line on
    commodity and resource descriptions with the top 3 commodity kiosks that pay most, from
    `uex-commodity-prices.json` (downloaded by the same **Fetch now**):
    `Sell: ~9.6k aUEC/SCU at HUR-L2, ~9.2k at Rod's Fuel, ~9k at TDD Area 18 +4 (UEX, 21 Nov)`.
    Kiosk prices are player-reported and move every day, so the price is rounded to two digits
    and the line carries the day the prices were fetched; fetch and apply again for fresh ones.
    Kiosks that pay nothing, and kiosks UEX marks as not on LIVE, are left out. **Short** says
    only the best (`Get: Sell ~9.6k aUEC/SCU at HUR-L2 (UEX, 21 Nov)`), **Detailed** adds each
    kiosk's place and system.
  - Presets: Recommended has it on in Normal, Minimal in Short, Everything in Detailed with the
    shops and sell prices on.
  - The first apply per game build extracts a few datasets from `Data.p4k` (seconds; the
    Explorer Sources card and the MCP server share that cache), later applies reuse them.

- **Fix missing item names** (General, on in every preset): some items show a code such as
  `@item_Name_nvs_pilot_flightsuit_01_01_02` instead of a name, because CIG's text file lacks
  that key. This adds the key with a name: the name its variants share when they all agree,
  else the base item's name with the variant (`P4-AR Rifle (LR01)`, `... Magazine`), else a
  readable one made from the code (`NVS Pilot Flightsuit 01-01-02`). Items whose name in the
  file is a placeholder (`PLACEHOLDER - dmc_frontier_gloves_01_02_11`) get a name the same
  way; a real name from the game is never replaced. Where a public source confirms the real
  name, the built-in patch *Real names for items the game leaves unnamed* uses it instead,
  and its variants follow it (`Verdict LMG Magazine`). It is on the Patches screen and
  retires by itself once the game names the item. Mission rewards and blueprint lists show
  the same names. Whatever the switch, our own text never shows a raw `@key` or a placeholder.
  The switch is labelled **Fix missing item names and descriptions**: it also fills a
  description the file lacks (`@item_Desc_alb_jumpsuit_01_01_04`, mostly new colour variants
  of clothes and armour) with a sibling variant's real description from the game, without its
  last colour line (`The CFP edition is a deep fjord blue.`), so it never names the wrong
  colour. An item with no such sibling, or whose siblings' text names their own colour, keeps
  the code: the switch never invents a description. Stats and WHERE TO GET go on the filled
  text like on any other description.

- **Item facts** (General; four switches, on in Everything only): short lines after an item's
  description.
  - **Ships a paint fits:** `Fits: ...` on paints, worked out from the same tags the game matches
    paints with. After 12 ships the rest are counted.
  - **Where goods are illegal:** `Illegal in: ...` on commodities, and `Controlled: 0.125 SCU
    limit in ...` for goods you may carry a little of. It names only what each jurisdiction
    lists itself; a place can also follow the laws of the one above it, such as the UEE.
  - **What food, drink and medicine do:** `Restores: Hunger 21`, blood drug level and effects.
  - **Storage of armour and clothing:** `Storage: 1,500 µSCU`.

  What the game's own text already says is left out. The first apply with one of them on, per game
  build, reads its data from `Data.p4k` and takes longer. A quick apply before the game starts
  leaves what is not read yet for the next one.

Colours marked "look not verified" are our guess of how the game draws that style: switch on
the colour test line, check in game and tell us (Support). **Save** keeps the settings, **Save &
apply** also writes the game file. **Copy settings from...** copies another channel's
settings.

## Patches (text fixes)

The Patches screen lists the built-in fixes for known text bugs (on unless you switch them off;
*Fix known CIG text bugs* in Enhancements switches them all), the patches of patch repositories
(below) and your own patches. Each patch checks the original text first, so a fix CIG already
made is skipped as *not needed* and a changed text is skipped as *target changed* instead of
overwritten. **Add patch** creates your own edit; patches can be exported to a file and
imported again (patch packs).

The list shows at once. Working out each patch's state needs the build's full text table, so on
the first visit after a start or a change the badges read *Checking…* for a moment and then
fill in.

A patch can have **options**: parts you switch on and off on their own, as checkboxes under
its title (they work while the patch is on). For example one patch can shorten the other cave
minerals' names and, as a second option, mark Carinite (Pure) with `!!`. Changing an option
takes effect on the next apply, like a patch switch. Patches with options need app 1.9.0 or
later; an older app does not list them.

A patch can also **add text the game forgot**: when CIG's file lacks a line the game asks for,
the game shows the raw key (`@notification_..._Desc`). Such a patch (`op = "add"` in the file)
adds the missing line, and only while the game's file lacks it: once CIG ships the line, the
patch reads *not needed* and the game's own text is used. A patch on any other key the game's
file lacks still reads *missing* and writes nothing, so a typo never adds a line. The added
line shows in **Strings** as *Patched*, with an empty original; an edit of your own on it
wins.

### Patch repositories

Fixes can also come from GitHub repositories of patch files, so a fix reaches you
without an app update. A repository's patches change text only: no code, no game data. The list
groups patches by where they come from: *Built-in*, the official repository, each repository
you added (headed `<owner>/<name>`), and *Your own patches*.

- **The official repository** (`voidput/starorg-codex-patches`, headed *Official StarOrg Codex
  patches*) is always listed and cannot be removed. Its updates are used as soon as they are
  downloaded, without a review. Until the app knows the repository, its header says *Not
  published yet* and nothing is asked for.
- **A newer copy of a built-in fix.** When the official repository has a newer copy of a
  built-in patch, and your installed build is known and inside the copy's builds, the copy is
  used instead: the row moves under the official repository with a *Replaces built-in* badge and
  keeps the built-in's switch (a built-in you switched off stays off). Otherwise, or when the
  official repository is off or its copy cannot be read, the built-in applies.
- **Switches.** Each repository has a switch in its header, and each patch keeps its own (per
  channel, as before). A repository that is off is not checked and its patches are not applied;
  what it downloaded is kept. Switching one on checks it at once. Re-apply a channel to use a
  change. Settings > Online and privacy > "Download text fixes from patch repositories" (on by default) is
  the switch for asking GitHub at all: with it off nothing is requested, and patches already
  downloaded keep applying.
- **Adding one.** **Add repository** asks for an address (`https://github.com/<owner>/<name>`,
  nothing else; at most 20 added repositories), then shows a notice that its author can change
  the game's text, with the address in full. Nothing is downloaded until you press **Fetch**
  (with downloading switched off it says to turn that on first). You then see the name it gives
  itself, its description and every patch with every entry it brings. **Add** keeps that
  version, switched off; **Cancel** (or closing the dialog) deletes what was fetched. Switch the
  repository on to apply its patches. A repository added from the command line reads *Not
  reviewed yet* and cannot be switched on until you press **Review** and add it the same way.
- **Reviewing an update.** An added repository's updates wait for you: its header shows
  *Update waiting* and **Review update**. The review starts with a count ("3 changed, 1 new, 1
  removed") and lists new patches with every entry, removed patches, every changed field of a
  changed patch or entry (a dropped guard is marked), patches whose default changed, and files
  that could not be read. Until you press **Accept update**, apply keeps using the version you
  accepted before. When the repository changed again while you looked, nothing is accepted and
  the new review is shown. A file that could not be read because it needs a newer app version is
  not accepted with the rest: once you update the app, it shows *Update waiting* again and that
  file applies only after you review and accept it.
- **Private repositories** (2.3). An org can keep its patches in a private GitHub repository.
  In **Add repository**, tick **This repository is private** and paste an access token: a
  *fine-grained* GitHub token (it starts with `github_pat_`) made for that one repository, with
  the permission *Contents: Read-only*. Other kinds of token and SSH keys are refused, because
  they can do more than read one repository. The token is kept in your system's keyring
  (Windows Credential Manager, or the Secret Service on Linux; on Linux a private file in the
  app's settings folder when there is none, while on Windows it is not saved at all if Credential
  Manager refuses it), never in `config.toml`, and it is sent to GitHub's API
  only, for that repository only. A token pasted at **Fetch** is kept in memory for 10 minutes
  for **Add**; after that, or after a failed Add, paste it again. The repository's header shows *Private* and **Access token**,
  where you can paste a new token, **Test** one (two requests to GitHub; nothing is saved) or
  **Delete token** (the repository is then read as public). Reviews, updates and switches work
  as for a public repository. When the token is not on this PC (another computer, a reset
  keyring), the repository is not asked at all and its header says to paste the token again.
  When GitHub refuses it, the header says whether the token was refused (expired or deleted),
  may not read the repository (it needs *Contents: Read-only*) or does not cover it. **Remove**
  also deletes the token. Everyone who has a shared token can read the repository with it, and
  GitHub sees which account's token read it; tokens expire on the date set when they were made.
- **Each header** also has the date of the version in use and its patch count, **Check now**
  (the reason shows below it when it cannot be pressed), the last check's error, files that
  were skipped (with why), and for an added repository the name it gives itself (*Calls itself
  "..."*) and **Remove** (it also deletes what it downloaded and removes its patch switches from
  every channel).
- **Opt-in patches.** A repository can list patches that start off, for taste rather than fixes
  (renames, labels). They read *Off by default* until you switch them on in a channel.
- **Overridden.** When two patches change the same text, the later one wins: built-in, then the
  official repository, then added repositories in list order, then your own patches. The
  earlier one reads *Overridden by <patch>* and writes nothing; that is not a problem and not a
  warning. A later patch whose check of the original text fails does not block an earlier one
  that still matches. Two patches of the same level on one text are a *conflict*, and neither
  applies.
- **Copy to own patches** on a repository's patch writes an own patch you can edit (id
  `user-<id>`, title with " (copy)"). The repository's copy is then off in this channel only; in
  other channels both are on and your own copy wins by the order.
- **When the app asks GitHub:** at start (in the background), when you open Patches, at most
  every 6 hours per repository (30 minutes after a failed check), and at once on **Check now**,
  **Fetch** and when you switch a repository on. When GitHub's request limit is used up, the
  header says until when, and nothing is asked before then. After an update from a version
  without this, a one-time notice says so, with a way to the switch. See [privacy](privacy.md).
  A downloaded file that is later changed or deleted on disk is not applied, and the next check
  downloads the same version again.

Command line: `starorg-codex patches --channel LIVE` shows each patch's origin and id
(`official/<id>`, `<owner>/<name>/<id>`); `patches repos` lists the repositories with their
version in use, waiting updates, errors and skipped files; `repos add <url>` records one,
switched off and not reviewed (review it in the app); `repos enable|disable <url>` (also for the
official address; an added repository must be reviewed first); `repos remove <url>` (a private repository is removed in the app, which also deletes its
token; the list marks it *(private)*); `repos
accept <url>` prints the review of a waiting update and changes nothing; `--commit <sha> --yes`
accepts it (the commit from the review, its first 7 or more hex digits are enough; another
waiting update is refused).
`patches check <dir>` checks a repository folder with the same rules and limits as a download
and exits 1 on any error. Add `--strings <file>` to also try every patch against the game's
text: `<file>` is the game's `Data/Localization/english/global.ini` or a
`game-strings-english.json` (not a published dump: it leaves most text out). Each patch entry
gets the state the app would show for it: `applies` (the text it expects is there),
`not-needed` (the game already says it), `missing` (the key is gone), `target-changed` (the
text it expects changed), `conflict` (two patches write one key), and a few others. It exits 1
when any entry is `missing`, `target-changed` or `conflict`. It prints keys and states, never
the game's text. With `--json` the output adds `strings` (`format`, `keys`), `entries`
(`patch`, `entry`, `key`, `state`, `ok`, `detail`) and `failing`. The command-line tool never downloads anything itself: it uses what
the app downloaded.

## Strings

Every text in the game, what it says now and what it said before, with what each key belongs
to (**owner**, e.g. "Sample Hull 0 · description"). One **Text** column shows the text the game
will show; on a changed row the added words are highlighted and a muted **WAS** line under it
shows the original with the removed words struck through (the **Original** switch hides that
line; **Keys** hides the keys). Line breaks show as a small ↵. Search ("/" jumps to it) covers
names, keys and text; the **Groups** tree on the left narrows to ships, components, missions
and more (**Group by** type or manufacturer). Filter by **Kind** (*Unmodified*, *Enhanced*,
*Patched*, *Edited*) and **Sort**; **Clear all** resets every filter. Space opens a row in place
with the full text and **Edit text**, **Copy key** and the records that use it; Enter opens the
key's sheet to edit its text for this channel. Edits are checked against the game's rules as you
type and are written on the next apply. With **Show internal names** on (Settings -> Look and
window), the sheet also names the file each layer comes from.

## Blueprints

- **All · Owned · Not owned:** every blueprint of the build, the ones the counted characters
  own, and the rest. Each shows its count. **Maybe** (a dashed marker with the word) marks a
  blueprint an owned name could be, when that name fits several; it counts as not owned, so it
  is listed under Not owned and progress says e.g. *10 owned · 4 maybe*. Ownership is per
  character and channel (PTU progress is not LIVE progress). The list shows as soon as the
  build's blueprints are read and reloads after an import, a pull or a re-scan.
- **Some blueprints you own may be missing.** The app finds them in Game.log and the older logs
  the game keeps in `logbackups`. If a log was deleted, for example by reinstalling the game, the
  blueprints received in it cannot be found there. Add them by hand (next point), or with an
  import from Smart Citizen or a pull from StarOrg Tools.
- **Logs written while another text mod was installed** hold that mod's names. The app still finds
  the blueprint for a size and grade before or after the name (`S1A Slipstream`,
  `Slipstream [STH-S1-A]`), for a raw name key (`@item_Name_...`) and for `WhiteHot Racing Helmet` style names. No re-scan is needed.
- **I own this:** open a blueprint (in any view) and press **I own this** at the top of its
  detail to mark it as owned by a character, on the channel picked at the top (HOTFIX shares LIVE's
  list). With several characters and none picked under Ownership, a menu asks which. Once one of
  them owns it, the others are offered under **Who owns it** instead. It then
  shows *Added by hand* with the day you marked it, never as the day you received it, and counts
  everywhere: the `[Owned]`, `[Missing]` and `[BP Owned]` tags after the next apply, progress, the
  mission lists and, if you turned it on, the push to StarOrg Tools (without a received time).
  - It marks exactly that blueprint, also when others share its name.
  - **Remove** beside it under **Who owns it**, or **Undo** in the message, takes it back. Only the mark goes: a
    blueprint a log, an import or StarOrg Tools also names stays owned.
  - It stays when you re-scan the logs or re-import, also with Replace. **Reset blueprints**
    clears it; you can mark it again.
  - In *Not owned* the blueprint stays open until you close it, then it leaves that list.
  - An older version (1.13) shows and counts it, but its own re-scan with Replace removes it.
- **Search** (`/` focuses it, Down goes to the list, Escape clears it) matches the name, record,
  type and maker, and the title, faction and star system of a mission that awards the
  blueprint: type a mission or faction to see what it can award. Matches are highlighted.
- **Ownership** (next to the search): whose blueprints count (any of your characters, or one)
  and, with several channels, this channel or all of them. It is not a filter: **Clear filters**
  leaves it, and a link to another blueprint keeps it. The **…** menu holds **Import from
  Smart Citizen**, **Ownership sources** and **Characters** (which character the [Owned] tags
  use).
- **Filters** (one row, the same in every view): **Category** and **Where from**
  (*Guaranteed*, *From a pool*, *By chance*, *No known mission*), each with its count; **Sort**
  (Blueprint, Type, Owned by, Best way to get it, Missions, Maker, Size / grade, ...) and its
  direction (Owned by and Acquired start with the most and the newest); **More filters** for
  type, maker, size, source, character, missing for, channel (with All channels),
  reputation, **New in** and **Mission new in** (below). **Clear filters** clears them (not the mode, the search or the Ownership pick).
  Mode, search, filters, sort and the Plan's list are remembered per channel.
- **Owned by one, missing for another:** **Owned** with a character picked lists what that
  character owns; add yourself under **Missing for** (More filters) and only what you lack
  stays. The other character can be an alt, or a guild list pulled into a character through
  StarOrg Tools. With several characters picked a blueprint must be missing for each of them.
- **Views** (the picker on the right; your choice is remembered as your default; the arrow keys
  move between its buttons, Enter or Space picks):
  - **Table:** one row per blueprint with type, size and grade, who owns it, the best way to
    get it (award badge, mission, system) and how many missions award it. Click a header to
    sort by it. Click a row (or Enter) to open it in place; arrow keys move.
  - **Collection:** your progress (owned of total, a bar per category) and the blueprints as
    tiles by category, each with a tick, an empty ring or the Maybe marker and its best
    source. Click a category bar to show only it; fold a category to hide it (while you search,
    a note says how many matches are in folded categories and **Expand** opens them). A tile
    opens the blueprint in a panel from the right (Escape closes it); coming from another view
    the selected tile is only marked.
  - **Plan:** a short list on the left and **How to get it** on the right: the best bet first,
    then the other missions surest first, then the rest of its type and which you own. With
    nothing picked it sums up the list, and below that **Everything you need** sums the raw
    materials of one craft of every listed blueprint you do not own (maybe owned counts as not
    owned), in the same card as a [Wikelo](#wikelo) trade: SCU resources first, then items,
    each with the blueprints it is for and the highest "lowest quality" any of them asks for.
    Amounts only, no prices. The mode, search and filters narrow it with the list. Pick an
    option where a slot has a choice; tick what you have, **Copy list** copies it. Ticks and
    picks are kept per channel on this PC and dropped when the build changes. A listed
    blueprint the channel's game data has no recipe for (a name-only row, one of another
    channel) is counted under the card, not summed. Until the channel's game data is read the
    pane says so, with a **Read game data** button right there. If the materials cannot be read,
    it says why with **Try again**; when that happens after a change to the list, the last sum
    stays, dimmed, under the message. **List: Blueprints | Missions** above the list turns it around:
    - **Missions** lists the missions that award the listed blueprints, the ones with most
      still to get first. Each says its faction and system, how many of what it awards you own
      (*2 of 5 owned*, with a bar) and how many are missing (maybe owned counts as missing).
      **All** lists every such mission, **Owned** those that award something you own, **Not
      owned** only those that still award something you lack: Not owned + Missions answers
      "which mission gives me the most I still lack". The search finds a mission by its title,
      faction or system (then it lists all it awards) or by a blueprint's name (then only that
      blueprint); Category and Where from narrow what each mission lists.
    - Pick a mission to see its facts, then its blueprints split into **Still missing** and
      **Already owned**, each with its award badge and chance per run. Click one for the usual
      blueprint detail with **Back to** the mission (Escape goes back too).
  The selected blueprint, mode, search, filters and sort stay when you switch views; a filter
  that hides the selected blueprint closes it. **Also awards**, **Could be** and the rest of a
  type show another blueprint: if the list hides it, only what hides it is cleared (the search,
  a filter, or the mode; never the Ownership pick).
- **How to get it:** the missions that award a blueprint, surest first: **Guaranteed** (every
  completion awards it), **From a pool** (every completion awards one blueprint of a pool it is
  in; *1 of N*) and **By chance** (only some completions, or some variants of the mission),
  with the chance per run when the game data gives it. Each mission shows its in-game title
  (or its contract record when it has none), every faction it changes reputation with and by how much (guild first, a rival's loss last; a faction's affinity, `Company affinity +50`, after its standing), the star
  system when the game data names one, the type (Chain, Once only), the standing it requires,
  and the in-game MISSION DETAILS odds with the pool size. A pool mission also says how many of
  the blueprints the mission awards are still new to you (*3 of the 5 blueprints this mission
  awards are still new to you*; maybe owned counts as new). That count covers the whole mission,
  every pool and award of it, so it can be larger than the pool on the card. It is the same
  count as **N missing** in the Plan's Missions list with no filter and no search; with one on,
  the Missions list counts only the blueprints they keep and can show fewer. A blueprint you
  already own has nothing to win, so its detail says **Where it comes from** instead: no best
  bet and no chance, each mission saying what is left for you there (*Nothing new for you
  here: you own all 5*), with the pool facts for reference. **Also awards** lists the mission's
  other blueprints: click one to show it. With [Developer tools](#developer-tools) on, **Find in Explorer**
  searches the Explorer for the contract's record. A blueprint no mission awards says so;
  until a build's contracts have been read (a local read of the game data) its missions are
  *not known*. **Who owns it** lists the characters (source and since when). In All channels
  every build's missions are listed, each with its channel when not every build has it.
- **Added in:** a blueprint or mission that a game version added carries a small chip,
  *Added in 5.0* (*· PTU* while it is on no LIVE build yet, *· removed* once a later build
  dropped it). What was already in the oldest build known gets no chip in the lists and a
  muted *4.10 or earlier* in its detail, never "added in" that build. In lists and tiles the chip
  is short: a dashed outline means PTU only, a struck-through label means removed. The detail
  spells it out: the first build it was seen in, the first LIVE build (when the builds say so),
  whether earlier builds were published at all, and where it comes from. A mission's date is
  its oldest contract's (on LIVE when any of its contracts is, removed only when all are), shown
  as **Added** among its facts with its first build. **More filters -> New in** keeps the
  blueprints one game version added; **Mission new in** keeps the blueprints a mission that
  version added awards, and in the Plan's **Missions** list only those missions (newest
  versions first in both). The **Added in** sort lists the newest blueprints first (unknown ones
  last). The data comes from a published index of the game builds (with Settings > Game >
  **Download prebuilt game data** on, refreshed about once a day in the background; the first
  download shows on the open page within seconds of landing) and, for builds newer than the
  index or with that switch off, from the builds this app has read on this computer: the builds
  of its first run (every channel) only count as "or earlier", and builds are compared by
  version, so reading an older build later never makes something "new". Something neither
  knows shows no chip. Only these views show it: the game's own text is not changed.
- **Ownership sources** (the **…** menu; the section below the finder stays open or closed as
  you left it) holds the character for [Owned] tags, Fix owned blueprints, StarOrg Tools and
  Markers in game.
- **Where ownership comes from:**
  - **Game logs.** The game writes `Received Blueprint: ...` to `Game.log`. Only the game's own
    notification line counts, not the same words inside another line (such as a channel name
    another player chose). It goes to the character the log's login line names; when a log
    only names one character without marking it current (seen on game build 5.0), that
    character gets it, and when it names several none does (shown as unattributed). Names
    with quotes in them (such as `Model-K2 "Dire Camo" Rifle`) are read whole; versions before
    this fix cut them at the first quote, so the first scan after updating reads your logs
    again once and adds just those (a copy of the store goes to `blueprints/backups/` first).
    The cut leftovers (such as `Model-K2`) are removed once the app has that version's game
    data loaded, or on the next blueprint import; a leftover that is a blueprint name of its own
    stays. The app reads new lines when you open Blueprints; on Linux the
    post-exit hook does it after every session; the CLI with `starorg-codex blueprints scan`.
    On Windows, a scheduled task can scan and re-apply for you
    ([windows](windows.md#after-playing-blueprints-and-re-apply)).
  - **Import from files.** **Import from files** reads Smart Citizen's blueprint tracker export
    (`owned-blueprints.json`) into the character you choose.
  - **StarOrg Tools** (optional, off by default, needs sign-in): pull your owned list into one
    character, push the characters you tick ([privacy](privacy.md#starorg-tools)). It covers
    LIVE's blueprints only: on LIVE and on HOTFIX (which shares them, with the same ticked
    characters and the same request), never on PTU, EPTU or Tech Preview, where the StarOrg
    card says *StarOrg sync covers LIVE and HOTFIX* and nothing is sent or received, by hand or
    after the game closes. Entries an earlier version pulled into a PTU list stay there (nothing
    is deleted) and are not moved anywhere.
- **HOTFIX counts for LIVE:** HOTFIX is a hotfix build of LIVE (the same universe and the same
  account), so it has no blueprint list of its own: what you learn on HOTFIX is owned on LIVE,
  and the other way round. Both channels read the logs of both, both show the same characters
  and blueprints, and HOTFIX's Blueprints screen says it shares LIVE's. A blueprint learned on
  HOTFIX makes LIVE's applied text out of date (*owned blueprints*) until you re-apply. PTU,
  EPTU and Tech Preview are separate universes and keep their own. After updating from a
  version that kept HOTFIX apart, the first time the app (or the CLI) reads your blueprints it
  adds HOTFIX's old list to LIVE's, per character, keeping the earliest date (a copy of LIVE's
  goes to `blueprints/backups/` first, and Activity says so). The old HOTFIX files stay where
  they were, untouched, so an older version still finds them. Only what was never merged is
  added later (when an older version wrote that list again): a copy, a restore or a re-save
  adds nothing, and a reset, a Replace or a forgotten character stays as you left it on LIVE.
  Reset, Re-scan with Replace and Re-import on HOTFIX change LIVE's list too, and their
  dialogs say so. LIVE and HOTFIX also share one *Character for [Owned] tags* setting (kept
  with LIVE's; a choice made on HOTFIX before this version counts while LIVE's is still
  *Newest session*).
- **Update the launch hooks with the app:** the post-exit hook runs the command-line tool. An
  older one keeps HOTFIX apart and, when it reads LIVE's logs, drops the notes of which HOTFIX
  logs were read; the next scan then reads those HOTFIX logs from the start once more. Nothing
  is lost or counted twice; that one scan just takes longer. Update the command-line tool
  together with the app.
- **Character for [Owned] tags:** *Newest session* (the character of the newest session in this
  channel's logs; on LIVE and HOTFIX, in the logs of both), *One character*, or *Any of my
  characters*. A setting naming a character that was forgotten falls back to *Newest session*,
  and the apply says so. The CLI equivalent is
  `starorg-codex blueprints use`, or `apply --character` for one apply.
- **Fix owned blueprints:** after a character reset or wipe, **Re-scan game logs** reads every log
  again from the start and **Re-import from files** imports the last export again. Both
  show what changes before writing. Re-apply afterwards so the markers update.
- **Reset blueprints** (same card): for after a wipe, when the game took your blueprints but
  the app still lists them. Pick the character; the app removes every blueprint it has for that
  character, from the game logs, Smart Citizen and StarOrg Tools. They stay removed: reading
  the old logs again or importing an export made before the reset adds nothing, and a new
  character id after the wipe keeps the reset. Blueprints you receive afterwards are added as
  usual. If you have played since the wipe, give the day of the wipe in *Keep blueprints
  received from this day on* (the day starts at 00:00 UTC) and the later ones are kept. You see the list before
  anything is removed, and a copy of the store goes to `blueprints/backups/` first. StarOrg
  Tools keeps its own list on the server: a pull leaves out what it dates before the reset,
  but clear the list there too. CLI: `starorg-codex blueprints reset --character <name>
  [--before 2026-05-01] [--dry-run]`.
- **Markers in game** sums up which markers are on and links to Enhancements > Blueprints.

### Upload to Dumper's Repo

**Dumper's Repo** is a plugin: **Settings > Add-ons > Plugins > Dumper's Repo** (off by default;
search "Dumper" finds it). It marks your LIVE blueprints as acquired on dumpers-repo.com, a
community site not run by StarOrg Codex. Turn it on, then on the site open **Dumper Apps >
StarOrg Codex**, click **Create sync key** (it starts with `tp_`; the BP Dumper's `dr_` key does
not work here) and save it on the plugin's page. **Sync now** sends what your account is missing.
**Send new blueprints automatically** does the same for each new unlock while the app runs.
Names several blueprints share are listed for you to mark on the site. A first sync goes as one
list and brings one notification there. While the plugin is on, Blueprints shows a **Dumper's
Repo** card under StarOrg Tools with the same **Sync now** and last result. Turning the plugin
off stops every upload and keeps your key; **Revoke sync key** on the site stops the app too.

In 2.1 this was the switch **Upload blueprints to Dumper's Repo** under Settings > Online and
privacy. It is the same switch: if it was on, the plugin is on after the update, with your key.
Online and privacy still counts it among the connections and links to the plugin. What is sent:
[privacy](privacy.md#network).

## Ships

Import your fleet from the RSI+ export (Hangar, ships, **Export fleet**, HangarXPLOR JSON):
that file is the supported one. FleetYards, FleetView and hangar.link files in the same format,
a CSV, or a plain list (one ship per line) are read too but are not tested. Then match the rows the app could not place, then put your ships in the order
you want them in game lists and give them names. *Write ship names into the game* adds this to
the next apply. A new import adds new ships to the end of My ships but never takes any away;
to start fresh, tick **Remove all ships first** in the import dialog: My ships then keeps only
the ships of that import (with their names, groups and places), and the check lists what goes
before anything is removed. CLI: `starorg-codex fleet import|list|match|clear` (`--prune` for
the same).

**Open in Lab.** The flask button on a ship (My ships and All ships) opens it on
[StarOrg Lab](https://lab.starorg.tools) in your browser: *Time to kill*, *Missiles and
countermeasures* or *Fire targets*, with that ship as the target. LIVE and PTU only, the versions
the Lab has; while its PTU data is older than LIVE, some Lab pages show LIVE instead. No button shows when several game records share the ship's name. If the Lab does
not have a ship yet, its page says *Ship not found* and names the ship it shows instead. On **Mining**, *Open in Lab
map* shows where an ore is found. An open contract's place opens there too
([Missions](#the-missions-panel)).

One item opens there too: *Open in Lab* on an open blueprint, a shop item's comparison, a loot
item or an Explorer record. A guided missile or torpedo opens *Missiles and countermeasures* with
it picked; an armor piece or an FPS weapon opens *Personal kit* with it worn or carried. That
replaces the kit you had open there; kits you saved in the Lab stay. The button needs the
channel's game data and shows only for items the Lab lists, so ship weapons, rockets and grenades
have none.

### A ship list from a link

RSI+, or any other site, can hand the app a list of ships with a link. It opens the Ships screen with
the import dialog on **Paste a list** and the list in the box. **Nothing is checked, imported or saved
until you press Check list and then Import**; the dialog says that the list came from a link.

```text
starorg-codex://fleet/import?ships=<ship>[,<ship>...]
```

- Example: `starorg-codex://fleet/import?ships=Arrow,2x%20Cutlass%20Black`
- An entry is a ship name without its maker, or `2x Name` for two (1 to 999), percent-encoded: `%20` is a
  space, `%2C` a comma in a name (the box shows a space for it, which matches the same), `+` a plus.
- Strict: only `ships`, once; at most 200 entries of at most 100 characters each, and at most
  2048 characters for the whole link. An entry starts with a letter or digit. Control, line break
  and invisible characters, a bad encoding, an empty list, a `#` part, a port, a user name or any path
  but `/import` refuse the whole link.
- Your own work stays. If the dialog holds text you typed, a report or a running import, it keeps that and
  offers **Use the link's list** or **Keep mine**. Unsaved changes on another screen ask first, as for
  every link. With another dialog open the list waits until you close it.
- While the page cannot show ships yet (the channel is not set up, or its game data is not read), a line
  there says that a list waits, with **Discard list**. A newer link replaces a waiting list. After
  10 minutes, or when you go to another page or choose to stay with your unsaved changes, a waiting
  list is dropped and a message says so.
- The list is kept in memory only. Closing the dialog drops it, unless you edited it: then the text stays
  in the box, as text you typed does. Restarting the app drops a list that waits. Click the link again to
  get it back.
- Activity gets one line per link: the number of entries, or for a refused link its length and the
  reason. No ship name is logged. It works in every build.

## Shops

**Shops** (Game data group, or Ctrl+K) shows where to buy or sell an item and what each shop sells.
Shop stock is in no game file, so the list is UEX market data (player-reported): turn on
*Download UEX market prices* in Settings > Online and privacy and press **Fetch now** (the screen
offers both while the files are missing, and **Network settings** when downloads are off). The
line at the top says how old the data is ("Prices from 21 Nov, 27 days old", with a warning
icon after 14 days).

The **Items | Shops** switch at the top picks the mode; the screen opens on **Items**.

- **Items** (search first): one search box ("/" jumps to it) over item, UEX name, shop, place,
  system and category, a system filter and **All / To buy / To sell**. Category chips count the
  offers. The table has a row per shop offer: **Item**, **Shop**, **Location**, **You pay**,
  **Shop pays**, **Updated**; every column sorts. When two or more shops quote an item the best
  rows are tagged **Cheapest** and **Pays most**, and an old price gets a warning icon. Open a row
  (Enter or click) to compare every shop for that item, where to buy cheapest first and where to
  sell best first, with **Everything this shop sells** and **Copy name**. Arrow keys move
  through the rows. Clicking a shop name opens it in Shops mode with the item filtered and a
  **Back to item results** link. The first time, Items reads every shop's list once ("Reading
  prices of N shops…"); after that it is quick until the data or the channel changes. Ctrl+K
  offers **Where to buy "…"** for whatever you type, which opens this search.
- **Shops, left:** every shop by star system, then place, with how many items it lists and what it
  mostly sells. Search by shop or place name (`grim hex`, `area 18`, `ruin`), or pick a system.
- **Shops, right:** the picked shop's items by category: FPS weapons, FPS attachments, armour &
  clothing, ship weapons, missiles & torpedoes, ship components (shields, coolers, power
  plants, quantum drives, ...), mining & salvage, consumables, other. The chips keep one
  category; *Filter items* narrows by name. **You pay** is what you pay, **Shop pays** what the
  shop pays you, **Updated** the day UEX last confirmed the row ("14 Nov"; a warning icon after
  30 days).
- An item the game data knows carries the game's name (UEX's name below it when it differs);
  with [Developer tools](#developer-tools) on, the name opens its record in the Explorer. Personal items link once
  the channel's game data has been read (any apply or preview). Ship guns, missiles and
  components come from a second dataset: while it is missing the screen says so and offers
  **Read game data** (the same job as in Enhancements; nothing is written to the game, the
  first read of a build takes a minute or two, under the memory limit). Rows no record matches
  still get their category from UEX.


The screen keeps the mode and the search until the app closes.

To find which shops sell one item you can also open it in the Explorer (Sources card, Buy rows)
or ask the MCP server (`where_to_buy`); `shop_inventory` lists one shop's items there too.

## Commodities

**Commodities** and **Mining** (Game data group, or Ctrl+K) are one screen with two views; each
sidebar entry opens its view, **Open in Mining** on a mineable resource goes from one to the
other, and both read the same cached game data, once per build. List and detail sit side by
side unless the window is narrow. "Game data of LIVE not read yet" means nothing is cached for
this build; "needs reading again for this version" means it is cached but another version of
StarOrg Codex read it (Activity says which dataset and why). **Read game data** fixes either;
the same two messages show on Loot, Wikelo, Shops and the Blueprints plan materials.

### Commodities tab

**Commodities** lists every tradable resource of the channel's build
(ore, refined metal, gas, processed goods, ...), from its game data. Until that data is read
the screen offers **Read game data** (the same job as in Shops; nothing is written to the
game). Ship-system placeholders (heat, power, life support) are left out.

- **Left:** the resources by group (`Metal`, `Metal > Unrefined Ores`, `Mineral > Raw
  Minerals`, ...), searchable by name, record or group, with a chip per top group. *volatile*
  marks volatile cargo, *raw* a form that refines into something. Arrow keys move the pick.
- **Right:** the picked resource. Under its name (group, density, Raw / Volatile tags) a row
  of fact tiles (sells for, buy for, profit per SCU, quality, volatile, mined at N places,
  refines into / refined from) jumps to the matching section when clicked. Then the prices,
  **Sell here** and **Buy here** side by side (best kiosk first, old rows marked), the quality
  (range, place overrides and the values the game shows, with estimated shares), where it is
  mined (bodies and belts, and spots in caves, asteroid bases and events, with a link to the
  Mining view), its forms (what it refines into and from, both clickable), volatility and what
  impacts and explosions do to volatile cargo, and the cargo items that hold it (with SCU).
  Sections the data has nothing for are left out and named once at the end. A refined form
  points at its raw form for where it is mined.
- Kiosk prices are UEX data (player-reported), read from the same UEX files as Shops: with
  *Download UEX market prices* on, **Fetch now** gets them; the top line says how old they are.
  Anything the data does not cover shows a quiet "Not known" line.
- **Trade calculator** (under the kiosk prices, when UEX has any for the resource): type an
  amount in SCU, or pick one of your ships (the fleet the Ships tab lists) to fill in its stock
  cargo grid. A ship whose cargo the game data does not give shows without a number and leaves
  the amount alone. Pick the buy and the sell kiosk (the cheapest and the best paying of the
  listed ones by default) to see the cost, revenue, profit, profit per SCU and margin (profit as
  a share of the cost). Prices are UEX (player-reported), as old as the line above says. The
  amount is not capped: the UEX files have no stock to buy or demand to sell. Your fleet loads
  only when you first use the calculator; the last amount and ship are remembered on this
  computer.

The list carries names and groups only; a resource's detail loads when you pick it. Both come
from the build's cached data, built once per build, so switching screens does not rebuild.
A mineable resource's **Where it is mined** has a **Mining details** link to the Mining tab.

### Mining tab

**Mining** lists every mineable resource of the build: ores, gems and raw minerals, the
hand-mined and ROC-mined ones, and the harvestables with a quality curve. Chips narrow it by how
it is mined (**Hand**, **ROC**, **Ship**); **Best quality** sorts by the best place's chance of
a high roll.

**Scan signature**, on top, answers the number your scanner shows over a rock: type it and press
Enter or **Look up**. You get the rocks it can be, how many of them (a cluster shows the sum of its
rocks, so 7,170 can be two rocks of 3,585), how each is mined, and what it can hold, the largest
expected share first. One number can fit several rocks. When nothing adds up, the closest rocks
come first with how far off they are. The last few lookups stay as buttons until you close the app.
It needs the mining data of this build (**Read game data**).

**By place** turns it around: every planet, moon and belt by system, with how many resources
spawn there. Pick one to see them all, ship-mined, ROC-mined and hand-mined apart, most common
first: share of patches, patch size, the most of the rock that is the resource, and the share of
rolls at 700 or more. The chips and the search work there too (search a place or a resource:
`hadanite` lists every place with it). A resource in two rocks at one place shows its more
common one; click its name to open it under **By resource**, with every rock. Nyx I (5.0) shows
the ground and the density in place of the patch columns (see *Ground* below).

**By resource**: pick one for:

- **Raw to refined:** what it refines into (click it for its Commodities row; the header links
  the resource's own row too). The refining yield is not in the game files (the server works it
  out), so it says "not known".
- **Quality:** the base curve, the values the game shows with estimated shares, and each place
  override (`Pyro System`). An override applies to a place only when it names that place's body
  or its system ("Pyro System"); one naming the body wins over one naming the system. An
  override naming a station or a place no spawn row is says so and is applied nowhere. A place
  whose system the data does not give (Lagrange points, asteroid clusters) shows "curve not
  known" where a system override exists, not "same as base".
- **Rock physics** (folded, open it to see): resistance, instability and the optimal charge window (where it sits, how far
  it moves, how thin it is) from the game's mineable element records. Rock mass is not known:
  the game rolls it when a rock spawns.
- **Where found:** every body or belt that spawns it. **Recommended** first (the default),
  **Most common** first or **Best quality** first; a click on a column header sorts by that
  column (again: the other way, a third time: off), and the chosen button orders the rows the
  column ties. The columns:
  - **#**: the rank among places mined the same way, and a **Best pick** line above the table.
    An estimate of where you get the most good rocks for the time spent searching: how often
    the rock's patches show up, how many rocks a patch holds and how many of them roll 700 or
    more, with a little off for thick air, high gravity and a long climb to quantum. It does
    not know how far away a place is. A place with no patch size, an unknown curve or a quality
    scale below 1 is not ranked, and says why.
  - **Air**, **Gravity**: the body's surface air pressure (atmospheres) and gravity (g), read
    from the game files. Thinner air means less drag and lower gravity makes hovering easier;
    the files give no speed figures, so the app shows none.
  - **To quantum** (*est.*): how far you climb before quantum travel works: the game's minimum
    height (2 km), or where the air gets thin enough when that is higher.
  - **Ground** (game version 5.0 and later, Nyx I): from 5.0 the game places Nyx I's surface
    rocks in the planet's own file, by ground type, with no spawn table. Such a place shows
    *mostly on granite (est.)* (or arid, semi-arid, limestone, balanced) after its name: the
    ground with the highest density for that rock, every one of them when several tie. It is
    an estimate: no file says density means where a rock spawns most. Open the row for all
    its grounds and their densities. The file gives no spawn weight, so the place has no *Of
    patches*, *How many* or *Patch size* and is not ranked; the density's unit is not stated
    and it does not compare with other places. Only ship-mined rocks are placed this way: the
    hand-mined rocks the star map text lists for Nyx I are in no file read here.
  - **Of patches**: rocks spawn in patches of one kind of rock. Of the patches of that mining
    kind at the place, the share that are this rock.
  - **How many**: patches of this rock against the place with the most ("most", "0.5×"). The
    files give no count per place.
  - **Patch size** and **≥ 700 a patch** (*est.*): rocks in one patch, and how many of them
    you can expect at 700 or more. Each rock rolls its own quality.

  Open a row for the body's radius, air height and estimated air density, the chance that a
  patch holds one of the best rolls, and the rank or why there is none. Each row also shows its mining kind, its quality range and where the curve comes from
  (*same as base*, the override, or not known), the estimated share of rolls at 700 or more
  (*est.*: a normal curve cut to its range), the best shown rolls with their shares, and the
  difficulty. A row whose
  ore has a quality scale below 1 in that rock (the records give ×0.49 or ×0.79 for many) is
  marked `*`: how the game applies the scale is not in the data, so the share is not changed,
  may be lower, and the row sorts after full-scale rows in **Best quality**. Names come from the
  body, else the provider key (`Yela Belt`, `Lagrange A`). Open a row for its quality first (range, share at 700 or
  more, best rolls with their shares, the scale note), then one rock line (tier, kind, how much
  of it is this ore, what else it can hold, scan signature) and the difficulty with its inputs.
- **Hand-placed spots:** caves, asteroid bases and events whose spawn points place the rock;
  they roll the base curve (the data does not say which system a spot is in). **Slots** says
  how many of the spawn point's slots hold the rock ("3 of 4"); **Slot share** is the chance
  that a spawn picks it, by the slots' weights.

**Estimates.** The quality shares and the difficulty are worked out, not read, and say so:

- **Difficulty** (easy, medium, hard) scores resistance (below 0.2, below 0.6, else), instability
  (below 100, below 500, else) and window thinness (below 0.6, below 1.5, else) 0, 1 or 2 points
  each: 0-1 of 6 easy, 2-3 medium, 4-6 hard. A missing input is left out and named.
- **No ship or laser pick.** The kind column says whether a rock is hand, ROC or ship mined
  (from the game data). Which laser head suits a ship rock depends on more than beam power
  (resistance and instability modifiers, window size, module slots), and the game files read
  here hold only power and range, so no head or ship is recommended.

The rock physics come from a dataset **Read game data** adds; a build read before it shows "not
known yet" and the top line offers **Read game data** again.

### Refinery orders

Under the Mining list (and on the Mining page before the game data is read, or when it cannot
be read), **Refinery orders** keeps your own refinery work orders with a countdown. The game logs nothing when you
place an order, so you type it in:

- **Add:** the station as the refinery names it (earlier stations are suggested), the ores, an
  optional note, and the time left the refinery shows in hours and minutes.
- Each order shows its time left (`2h 05m`, `12m 05s`), **Time up** once it has run out, or
  **READY**. The tick mark marks one ready by hand; the pencil edits it. Leave the time as it is
  to keep the countdown, or change it to count down again from now (a READY order runs again).
  The bin deletes it (click twice).
- **Clear finished** removes the READY and time-up orders.
- **From Game.log:** while **Live telemetry** runs with **Read Game.log events** on (the Live
  telemetry page is open, or the telemetry display window keeps it running), the game's
  "refinery work order completed" notice marks that station's orders READY, whichever page you
  are on: as many as the
  notice says, soonest due first (the notice never says which order, so this is a best guess),
  the station matched without regard to case. A notice from before you added an order does not
  count for it, and the same notice is never counted twice. The game often shows the notice only
  when you log in. Leaving the Live telemetry page stops the stream (unless the display window
  holds it), and with it the marking; the countdown still runs and **Mark ready** works by hand.

The orders stay in this app on this PC (one list for every channel, up to 100) and are never
sent anywhere. With the [telemetry bridge](#telemetry-bridge) on, other programs on this PC, such
as a dashboard tile, can read each order's station, due time and status; not its ores or note.

## Loot

**Loot** (Game data group, or Ctrl+K) shows what drops where, from the channel's game data (loot
tables and where they spawn). It reads only what is already read: while the loot data of a build
is missing the screen says so and offers **Read game data** (the same job as in Enhancements and
Shops; nothing is written to the game). Nothing loads before you open the screen.

**Show** under the search switches sources on and off: **Containers** (crates, boxes, racks),
**Loose** (items lying loose) and **NPCs** (body loot, worn gear and what an NPC's name says it
carries: the enemy drops). Off hides the rows with nothing from the sources left on, in both
lists, and the drops from it in the detail; the app remembers the switches.

Both lists are collapsible trees, closed until you open a branch (the app remembers which
branches you opened, per list). Each branch shows how many rows it holds and the best odds
below it. Typing in the search filters the tree and opens every branch with a match; the
category filter keeps one kind of place or category. Up/Down move, Right opens a branch (or
enters it), Left closes it (or goes to its parent), Enter opens a branch or picks a row, and
typing a few letters jumps to the next row starting with them.

- **By area:** kind of place (Caves, ASD facilities, Distribution centres, Outposts, Stations,
  ...) -> a middle level from the area's id where several areas share one (a cave's planet or
  `Occupied`, a distribution-centre wing such as `Cargo wing`, `Colonial` outposts, the `Rund`
  station) -> the areas. A place with a single area is a row of its own (`Battaglia`). Names
  never show the game's preset words (`lootgeneration`, `v3slotpreset`); run-together and
  misspelt words are fixed (`Highsecurtiy` -> `High security`, `Foodanddrink` -> `Food and
  drink`), and an area with nothing more to say is `General`. Two areas that would read the
  same are told apart by their preset family: `General (v3)`, `General (multi)`, `General
  (classic)` are different slot presets of the same place. Pick an area to see every item that
  can drop there, grouped by where in it the item is (`Lying loose`, `Weapons rack`, `Large
  mining crate`, `Medical crate`, ...), each row with its rarity and `always in it` for a rack.
- **NPCs (body loot)** is a kind of place in the area list too: what an NPC's body can hold,
  from the actor loot tables, in groups **Pilots** (`Ace pilot`), **Ground combat** (`Grunt`,
  `Soldier`, `Sniper`, `CQC fighter`, `Grenadier`, `Juggernaut`, `Techie`, `Large-ammo
  carrier`), **Prisoners** and **Bosses** (`Art Kelvin`, `Mendo Ren`, `Remy Kettle`,
  `Juggernaut (elite, SOO)`, `Rock Cracker boss`). A group with one NPC is left out, so that NPC
  sits right under the kind. The `... (with council scrip)` rows are the game's second table of
  the same NPC type with a council scrip slot added; the data does not say which NPCs use
  which, so both are listed. Template tables (`_TEMPLATE`) are no NPC and are left out. Pick an
  NPC to see every item it can carry, grouped by the slot of its table (**Ammo**, **Medpens**,
  **Scrip**, **Medals**, **Unique item**, ...). This is body loot, what the NPC carries in its
  pockets; what it wears is its worn-gear row (below), linked from the top of the list. Which
  places or missions spawn which NPC is not in the data, so no NPC names one.
- **NPCs (worn gear)** is a kind of place too: what each NPC type can spawn wearing and
  wielding, from its loadout records (the outfit, armour, weapons, grenades and medpens its
  body can be looted for). The rows sit by faction (**Criminals**, **Civilians**, **Nine
  Tails**, **Private security**, ...) and, where a faction has several kinds, by role (**Pilots**,
  **Ground combat**, **Guards & security**, **Shopkeepers & staff**, ...); a faction with one
  row names it (`Grunt 02 (Nine Tails)`), and no level holds a single row. Records with the same
  name and the same gear (the male and female versions of an NPC) are one row, listing their
  classes; two rows with the same name are told apart by sex, else by a variant number. Test
  and template actors are left out, as are body, head and hair parts and items tagged as not
  lootable. Pick a row to see its gear by slot, in body order (**Undersuit**, **Helmet**,
  **Torso**, **Arms**, **Legs**, **Backpack**, **Clothing**, **Primary weapon**, **Sidearm**,
  **Utility**, **Optics**, **Magazines**, **Grenades**, **Medical**, ...), each item with the
  estimated chance the NPC spawns wearing it, the loadout's wear range as the data gives it
  (`Condition not known` when the loadout sets none) and, when its body has a loot table, a link
  to its body-loot row. The chance is an estimate: where a loadout picks one of several options
  the data gives no weights, so an even pick is assumed (one of two helmets: 50%), compounded
  through nested picks. An item an option holds more than once (two magazines beside their
  rifle) is there as often as the option is, not twice as often. Loadout options gated by tags (`AI/NpcClass/Heavy`,
  `LoadoutIdentifier/LB_Elite`, an `OR` or `NOT` of them) are decided from the NPC record's own
  tags: an option it does not qualify for is left out. Groups of the same name in one loadout are
  one pick; of those, the gated options the NPC qualifies for are the pick and the ungated ones
  only the fallback when it qualifies for none (inferred from how the data pairs them, not stated
  by it). An NPC whose outfit a mission picks lists each outfit at its full chance with the
  condition beside it (`if outfit picked by the mission (Outfits/S42/Work)`); a condition this
  version cannot read says `if condition not read`. What a loadout puts in an NPC's inventory
  is in its **Carried** slot (`can spawn carrying`): an elite door-keycard combatant carries
  the security pass of its level there. Combatants sit under the gang or company their
  record's name says instead of their faction. An NPC whose body cannot be looted (a
  Vanduul pilot) has no row. Missions can also change outfits. The worn gear comes from
  its own dataset, which **Read game data** adds: a build read before it says "not read yet"
  above the area list and offers **Read game data** again.
- **By item:** category (FPS weapons, FPS attachments, Armour & clothing, Consumables, Ship
  components, ...) -> what kind of thing (Rifles, Pistols, Magazines, Helmets, Jackets & coats,
  Power plants, ...) -> the items, searchable by name or class. Pick one to see every area it
  drops in, grouped by kind of place (Caves, Outposts, Stations, ...); the NPCs that carry it
  are a group of their own, **NPCs (body loot)**, so searching an item answers which NPC drops
  it, and the NPCs that can spawn wearing it another, **NPCs (worn gear)** (searching `Ace
  Interceptor` finds the flight suit the Ace pilot wears). With [Developer tools](#developer-tools) on,
  **Open in Explorer** opens its record. Items that share a name (seven `Standard Container`s)
  show their class name beside it, in the tree and in the drops.
- **Group by** beside the filter picks how the drops are grouped: for an area **Where in it**
  (the default) or **None** (one list, likeliest first); for an item **Place** (the default, the
  top level of the area tree), **Where in it** or **None**. The app remembers the choice per
  view. Each group is a header with its size and best odds, over all its drops; groups are
  ordered by best odds, then by name (a worn-gear row's slots by body order), and the rows inside
  are likeliest first. Only the first
  group (or the first few small ones) is open at first; opening another loads its rows. A group
  shows at most its 500 likeliest drops (`N more in ...; filter to narrow`), an ungrouped list
  the 2,000 likeliest.
- A name in the drops list jumps to the other view with that row picked, its branches opened,
  scrolled into view and focused (an item's other areas, an area's other items).
- **Filter** above the drops narrows them by item or area name, tree path, container, rarity or
  id, across every group and every drop, so the drops past a cap are reachable; the group
  headers then count the matches, and the groups with matches open.
- **Per box** is a rough estimate: the chance one spawned crate, rack or loose spot of that kind
  holds the item, assuming an even pick inside each loot pool (the game data does not say how
  the pick is weighted). The WHERE TO GET line, the Explorer Sources card and the MCP
  `where_found` tool use the same estimate. Loot tables no area places (corpses, events) are not
  listed, except the NPC tables above; test presets are left out.
- A loot entry that names its items by class (`ASD specimen vial`, `MedGel`, `Council scrip`)
  picks only those items, and they skip the spawn's pool filter and rarity choice, which only
  narrow the tag-picked entries: the game names the item outright there.
- **Per body** is the same estimate for an NPC, from one pick of its loot table: a slot's share
  of the table's weights, times its chance to exist where the table gives one, then an even
  pick inside the slot's pool. A slot the table always fills (the council scrip, a boss's scrip
  or keycard, the Ace pilot's scrip) counts as there whatever the weights, at its chance to
  exist (`Sniper (with council scrip)`: 50%); in a V3 table the other slots then share the
  picks among themselves (`Rock Cracker boss`: ammo about 91%, medpens 9%). The data gives no
  roll count for a body, so these odds may be a floor: a body that gets several items (a
  `Prisoner`, whose slots each hold at most one) can carry more than one slot's worth.
- **Chance** (worn gear) is the estimated chance an NPC of that type spawns wearing or
  wielding the item, with even picks between loadout options assumed (see above); the drop rows
  say `can spawn wearing`.
- Item names are the game's; an item whose game name is missing or a placeholder shows readable
  words from its class name.

The index is built once per game build and kept in memory while the app runs, so switching views
or screens does not rebuild it. The lists carry only each row's summary and tree path; the
drops load when you pick a row.

## Wikelo

**Wikelo** (Game data group) lists every trade Wikelo offers on the channel, grouped by what you get
(ships and vehicles, weapons, armour and suits, items, favours), in a list on the left (on a
narrower window, behind a **Trade** button at the top). Search finds a trade by its title, its
reward or anything it asks for (`tiburon`, `metamaterial`, `savrilium`); arrow keys move the
pick, Esc clears the search. Pick one to see:

- **You get:** the reward by its name in game ("Aegis Tiburon Wikelo War Special"), how often
  one player can do it, how many hand-ins are crafted, the total crafts and fabricator time,
  Wikelo's text, and chips for the reward, the blueprints it awards and its reputation. For a
  few older trades the files name no reward item; the reward is then read from the trade's
  name and the screen says so. When in the trade a blueprint is granted is not stated in the
  files, so the screen does not say.
- **Recipe** (left): one card per crafted hand-in, slot by slot (`SUBSTRATE`, `LATTICE`...),
  with the amounts for all of them (11 crafts of a material that takes 10 SCU of Savrilium is
  110 SCU) and the lowest quality a slot asks for. A slot with a choice (Elespo *or* Valakkar
  fangs) has a button per option: pick the one you will bring. A hand-in that is not crafted
  is a dashed "hand it in as is" line. **Collapse all / Expand all** folds the cards.
- **Everything you need** (right): the raw materials of the whole trade summed, your picks
  included, each with what it is for. Tick what you have gathered; the bar counts it, **Reset**
  clears it and **Copy list** copies what is left. Picks and ticks are kept per trade on this
  PC and dropped when a new build changes the recipe.

It reads the channel's cached game data; until a build is read the screen offers **Read game
data**. Trades marked unreleased or test in the files are left out. The trades come from two
places in the files: older ones from their own template, newer ones (5.0's Tiburon, Ironclad,
Pitbull) from Wikelo's contract list; both are listed alike.

## Timers

**Timers** (Game data group) counts down the executive hangars, countdowns you start by hand and
the vault door. Everything is worked out on this computer from its clock: nothing is sent or
fetched, no game data is read, and Live telemetry can stay off. What you set is kept in
`timers.json` beside `app.json` in the app's config folder. A file that cannot be read (damaged,
or a value out of range such as an offset past half a cycle) starts from the built-in timing with
nothing running, and the page says so; your next change keeps the old file aside.

- **Executive hangars:** open about 65 minutes, then closed about 120, over and over. The card
  says whether the doors are open and how long until they open or close, and shows the five
  lights: while open, one goes dark every 12 minutes; while closed, one turns green every 24.
  The timing is built into this version and the card says which game patch it was read on. A
  server restart can shift the cycle: when the doors open or close in the game, press **Just
  opened** or **Just closed**, or type an **Offset** in seconds (+ when the doors are ahead of
  the built-in timing; it replaces a Just opened or Just closed fix). The card then says it was corrected by hand and how long ago; **Built-in timing**
  goes back. A correction made against older built-in values is dropped when a new version
  brings new ones.
- **Countdowns:** the keycard printers (30 minutes) and the Carinite mine hole (2 hours), plus up
  to 20 of your own (1 to 600 minutes; **Add and start**). **Start** begins one, **Again**
  starts it over, **Stop** clears it. A finished one says **Ready** (or **Imploded** for the mine
  hole) until you stop or start it again. Only your own can be removed.
- **Vault door:** open for a minute, closed for twenty. Press **It opened just now** when you see
  it open; the card then counts each opening and closing. **Clear** stops it.
- **Alerts:** off until you turn them on, one switch per timer. The hangars warn before the doors
  open (5 minutes by default, up to 60) and before they close (5, up to 30: "leave now"), and say
  when they open and close; a countdown warns 3 minutes before it ends (when it is longer than
  that) and when it ends; the vault door says each time it opens. They play with Live telemetry
  and Notifications off, as a toast and a sound. **Sounds** picks each one's sound from the same
  choices as an alert rule (a tone, a spoken callout, your own sound or a pack's), and **Test**
  plays it. Volume, Mute and "critical only" follow **Settings > Add-ons > Live telemetry >
  Alerts and sounds**. The voice packs have no recorded lines for these yet, so a spoken callout
  uses this computer's voice. An alert more than a minute late (the PC slept, the app was closed)
  is not given.

Programs on this PC can read the timers from the telemetry bridge's `/api/timers`
([telemetry-bridge.md](telemetry-bridge.md)) while the bridge is on.

**On a screen of your own:** the Designer parts **Hangars and timers** and **Timers you started**
(group **Timers**) list them, the first to change first, in the words of this page with the time left
counting down. They work with Live telemetry off, on the cockpit, paired devices, over the game and in
a stream overlay. Pick how many rows at most; over the game a part with nothing to show draws nothing.
Your own countdowns show there as "Own countdown, 45 min", never with the name you typed.

## Live telemetry

**Experimental, off by default.** Star Citizen 5.0 can serve its own live data (your health,
oxygen, ship, fuel, shields, flight mode) to programs on the same computer, over a local
service on `127.0.0.1`. Live telemetry reads it while you play. It is offered only for a
channel whose build is 5.0 or newer: PTU today, LIVE by itself once LIVE reaches 5.0. Settings
lists every channel and why one is not offered (an older version, or no build manifest).

Nothing leaves the computer unless you share it: the app talks to `127.0.0.1` only, refuses
any other address, records nothing unless you turn on **Record sessions**, and sends nothing
anywhere ([privacy](privacy.md)) until you turn on a way of sharing (LAN view, the stream
overlay for OBS on this PC; the groups Live and Overlays & screens). The screen and its Settings section say it in one line:
"Live data comes from your own game on this PC, through the game's local telemetry API new in
5.0. Nothing leaves this PC." The Game.log panels and settings add the same for Game.log: "Read
from the game's own log file on this PC. Nothing leaves this PC." While LAN view is on, these
lines say instead that paired devices on your network can view the data (Events, Missions and
the shard history included), and nothing else leaves this PC; People are never sent to a
device, so their line stays "Nothing leaves this PC".

Live telemetry is also a row in **Settings > Add-ons > [Plugins](#plugins)**, with the same
switch; turning it off there pauses the bridge and removes the `USER.cfg` line, as here.

**Each part is its own choice, off by default**, and turning one on never turns on another:

| Choice (Settings > Add-ons > Plugins > Live telemetry) | What it adds |
|---|---|
| **Off** / **Metrics** / **Metrics + actions** | the screen itself; actions also press game inputs ([below](#live-telemetry)) |
| **Record sessions** | a file per stream, for replay |
| **Read Game.log events** | the Events panel and the shard you are on (memory only) |
| **People** (under it) | the People panel (handles in memory only) |
| **Shard history** (under it) | the Sessions panel: a saved history of the shards you join |
| **Missions** (under it) | the Missions panel (open contracts, cooldowns, farming, recent runs), the Session tab's This session and Server cards, and Mission stats; the ended contracts are saved to a mission history |
| **Notifications**: Off / In app / In app + sound | toasts, tones and spoken callouts |

The four after the mode sit under **More from Live telemetry** (Settings > Add-ons > Live telemetry >
Data and recording) once Metrics is on; **Notifications** has its own section, **Alerts and
sounds**. The ones you change while playing are on the Live telemetry page too, under
**Telemetry settings** ([below](#telemetry-settings-on-the-live-telemetry-page)).

**Turning it on** (Settings > Add-ons > Live telemetry > Connection):

1. Choose **Metrics** (or **Metrics + actions**) under **Live telemetry** for a 5.0 channel. The app adds two lines to that channel's
   `USER.cfg`, `server.game.telemetry.enabled = 1` and
   `server.game.telemetry.debug.displayinfo = 1` (the second adds your own fps, frame time,
   GPU time and shard to the game's frames), and keeps every other line as it is. If the file
   already has another value for the first line (`= 0`), it asks before replacing it; your line
   comes back when you choose **Off**. Your own value for the displayinfo line is never
   replaced. Choosing Off takes the lines out again (unless you changed them since), the same
   way the language line works. Only one channel carries the lines: picking another
   **Channel** moves them there and takes them out of the one before. USER.cfg is only changed
   when you change something here; the game reads it at start, so restart the game after a
   change. Turned on before the app wrote the displayinfo line? Settings shows it as
   **Not there** with **Add it**. The app never writes a passphrase line.
2. **That is all the game needs.** As the game's own setup notes say, the `USER.cfg` line
   switches its telemetry service on; the game then serves on `127.0.0.1:2942` by itself (or
   the next free port up to 2945). The Live telemetry page finds the port by itself: it reads
   the address the game writes near the top of the channel's `Game.log` at start (only that
   startup block of the current `Game.log`, see [privacy](privacy.md#live-telemetry-experimental-off-by-default)),
   else it tries the launcher port variable the game got, the port that worked last, the
   **Port** in Settings, 2942 to 2945 and, last, 50051 (the port earlier versions of this app
   told you to set). A port the game did not name itself (or named in a log left behind by a
   game that is not running now) must answer as the game's service before the passphrase goes
   there. Loopback only, always. When the game's log names one port and the **Port** you chose
   in Settings is another, the page asks: "Game is listening on port <log port> (from its
   log). Settings says <your port>." **Use <log port>** saves it in Settings and reconnects;
   **Keep <your port>** dials your port even while the log names that one (Settings then says
   "Kept over port <log port>"), and you are asked again only if the game moves to yet another
   port. Until you choose, the page dials the log's port so it still connects, and the
   Activity log notes the two ports once. The page asks only while the game is running: a
   `Game.log` left behind by a game you closed is not asked about, so **Use** never saves a port
   nobody listens on. A Settings port of 2942 to 2945 or 50051 is never asked about: 2942 is
   the game's default (earlier versions of the app saved it by themselves), 2942 to 2945 are
   the game's own ports, which the page tries anyway, and 50051 is the port earlier versions of
   this app told you to set. Typing a new port in Settings drops a Keep.
3. **Passphrase** (5.0.203 and newer): the game asks for one on every call. The page reads it
   from the channel's `USER.cfg` (`server.game.telemetry.passphrase`) and from the game
   profile the game saves (`user/client/0/Profiles/default/attributes.xml`), tries each (a
   second apart: the game refuses everything for a second after a wrong one), and reads both
   again after a refusal or a game restart. Once connected the page names the source that
   worked. When the game has not made a passphrase yet (first start), the page says so: open
   **Options > Comms** in the game, or wait. When the game refuses them all, the
   page says so (the game counts as running), names the sources it tried (never a value) and
   offers a password field: type the passphrase the game shows under **Options > Comms**. It
   stays in memory until the stream stops or you pick another channel, and is never logged or
   shown again. Restarting the game also saves it to the profile, which the page reads by
   itself. **Remember passphrase on this PC** (a switch under the field, and in Settings >
   Live telemetry > Connection; off by default) keeps a typed passphrase for the next time:
   in the system keyring, or, on a system without one, in a private file in the app's config
   folder (the page and Settings say which). It is kept only once the game has accepted it, so a
   mistyped passphrase is never saved. It is tried right after one typed this session.
   **Forget** under the field drops that channel's; **Forget** in Settings, or switching the
   option off, drops every one. If the keyring refuses to delete it, the app says where it is
   still kept. With the switch off the app never reads it again; with the switch still on it
   would be read again at the next start, so the message says so and **Forget** stays offered
   to try again (or switch the option off, or remove it in the keyring by hand). When the
   keyring will not take a new value but still holds an older one, the app says so and changes
   nothing, rather than saving a copy in the file that the older keyring entry would hide.
4. **Fix the port (optional, rarely needed)**: the game moves up to 2945 by itself when 2942
   is taken, and the page tries those too. Pin a port only when other programs hold 2942 to
   2945 all: Settings shows the steps for your system under **Fix the port** with **Copy
   steps**, with 2942 as the example; put a free port (for example 2950) in its place
   (`GRPC_CLIENT_SERVER_PORT=<port>` in the RSI Launcher's environment: Windows `setx`, then quit
   the launcher from the tray and start it again; Linux your `sc-launch.sh` or
   another Wine script, Lutris, or Steam launch options). The app never changes your
   environment or registry. It does show, on the Live telemetry page and in Settings, whether
   the variable is set: "Launcher port variable: not set (game default 2942)", "set to <n>
   (seen in the game's log)", or "set to <n> (in sc-launch.sh, takes effect at next game
   start)". Never set `GRPC_CLIENT_SERVER_EXTERNAL`: it opens the game's service to your whole
   network, guarded only by the passphrase (and by nothing before 5.0.203); the page warns
   when it sees it on.

While it waits, the page says which address it dials and where that came from. When the app
sees the game's process but nothing answers on the telemetry port, the **Game running** step
shows running and the page says the game's telemetry service does not answer. After the game
has run for a minute it also says what the current `Game.log` shows: when the game read the
`USER.cfg` line but wrote no service address, it has not started the service (yet): if that
stays after the main menu, another program may hold 2942 to 2945 (pin a free port), or try the
optional `GRPC_CLIENT_SERVER_ENABLED=1`, and restart the game; when the `USER.cfg` echo is
missing too, the game has not read the line (check it in Settings, restart the game).

Then the top bar shows two more tabs ([below](#the-sidebar)): **Live**, with **Live telemetry**
(experimental), **Missions & stats** and **Sharing**, and **Overlays & screens**, with the
**Designer**, the two overlays and **Cockpits**. Opening Live telemetry or Missions &
stats starts reading; leaving both stops (moving between the two keeps it running). A strip on
top of both shows the connection (Connecting, Connected, Game not running: it retries by
itself every few seconds), the channel, the frame number and **Start** / **Stop**, with the
privacy note under it (nothing leaves this PC, or where the data goes while LAN
view shares it). Under it the page's tabs, pinned while the page
scrolls (arrow keys move between them; each page remembers its last one). Live telemetry:

- **Now**: the replay bar, the Cockpit, Alerts and History;
- **Actions**: game actions.

Missions & stats:

- **Missions**: open contracts, cooldowns, recent runs, Farming now and a one-line server
  health badge;
- **Session**: this session, the server, the events timeline and People;
- **Stats**: play time (in the PU, Arena Commander, the main menu, launches, connections,
  the servers with most time), the ships and seats you used most, mission stats and shard
  history;
- **Recordings**: recordings, the raw frame, the game's local address and the schema line.

A tab shows a count or a dot for something new you have not looked at (new events, more open
contracts, cockpit warnings, recording). When a tab of the other page has a dot, that page's
name shows beside the tabs with the same dot (on Live telemetry: **Missions & stats** for new
Session events or more open contracts); it opens that page. A link to a tab of the other page (**Open cockpit**,
**Open Stats**) opens that page. If the app last showed one of the moved tabs on Live telemetry,
Missions & stats opens on it the first time. On every tab but Now a glance bar above it keeps the
ship (or *On foot*), the place (where there is room), speed, *Quantum* with the time to
arrival while traveling, hull, shields and health (quantum fuel and oxygen where there is
room), a **CrimeStat** chip from 1 up and the warning count in view, with **Open cockpit**.
In a seat that does not get the pilot's instruments it reads speed and quantum fuel as
*unknown*, as the cockpit does.
Each tab lists its own **Not active** rows. What the panels show:

- the **Cockpit**, always there. Before the first frame it says what it waits for, with
  three steps: the **USER.cfg line** (with **Open Settings** when it is missing, or while
  waiting for the game when only the optional displayinfo line is), **Game
  running** and **Spawned**. On foot it shows a warning band, health and oxygen large, heart
  rate, body temperature and gravity, and where you are (with Game.log events on). Away from
  the PU (the game closed, the main menu or a loading screen) it says so, for how long, the
  last session's play time and net when known, and four long-term numbers (time in the PU,
  sessions, contracts completed, most flown ship, *unknown* when not counted), with **Open
  Stats** (while the setup steps have something for you to do, such as a missing USER.cfg
  line or a build it cannot read, those stay instead); in an Arena Commander match it names
  the mode and map with this match's deaths and ships lost. On foot it also shows **Food**
  and **Drink** when the game sends them, and, with Game.log events on, **Injuries** (below). In a ship:
  - a header: the ship's name (its class with **Show internal names** on), your seat and operator mode
    (pilot, gunner, crew; guns, missiles...), the vehicle type and since when, and where you
    are from the frame's place (the system down to the station), with an **Armistice zone**
    badge and a **CrimeStat** badge from 1 up;
  - the warning band: the game's own lit lamps first, then low health, oxygen, hull or fuel,
    shields off or down, high G and *G-safe off* in the pilot seat (the worst first, *All
    clear.* when none);
  - the game's ten cockpit lamps (power, weapons, thrusters, shields, coolers, quantum drive,
    radar, proximity, hit, missile), each with its state in words (OK, OFF, CAUTION, WARNING,
    and *flashing*, drawn as a still striped band, never a blink), so colour is never the only
    signal. The missile lamp says its stage instead: **LOCK** (being locked), **LOCKED** (locked
    with a missile) and **INBOUND** (missile fired); those meanings are read from the order the
    lamp goes through in recorded fights, not confirmed by the game;
  - a quantum strip while the drive aligns, travels, cools down or spools: spool and
    calibration bars, and the destination, time to arrival and distance when the frame sends
    them. In NAV mode below the quantum floor (below), with a quantum drive, it opens with an
    amber **Too low: climb 1.4 km** and a **Climb** bar that fills as you climb, the spool and
    calibration bars beside it; spooling down there it reads **Blocked by atmosphere (est.)**
    where the body's air sets the floor, else **Too low for quantum (est.)**, instead of
    looking ready;
  - speed (with **LANDED** beside it on the ground, **GEAR DOWN** in flight with the gear
    down, **GEAR MOVING** while it moves), vertical speed, G with a G-load bar (0 to 10 G, a
    tick at the session's peak), **Peak G**, **Heading** (on this page also a heading tape),
    **Altitude** (*No ground below* in deep space), mode and gear. During a quantum jump the
    speed is the jump's own, in thousands of km/s (*212K km/s*; km/s or m/s while it is slow).
    The game's speed instrument keeps the last flight speed then, so the app works it out from
    how fast the remaining distance falls (over the last 2 seconds; distance over time to
    arrival until it has two readings) and marks it *est.*;
  - the **quantum floor** under **Altitude**, at a planet or moon whose game data this build
    has read (**Read game data**): the lowest altitude your quantum drive may engage at, the
    higher of the build's minimum altitude and where the body's air thins out to the pressure
    limit from the game data. In SCM a grey *QT min 3.2 km est.*; in NAV an amber *↑ 1.4 km
    to QT est.* below it and a green *QT clear est.* above it (made-up numbers). It is an **estimate**: the
    altitude where the air thins out is modelled from the game files and has never been
    checked in flight, the game measures altitude from a datum the model does not apply, and
    weather and terrain can move the real limit by a few km on some bodies. The line's tooltip
    says where the number comes from. Hidden on foot, in deep space, at a place that is not a
    planet or moon (gas giants and their stations included: the air model means nothing for a
    body without a surface), in another seat
    and while a jump aligns or travels. Before this build's game data is read, the Altitude
    tooltip says so and points to **Read game data**. With Notifications on,
    the **Quantum available** alert (info, a soft chime with In app + sound) sounds once when
    a ship with a quantum drive climbs past the floor in NAV (not on arriving at a body, nor on
    moving to another one); it waits until you drop 250 m or 15 % of the floor below it,
    whichever is deeper, and 5 minutes before it can sound again, and Mute and Critical only silence it as any other;
  - **Hull**, **Shields**, **Hydrogen** and **Quantum** large, each in its own colour, with a
    **LOW** tag and outline under its threshold; boost and each shield face (Front, Back,
    Left, Right; F1, F2... on a ship with another number of faces, whose order is not known; *Off* with the emitters off). A hit
    of 3 points or more on Hull or Shields shows the part just lost as a red segment on the bar
    that fades in half a second (a short glow round the bar, so a small hit shows too); the hull
    going under 25 % blinks its bar 3 times and keeps it red until it is back at 30 % (a hull
    hovering near 25 % blinks once, not again and again). Nothing flashes on the first frame, on another ship or seat,
    after a stale link or on a replay seek; with reduced motion only the colour changes;
  - on a cockpit screen, the shield ring (the panels **Shields** and **Shields large**, and the Designer's shield
    part) also says when a face that was hit starts to recharge: **8s** counts down, **19+** is at least that
    long (a face shot down to nothing: a hit on it cannot be seen, and starts the wait over), **~19** is an
    estimate because another shield than the ship's own seems to be fitted, and **...** waits for it to start.
    Every face has its own. The time comes from this build's game data for the shield the ship is
    sold with, and after your first recharge from what was measured, until you close the app; without either
    there is no number. After you fit another shield, the first recharge that does not match takes the number
    away and the second brings the new time. Shields switched off, power moved between the faces, another ship or seat and a
    gap in the stream clear it, and in doubt nothing shows. A ring too small for the numbers leaves
    them out; **Show when each face recharges** in the Designer switches them off;
  - the pilot's health and oxygen, food and drink, heart rate, body temperature and gravity;
  - the systems (lights, landing gear, landed, quantum spooled, boost engaged) as ON / OFF
    pills (the gear drawn with a dashed edge while it moves), with the **Decoys** and **Noise**
    counts, and an **Off:** line with the power switches the game reports off as chips (a ship
    without the part reads off too);
  - your guns by name, each **Ready**, **Not ready** or **Off**; guns of one name and state are
    one entry with their number ("2×"). As many as there is room for, then how many more. The
    game does not say why a gun is not ready: overheated, out of ammunition or another mode all
    read the same. The names come from this build's game data (**Read game data**), else from
    the game's own class name. A seat that reports no guns shows no list. The Combat and Gunner
    screens have the same list, and the Designer has it as **Guns by name**;
  - **Ship model**, closed by default (the app remembers whether you left it open): the ship
    you are in, in 3D, as the Explorer's Model tab draws it (geometry only), at its lightest
    detail. It needs [Developer tools](#developer-tools) and reads the model from the game files of the channel
    you stream from. Nothing loads while it is closed; closing it or changing ship frees the
    view, and stops an export it started. A model already in the asset cache at any detail
    the Explorer's Model tab offers shows at once (the lightest cached one); otherwise **Load
    model** exports the lightest detail once, in its own process under the memory limit. If
    the 3D view itself fails to load, **Try again** (or closing and opening the card) retries
    it. Drag to orbit, scroll to zoom. It
    turns slowly while you can see it (**Rotate** switches that off), and never with
    *reduce motion* set in your system. When the game does not name the ship's class, or the
    game files have no model for it, the card says so.
  When no new data came for 3 seconds (or the link to the game dropped), the figures and lamps
  go grey and the cockpit says *Link stale*: what you see are the last values. This holds
  whether or not the cockpit buttons are on.

  **Cockpit buttons** (on by default; the switch is under Cockpits > Display settings and covers
  this page; the keys of a cockpit on a display are its own): the cockpit's lamps, the Shields gauge and the pills
  press their game action directly, as the Actions tab does, with "Allow game actions" on:
  - the **SHLD** and **WPN** lamps switch shields and weapons power; **THR** and **PWR**
    switch thrusters and power; **QDRV** engages the quantum drive; **RADR** pings; **PROX**
    switches proximity assist. **COOL**, **HIT** and **MISL** have no action and stay plain
    (the same box and edge as the others, no badge). A lamp's word stays the lamp's reading; its corner badge says the
    switch: a power sign with **ON** or **OFF** where the game confirms it, the power sign
    alone where the game's state was never seen changing (PWR, PROX: the app never claims those
    on or off; the button's tooltip says *The game does not report this state*), or **–** when
    the game does not report it; **PING** on RADR (it has no on or off). A red **triangle** in place of the
    power sign means: hold 1 second to arm (PWR, THR while on, QDRV). On the Live telemetry
    page a line under the lamps says what the triangle means;
  - the **Shields** gauge (its badge says **TAP: ON** or **HOLD: OFF**), the **SHLD** lamp and
    the **G-SAFE** cell beside the flight figures: a tap switches it on, a 0.6 second hold
    switches it off (so a hand brushing the gauge never drops the shields). While it is on, a
    tap sends nothing and the control says **HOLD = OFF**. The warnings **Shields off · Turn
    on** and **G-safe off · Turn on** carry a **Turn on** button: a tap only;
  - **NAV** / **SCM** under Mode, the **Gear** cell and pill, the **Lights** pill, **Reset**
    beside Peak G, and **Weapons** in the **Off:** line (switches weapons power on);
  - **press and hold**: an action the game lets you hold (the radar ping) sends how long you
    held it, up to 10 seconds; a quick press is a tap. While you hold, the control shows its
    name and **HOLD 0.9 s** with a ring. Dangerous ones (switching power or thrusters off,
    engaging the quantum drive) arm instead of asking: hold 1 second until the control turns
    red and says **RELEASE TO SEND**, then let go to send; let go early and nothing is sent
    (the control says **HOLD 1 S**); armed, it waits 3 seconds and then lapses (**NOT SENT**).
    Holding Shields or G-safe for off says **RELEASE = OFF**. Switching power or thrusters
    **on** is a plain tap. What you pressed is what is sent: if the state changes while you
    hold, nothing is sent. Sliding your finger off, a scroll, **Escape** or another window
    taking focus cancels and sends nothing, however long you keep holding afterwards. With a
    keyboard, Space or Enter is the press; let go of it early on a dangerous control and its
    confirmation dialog opens instead (a way without holding). A click from assistive
    technology without a press before it is a tap, or the dangerous action's confirmation
    dialog;
  - while it waits for the answer the control has a dashed edge (*Sending…*, *Waiting…*), then
    the answer shows for 1.5 seconds (*SENT*, *TOO SOON*, *No change*...). *No change* is said
    only for a switch whose state the game confirms (never for Reset or the unconfirmed ones);
  - when none can press, one line says why (*Replay*, *No data*, *Link stale*, *Away*, or
    *Buttons off: choose "Metrics + actions" in Settings > Add-ons > Live telemetry*) and every control
    has a dashed edge; one that cannot press on its own says it on itself (*Not available
    now*). If the app cannot read the game's control states, nothing presses (*No data*)
    until it can again.
  With the switch off the cockpit looks as before, without buttons.

  In a seat that does not get the pilot's instruments (a gunner or crew seat that reads 0
  for both fuels), the fuels read *unknown*, and so do speed, heading, vertical speed and G
  while they read 0, rather than empty or standing still; no fuel warning is raised there,
- **Alerts** (with **Holding now**: the rules whose condition holds in the latest frame,
  fired or not) and **Actions** (both below),
- **History**: small line graphs over the last 1, 5 or 10 minutes in three groups of four,
  picked with a **Flight** / **Ship** / **Pilot** switch: speed, vertical speed, G and boost;
  hull, shields, hydrogen and quantum fuel; health, oxygen, heart rate and body temperature.
  Until you pick one it follows your seat (pilot: Flight, another seat: Ship, on foot:
  Pilot). One sample a second, kept in memory while the app runs; a gap in the data breaks
  the line,
- the Session tab's **This session**, **Server**, **Events** and **People**, then
  **Sessions**, from Game.log (below),
- **Recordings** (below) and **Raw frame**: everything the game sent, as JSON, once a second
  while it is open, with Pause and Copy JSON,
- **Not active**: one short row for each of these panels that has nothing to show yet (its
  switch is off, or no frame came), with a **Settings** button where a switch turns it on,
- the game's local address (and *synthetic frames (mock)* with the test backend).

Side by side pairs stack when the screen is narrow.

The screen updates at most 10 times a second; the graphs once a second. The first time a build is read, the app reads
the layout of the game's service from that channel's `Bin64/StarCitizen.exe` (a few seconds)
and keeps it in the cache folder (Settings > Storage and help, *Live telemetry schemas*); nothing of
the game is shipped with the app.

**This PC** (Session tab, Server card; with Game.log events or Missions off, one line on the
Now tab instead): with the displayinfo line in `USER.cfg` and the game restarted, your own fps,
frame time and GPU time, and the shard when Game.log events are off.
These values are not yet confirmed against a real game frame; each shows only when the game
sends it. When frames come without them, the card says whether the game still needs a restart
or the line is missing.

**Game actions**: the Live telemetry choice is **Off**, **Metrics** (read only) or **Metrics + actions**. Metrics + actions adds a third line,
`server.game.telemetry.trigger.actions.enabled = 1`, and lets the Actions panel press inputs
in the game for you: only the ones the game itself lists as triggerable (lights, landing
gear, shield power, ping...), with **Hold** for the holdable ones. A press is sent at
once; self destruct, eject, emergency exit and power off ask every time. The game reads
that line only when it starts: if it was running when you chose Metrics + actions, restart it,
or the buttons do nothing and the lists stay empty. The app
also refuses a second press of the same action within a second. With **Metrics** only, the list is
shown but every button is disabled, and that line is taken out of every channel's
`USER.cfg`.

Each button shows the action's state from the live data, as **Group · STATE** (**Lights · ON**,
**Gear · UP**) where the game confirms it; amber marks a state you usually do not want. A
switch whose state the game does not report (doors, door locks...) shows what the button does
(**Open doors**, **Close doors**, **Doors open / close**), never a guessed state, outline or
"on"; its tooltip says *The game does not report this state*. Where the group's name alone would
not say what a press does, the action is the large line and the state the small one under it
(**Lights off**, *now ON*). Modes that are one choice of several (NAV and SCM; Flight, Scan, Mining, Salvage...) sit
side by side, the active one outlined; one of them alone names what it sets (**Set SCM** over
**Mode · NAV**). A tap goes **pending** at once (outlined, *Sending…*, then *Waiting…* once the
game took it);
once the app has seen both states of that button this session it shows the expected one in
italics until the game confirms. The game's answer shows for a moment (**SENT**, **TOO SOON**,
**REFUSED**, **NO ANSWER**...). If the game answered OK but the state does not change within
2.5 s, a button whose state is known to follow shows **No change** and its real state; for
the others the app makes no claim. Buttons for the radar ping, quantum spool and other
read-outs never guess a state. A button that cannot be pressed now stays visible, with a
dashed outline and the reason as text (*Game actions off*, *Game not running*, *On the PC
only*, *Not available now*; the Actions tab says game actions are off once, at its top). No
global shortcuts press actions: arrow keys move along the quick bar, and Enter or Space presses
the focused button, once (holding the key does not repeat it).

**Quick bar**: a row of buttons under the Live telemetry tabs and on a paired phone or tablet (one row; two on a tall upright screen; it
scrolls sideways). It shows the set for what you are doing (**Default**, or the set for on
foot, flight, combat, ground, mining or salvage: it changes once the bar has been left alone
for 10 s, counted again from every touch, so it never changes under your finger). The bar is
hidden on a phone's Actions page, which has every button already. **Edit bar** opens a sheet: pick a set, then Move up, Move down, Remove,
**Add action** (search, grouped Flight / Combat / Ship / All; up to 16), **Copy from default**
and **Reset to built-in** (both with **Undo** while the sheet is open). With the keyboard, focus
stays on the row you move, and after a Remove goes to the next row. Bars are saved on each screen separately (this PC's main window,
each phone) and never leave that device. No built-in set holds a dangerous action;
one you add still asks first on the PC and stays greyed on a phone. While game actions are off
the bar says so instead of showing buttons (on a phone in two words, *Game
actions off*; the Actions page says how to turn them on).

**Record sessions and replay**: a switch of its own under Settings > Add-ons > Live telemetry > Data and
recording, off by default (choosing Metrics never turns it on). While it is on, each stream
is saved from its first frame, 4 frames a second, to a file in the app's data folder
(`telemetry/recordings/`, *Live telemetry recordings* in Settings > Storage and help): at most 20
files and 256 MB in all, 64 MB each, the oldest go first. The **Recordings** panel lists
them; **Replay** plays one into the same screen instead of the game (a *Replay* badge, Play
and Pause, a position slider, speed 0.25x to 16x, **Back to live**). Gaps longer than 5
seconds in a recording are shortened while it plays. The file being written and the one
playing cannot be deleted. The files use sc-telemetry's `--record` format, so either tool can
replay the other's.

**Notifications (alerts)**: a separate choice under Live telemetry, **Off** by default:
**Off**, **In app** (a toast and the screen's **Alerts** panel, silent) or **In app + sound**
(also a sound, chosen under **Sounds**). Choosing Metrics never turns them on. Alerts are
checked only while Live telemetry is open and reading.

With **Off** nobody is told: no toast, no sound, nothing in the Alerts panel, on a stream
overlay, over the bridge or on a device's lights. Only your own screens (Cockpit), also on
a phone you allowed to show them, still light up while a warning holds. A rule you switch off under **Rules**
reads *Alert switched off* there, and a warning line then says *Some alerts are off* in place of
*All clear* when it was one of the most serious.

A warning line (the **Warning line** row and the **Alerts** panels) names the worst alert going on
and what to do about it: *Pull up*, *Boost low: ease off*, *Too fast for the gear: gear up*,
*No air here: helmet on*. Critical alerts come before warnings, the ship before the body. An alert
without words of its own (a Game.log event) reads *Critical alert* or *Warning*. The **Jump**
panel says the next step the same way: *Spooling*, *Align to your target*, *Too low: climb* (under
the quantum floor while you spool or are in quantum mode, ahead of everything else), and *Jump
ready* once spool and calibration are both full, with or without the `qt_available` alert; a drive
that is off reads *Drive off*, with its own **Off** phase.

**Sounds** (with In app + sound; [spec](plans/specs/alert-sounds.md)). To hear them on a paired
phone or tablet only, choose them here, then set Notifications to **In app** and turn on
**Sound on this device** there:

- **What plays.** Each severity (Info, Warning, Critical) has a sound: *Silent*, one of ten
  tones the app makes itself, *Spoken callout*, a tone then the callout, or one of **your
  sounds**. A rule can have its own (its **Sound** under **Rules**); **Default** on the rule
  goes back to the severity's. **Test** plays exactly what the alert would. Before this
  change, the same alerts made the same sounds: an old **Spoken callouts** switch became *tone
  then spoken* on each severity.
- **Callout voice**: who speaks the alerts set to *Spoken callout* or a tone then the callout.
  **This computer's voice** (the default) uses your system's own speech voices only (the part
  says so when it finds none); the voice packs, which you pick yourself, are recorded lines
  that come with the app, grouped as **Normal male**, **Normal female**, **Funny** and
  **Rude**: *Vincent* (male), *Jessica* and *Sedona* (female), *The Butler*, *Narrator*,
  *Panicky Gremlin*, *Pirate Captain*, *Santa* and *Surfer Dude* (funny) and *Angry Al*
  (rude). A pack in
  **Rude** uses strong language: it says *explicit language* in the list, and the app never
  picks one for you. Every pack except Sedona has a line for every alert that speaks (low
  boost and hydrogen say so without the number); Sedona has lines for some alerts only
  (missile lock and inbound, hull, shields, health, oxygen, fuel, hits, proximity and quantum
  arrival). An alert a pack has no line for is spoken by this computer's voice. **Test** plays a line the chosen voice really has. The lines play at the
  **Spoken callouts** volume, are files inside the app (nothing is downloaded) and also play
  on a paired LAN view device with its sound on. The voice is also on the Live telemetry
  page's quick settings. Lines generated with ElevenLabs voices (credits under About).
- **A voice for one alert.** A rule's **Sound** under **Rules** also lists **Recorded voice**:
  every voice pack that has a line for that alert, grouped as in the Callout voice list, with
  *explicit language* marked. Pick *Santa*, for example, and that alert plays Santa's line
  whatever the Callout voice is. The same list has each pack after a tone (for example
  *Warning + Santa*); the tone is the one the alert plays now. A pack that has no line for an
  alert is not offered for it. If a saved pack is no longer in the app, the alert plays its
  default instead.
- **No silent alert.** When an alert should speak, the voice has no line for it and this
  computer has no speech voice, it plays its severity's tone instead of nothing. The Sounds part
  then says how many alerts this affects, for example *Sedona has no line for 34 alerts and
  this computer has no speech voice: those play a tone instead.* Pick a fuller pack, or a pack
  for those alerts under Rules, to hear words.
- **Volume on this PC**: Volume, then Tones and own sounds and Spoken callouts as a share of it.
  **Mute** (also a **Mute sounds** / **Unmute sounds** button on the Live telemetry page and
  the display window's bar; either one mutes both windows at once) and **Critical alerts
  only** silence sound only; toasts and the Alerts panel still show. One alert plays at a
  time, for as long as it really lasts; a critical one cuts in, *Missile inbound* cuts off
  anything, and Mute stops at once
  whatever is playing or about to be spoken.
- **Your sounds**: **Add a sound file…** takes a WAV, Ogg or MP3 of up to 2 MB and 10 seconds
  (32 at most; when full, the part says so). The app copies it into its own data folder
  (Storage lists it as *Live telemetry alert sounds*) and plays only that copy, so moving the
  original changes nothing. A sound never plays longer than 10 seconds, whatever its file
  says. Rename or
  delete them there; alerts that used a deleted sound go back to their default. A sound that
  cannot play plays its severity's tone instead, with a note. On Linux, WAV, Ogg and MP3 need
  GStreamer's plugins ([linux](linux.md)).
- **Game.log events**: with Read Game.log events on, events no rule watches and your own [log
  watches](#game-log-watches) (game started,
  back at the menu, loading screen closed, disconnected, ships nearby, quantum route set,
  vehicle released or destroyed, spawned, respawned) can each have a sound. All are silent
  until you pick one, play at most once a second per kind, and never for lines from before
  the stream started or lines without a time.
- **Play sounds in the display**: while a display is open, it plays the
  sounds and the main window stays silent; closed, the main window plays them. Never both.
  Toasts stay in the main window. If the display's sound has not started (it was opened with
  the game and never tapped, or the system paused it), the main window plays the sounds until
  it has, and the display's bar shows **Tap to turn on sound** in place of Mute.

All of these are saved in `config.toml` (`[experimental]`, `telemetry_sound_*`; a value at
its default is not written). The rules (after sc-telemetry): boost low and
empty, hydrogen low and critical (only with engines on), quantum fuel low, shields low, a
shield face down (a face you tuned away does not count), shield emitters lost, hull at 50 % and
25 %, the missile stages (lock warning, missile locked, missile inbound; see
[telemetry-alerts](telemetry-alerts.md)), hit and proximity warnings, oxygen and health low, radiation, unbreathable air
on foot, gear down at speed, and high G with G-safe off. Each fires once when its condition
starts, never on what already holds when the stream starts or a ship appears, then waits out
its cooldown, and arms again only past its re-arm point (boost low fires at 25 % and again only
after going back above 35 %). Under **Rules** you can switch each one off, change a threshold
rule's threshold (the re-arm point moves with it) and any cooldown, test one with **Test**, or
go back with **Default**. The changes are saved in `config.toml`.

**Game.log events** (a switch of its own under Live telemetry, off by default): **Read
Game.log events** adds an **Events** panel fed by the channel's own `Game.log`, which tells
things the live service does not. It works even when the service is not reachable (no
environment variables set, no schema), as long as the screen is open:

- where you are: star system, the start of your last quantum route (planet, moon, station),
  armistice, monitored space and jurisdiction notices, and the ATC you last called (for
  example *near <place> (ATC, from Game.log)*). The ATC name is read from the game's own
  name for that ATC, so it can be rough; it is a hint only: the cockpit shows it when the
  live frame gives no place, the Events panel's **Where** always lists it, and it never
  replaces the frame's place. It ends when you pick a quantum route or arrive, respawn,
  leave an armistice zone, change shard, or 30 minutes after the call. An ATC with no name in the log, and the
  system-wide one, say nothing;
- the shard and region, the build, the login queue, the backend link and disconnects;
- quantum travel: the destination you picked, the fuel estimate, your arrival;
- ships streamed in near you (class names only: parked and AI ships count too, and there is
  no owner or distance);
- vehicles disabled or destroyed nearby, leaving the pilot seat;
- corpse item lists near you, spawns and respawns. A corpse list followed within a minute by
  your own respawn counts as your death (the log names no owner, so a corpse of someone you
  killed shows as a corpse only);
- refinery work ready to collect: the game's notice names the station, never the order, so
  the app cannot say which order finished. Nothing is logged when you place an order, so
  there is no countdown, and the game often shows the notice only when you log in. With
  Notifications on, the **refinery_done** rule toasts it (on by default). For a countdown, type
  your orders into **Refinery orders** on the Mining tab: the notice marks that station's
  orders READY there;
- injuries: the game's HUD notice ("Severe Injury Detected - Torso - Tier 1 Treatment
  Required") names the body part, how bad it is and the treatment tier. The cockpit (on foot)
  and the **Vitals** panel show one line per body part, worst first, with the severity as a
  word as well as a colour, and when it was last reported. A new notice for the same part
  replaces it. The line goes when you respawn or die, at the main menu, when the game closes, when
  a med bed's surgery line names the part (older builds only), and 30 minutes after the
  part's last notice: the game logs nothing when a med pen or, in current builds, a med bed
  treats you, so the line can stay after you are healed. Not every game build writes the notice:
  no line does not mean you are unhurt. With Notifications on, **injury_severe** (critical) and
  **injury_moderate** (warning) toast and speak ("Severe injury, torso"); **injury_minor** is
  off by default. Phones and tablets in LAN view can show it like the vitals; your team never gets it.

These are the game's unofficial debug lines: a patch can change or drop them. The app reads
only what the game added since the last read, twice a second, and keeps the newest 200 events.

**Sessions** (with **Shard history**, a switch of its own under Read Game.log events, off by
default): a history of the shards you joined, one row per
stint from the join to when you left: the channel, the shard (`USE1B · 020`) and region,
when you joined, how long you stayed, the star systems you went to, and why it ended: **Left**
(back at the menu, or joined another shard), **Shard change** (the game moved you), **Quit**
(you disconnected), **Dropped** (kicked for being idle, timed out, the server went: marked
with a warning sign) or **Log ended** (the game closed while on the shard). *Same shard as
before* marks a rejoin of the shard your previous session on that channel was on. The stint
you are on now is shown on top (after a disconnect, with how it ended, until the next line of
the log). Filter by channel and region; **Clear** forgets the whole history for good, and empties the
**Play time** and **Ships** totals with it (the button asks *Clear history and totals?*): a
session that started before the Clear never comes back, even when the same logs are read
again. A row is saved when the stint ends; when the screen opens, the app also reads the
newest 40 older logs in the channel's `logbackups` folder (once each, a few MB at a time, at
most 128 MB of each; one that cannot be read right then is tried again the next time) so the
history starts with your past sessions. With Shard history off nothing is saved and no older
log is opened. It is one small file in the app's data folder
(`telemetry/sessions/history.json`, *Live telemetry session history* in Settings > Storage and help,
which can clear it too): 2000 rows and 2 MB at most, the oldest go first. It holds no server
address, port, session id or player name.

**People** (under it, off by default) adds a **People** panel: the player handles Game.log
names, by how they relate to you: **Crew** (ship voice channels), **Party** (party notices),
**Party?** (quantum calibration notices, usually a party member) and **Nearby** (players named
in ship kills around you). You are shown once as *You*. **Clear** forgets everyone listed. The
handles stay in memory for the current Game.log only; nothing is looked up online
([privacy](privacy.md#live-telemetry-experimental-off-by-default)).

**Missions** (under it, off by default) follows the contracts Game.log names: the ones open
now, the ones you completed, failed, abandoned or that were withdrawn or ran out, and which
were shared by someone else. Leaving the server (main menu, disconnect, an Arena Commander
match) drops the open ones; a seamless shard move keeps them. The **Missions** panel shows
them ([below](#the-missions-panel)). Game
data has no contract time limits yet, so an open contract is dropped only by Game.log, by
leaving the server or after 12 hours. Each contract that ends is saved as one row in a small
file in the app's data folder (`telemetry/missions/runs.json`, *Live telemetry mission
history* in Settings > Storage and help): its contract name and type, times and result, 2000 rows and
1 MB at most, the oldest go first. The same contract read again stays one row. **Clear
mission history** in Settings > Storage and help empties it for good: a contract that ended before
the Clear never comes back, even when the same Game.log is read again. It holds no mission
id, title, giver, shard or money: a contract's title is kept as the game wrote it and can name
a player (a bounty target), so titles stay in memory for the panel only, and the history
shows the in-game title from game data instead
([privacy](privacy.md#live-telemetry-experimental-off-by-default)). When Game.log has been
quiet for 5 minutes and no live frame comes, the game counts as closed (a crash leaves no
leave line): the open contracts go.

With Missions on, the app also works out when each contract you finished comes back on the
board, from your own last run of it (a contract someone else shared with you gives you no
wait; one that runs again, or a once-only contract you completed, is not listed), in the
Missions panel's **Cooldowns**. Where the time comes from:

| Basis | Meaning |
|---|---|
| game data | the contract's personal cooldown plus its respawn time, from the channel's game data |
| config | the app's own list (two contracts), or your own entries in `config.toml` |
| observed | no time known, but you ran it at least three times: the shortest gap you had |
| none | nothing known: no time is shown |

Each wait has two times: the *latest* is the firm one, the *earliest* only an estimate (the
game rolls the wait inside a range, and it is not settled whether it can be shorter than the
base time). Game data has no cooldown for abandoned contracts yet, so after an abandon the
time is *observed* or *none*. To add or correct a contract, give minutes in `config.toml`
(the name is the contract's debug name, without its trailing number):

```toml
[mission_cooldowns]
Some_Contract_Name = { cooldown_min = 30, latest_min = 45 }
```

`cooldown_min` is the earliest, `latest_min` (optional) the latest. Your entries win over the
game data and the app's list. Nothing about the times is saved or sent anywhere.

The open contracts also carry two things worked out on each look, never saved:

- **Tracked contract.** While live telemetry streams, the contract you track in the game is
  marked, with the game's own objective, objective count and end time. The game sometimes
  says only that something is tracked, not what: then no contract is marked and it reads *not
  known*, rather than a guess. It is found by its title; when only the game's contract id
  matches, the mark says that match is not verified yet. A tracked contract that Game.log has
  not named is shown on its own row.
- **Details and rewards.** From the channel's game data (once Apply or Preview changes has read it):
  the personal cooldown and respawn time, the CrimeStat range that may take it, the standing it
  asks for, the reputation it changes with each faction (guild first, a rival's loss last, as in
  the mission text; a faction's affinity, `+50 Company affinity`, after its standing), once-only, systems, and the blueprints it can award with
  how many of them your character owns (as Apply counts them for `[Owned]`). Game data has no
  contract time limits yet, so only the tracked contract has an end time.
- **Place.** When the current step, else the title, names a place of the star map, the row shows
  its name with an **Open on map** button: it opens that place on the
  [StarOrg Lab](https://lab.starorg.tools) map in your browser. Up to three places, in the order of
  the text. Without a place, a contract that game data has in one star system only gets **Open
  Stanton map** (or its own system). The app never guesses: a name several places share, a name that
  is also an everyday word, and a site the game makes up for the contract get no button. LIVE and PTU
  only, the versions the Lab has. It needs the star map from **Read game data**: read it once more
  after updating to 2.1. A paired phone or tablet does not get the places.

**Earnings.** While live telemetry streams with Missions on, the app also follows how your
wallet changes during the current server connection: how much came in, how much went out, and
the difference over time. A rise from 5 seconds before to 2 minutes after one of your own
completed contracts ended counts as that contract's payout (the most recent such contract,
each one once; a contract someone else shared with you is never paid this way). The sums are
marked *partial* when the app started watching after the connection began. A payout is an
estimate: a sale or refund in that window counts too, so the panel says *about*. Only the
changes are used: your balance itself is never shown, saved or sent anywhere, and the changes
and payouts are kept in memory only, never saved (they go when the app closes or Missions is
turned off)
([privacy](privacy.md#live-telemetry-experimental-off-by-default)).

### The Missions panel

With Read Game.log events and Missions on, the Live telemetry page has a **Missions** card:

- **Server:** one line with the health badge (below) and its first reason, and a **Session
  and server** button that opens the Session tab.
- **Open contracts:** title, type, giver, since when, objectives, the tracked mark, its place with
  **Open on map**, and the
  details (cooldown, how long until the board offers it again, the star systems, how many
  item rewards) and blueprint rewards from game data. Game data has no time limits, so only the
  tracked contract shows an end time.
- **Cooldowns:** each contract you finished, with *Maybe in ... (estimate)* for the earliest
  and *back ... at the latest* for the firm time, then *Back on the board* once the latest has
  passed, and the basis (game data, your config, observed, none).
- **Recent runs:** the last ten contracts that ended, their time taken and payout (*about*:
  an estimate).
- **Farming now** (first on the right, only when there is one): the contracts you run again
  and again, completed at least twice in the current farm session (your runs, back while the
  gap between one run's end and the next accept is at most 30 minutes) and open again or on
  cooldown; at most four. A line on top gives the session's runs, what it earned and the rate
  per hour (from 15 minutes of session); *includes estimates* when a run without a measured
  payout counts at the contract's typical payout, *partial* when some are not known. Each row
  gives its runs, the typical payout (and from how many payouts seen), *running since* while
  it is open, and its last 5 runs.

Each cooldown, in Cooldowns and Farming now, carries its stage: *May be up* once the earliest
time has passed (an estimate, so it may not be on the board yet) and *Up* once the latest has,
with a window bar from the last end to the latest time and a tick at the earliest, and the
same in words (*back between 14:05 and 14:20*). With Notifications on, a farmed contract that
is certainly back (past its latest time, or past its earliest when no latest is known) raises
the *Contract is back* alert once; you can switch that rule off under Alerts.

While you are off a Persistent Universe server, or joined and have not accepted or ended a
contract on this visit, the cooldowns and the farm hide behind one line (old timers are
rarely what you want right after joining), with a **Show them** button that holds for the
visit; nothing is announced then.

It is read every 2 seconds while it is on screen and the window is shown.

### The Session tab

With Read Game.log events and Missions on, the **Session** tab (it was called Events) has two
cards above the events:

- **This session:** played, net, earned, spent, per hour (from 15 minutes of play), missions
  done of accepted, from contracts (an estimate), shards, dropped connections, deaths,
  blueprints (with the last 3 names), your own ships lost and disabled, and a line of the net
  over time. A value the app does not have reads *unknown*, never 0; *partial* when the stream
  started late. In an Arena Commander match it shows the mode, the map, deaths and ships lost
  (the log has no score, kills or wave for you). The balance is never shown.
- **Server:** where you are, the health badge: **Server OK**, **Server degraded**, **Server
  bad** or **Not on a PU server** (and nothing dropped), with a score from 0 to 100 and up to
  three reasons. It is worked out from Game.log: the share of inventory requests that failed
  in the last 5 minutes (once there are at least 8), connections dropped in the last hour
  (more when one is in the last 10 minutes), and the backend hub link being down; with the
  live stream on, also the game's debug ping, packet loss and server fps when a frame carried
  them in the last 30 seconds (shown under *From the game's debug values, not yet confirmed*:
  no real frame has had them yet). It describes now and predicts nothing. Then how long you
  have been on this shard, which visit it is and when you were last here (with Shard history
  on), *Same server as ...* or *Replaced since your last visit* when the log named the server
  node both times (not yet confirmed on 5.0 builds, so often nothing is said), the last
  disconnect (dropped or your own exit, reason, code, how long you had been connected, when),
  the last place a location inventory was opened, the jurisdiction when the live frame gives no
  place, inventory requests, ships destroyed nearby, and this session's counts.

The **Events** card's timeline then has two views: **Highlights** (joins, shard moves,
contracts accepted and ended, income and spend, disconnects, blueprints, deaths, ships, Arena
Commander matches, refinery orders ready; up to 60, newest first) and **All log events** (the quantum route shows how
old it is). With Missions off only the events show, with Missions in the *Not active* list.

**Older logs.** With Missions on, the app also reads the channel's older logs in
`logbackups` (the newest 40, one at a time, at most 128 MB of each) into the mission history,
once each: the panel says how many are left. A log read is noted by its name and size only.
**Clear mission history** holds for them too: no contract that ended before the Clear comes
back from an older log.

**Mission stats** (beside Sessions while Missions is on, or while the history has rows) is
worked out in the window from the two history files on this computer, no database: time on
shards, stays and shards, connections dropped (and per 10 hours played), contracts and how
many completed, the longest and median stay, the last 14 days (play time and runs per local
day), your contracts (runs, completed, failed, abandoned, median time), regions, and how stays
ended. Arena Commander matches and seat time are not counted yet.

**Stream Deck.** With the telemetry bridge on, `/api/missions` serves the server health only
(level and score, for the OpenDeck server key); nothing else of the missions
([bridge](telemetry-bridge.md)).

### Find anything with Ctrl+K

Ctrl+K opens one search box over the whole app. Type a screen or a command, or two characters or
more of a name; the results come in groups, a few of each, with the number found:

| Group | Opens |
|---|---|
| Ships | Ships, *All ships of this build*, with that ship marked |
| Missions | the mission in the Blueprints Plan view when it awards blueprints, else its text in Strings |
| Blueprints | Blueprints, with that one open |
| Items in shops | Shops, with that item's comparison open |
| Items in loot | Loot, with that item's drops |
| Settings | the setting |
| Game records | the Explorer (items by name or class, only while the Developer tools are on; *Find record* searches every record) |

Up, Down, Page Up and Page Down move, Enter opens, Esc closes. It searches the selected channel
and only what the app has read already: typing never reads the game files. When something was not
read yet, a row at the end says so and does it for you (*Read game data*, or the setting for shop
prices).

### The sidebar

The bar across the top holds one tab per section, by what you are there to do, and the search
(**Search or jump to…**, Ctrl+K). **Home** is the first tab.

- **Game text**: Enhancements, Strings, Patches, Backups
- **My stuff**: Ships, Blueprints, and [Trade log](#trade-log-experimental) while its plugin is on
- **Game data**: Shops, Commodities, Mining, Loot, Wikelo, Timers, and Navigation while its plugin
  is on
- **Live**: Live telemetry, Missions & stats, and **Sharing** with Programs on this PC
  and Phone or tablet under it
- **Overlays & screens**: Designer, Game overlay, Stream overlay, Cockpits
- **Devices**: **Lights**, only while the **Virpil LEDs** plugin is on ([Devices](#devices-experimental)),
  and **Joysticks**, only while the **Joystick slots** plugin is on
  ([Joysticks](#joysticks-experimental)). Without either there is no such tab
- **Dev**: Explorer, Datasets, Diff and Files, only with [Developer tools](#developer-tools) on
- **App**: Activity, Settings

A tab opens the page of its section you had open last while the app runs, else its first page.
In a narrow window the tabs scroll sideways, and a fade at the edge says more are there.

The sidebar on the left lists the pages of the open section only; the tab above says which
section it is, so the list has no heading. A section with one page (Home) has no sidebar. Click a
name to open its page. The arrow beside Sharing opens or closes what is under it, without leaving
the page you are on; what you opened is kept for the next start, and going to a page opens the
branch it is in, or its own.

What is off is not in the list: a way of sharing shows there once it is on. The two overlays are the
exception. While Live telemetry is on, **Game overlay** and **Stream overlay** are always there,
dimmed and with the word **off** while they are off, and a click opens the page that turns them on.
**Sharing** lists the ways to share with a way to each, and Ctrl+K finds every page.

With the keyboard: Up and Down move over the pages in the sidebar (from the last back to the
first), Home and End go to the first and last, Right opens Sharing or steps into it, Left closes it
or steps back up. Collapsed to icons, every page of the section shows; Sharing opens the pages
under it as a menu when you click it, and an overlay that is off has a line through its icon.
Ctrl+K finds each page with its place in the name where that helps, as **Go to Sharing: Phone
or tablet** or **Go to Devices: Lights**.

Drag the sidebar's right edge to make it wider or narrower (or focus the edge with Tab and use Left
and Right, Home and End); double-click the edge for the default width, and the width is kept for the
next start. The cog at the bottom of the sidebar, beside the app's name, opens **Settings**.

**While Live telemetry is off**, Live and Overlays & screens have no tab, and Devices does not list
Lights (Joysticks does not need it). Turn it on under Settings > Add-ons > **Plugins**. Ctrl+K still finds **Live
telemetry**: its page says so in one line, with a button to where you turn it on, and one to the
Designer, which works without it. An old link or shortcut to one of the other pages shows the same
line. A page you are on stays in the sidebar until you leave it. Nothing else in the app
mentions what is off ([Plugins](#plugins)).

What the pages of Live and Overlays & screens hold:

- **Live telemetry**: the Now and Actions tabs ([above](#live-telemetry)).
- **Missions & stats**: the Missions, Session, Stats and Recordings tabs, with the same strip
  on top. The same panels as before, now on their own page.
- **Sharing**: the ways the live data leaves this window, one short row each: whether it is on,
  off or needs attention, what it does, and **Open** for its own page. **Programs on this PC** is
  the telemetry bridge ([below](#telemetry-bridge)), and **Phone or tablet** LAN view, with
  pairing and its QR code ([below](#lan-view-phone-or-tablet)). **Stream overlay**, for OBS on this
  PC ([below](#stream-overlay-obs)), has a page of its own, under Overlays & screens. Each is off until you turn it on. While it is
  off its page is short: the bridge is a plugin, so one line links to the switch in
  Settings; LAN view and the overlay have their switch there.
  **Pair a device** (on Phone or tablet and in the Live telemetry strip) opens a
  side drawer with the QR code, the code to type, the time left and the device's 4-digit check
  to accept; with LAN view off it offers **Turn on LAN view** first. While LAN view is on, the
  privacy lines say paired devices on your network can view the live data.
  - **New code** (in the drawer and on the LAN view card) replaces the open code with a fresh
    one in one step: a new QR code and code to type, and the 2-minute countdown from the start.
    The old code stops working at once; a device that still shows it is told it was replaced.
    It waits while a device asks to pair: Accept or Decline that device first (the button says
    why it is not available). Accept and Decline close the pairing window at once.
  - When the 2 minutes run out, the QR code is replaced by **Code expired** with **New code**;
    when three wrong codes from one device (or five in all) close the window, it says **Closed
    after too many wrong codes**. **Close** (or closing the drawer) puts it away.
  - What the phone says when pairing fails, and what to do: the code **ran out or was
    replaced** (press New code on the PC, then scan or type the new one); **no pairing code is
    open** (press Pair a device on the PC); the code **does not match** (scan the QR code again,
    or check the typed code); **another device is pairing** (wait until the PC has answered it);
    **declined** (start again with Pair a device); **too many wrong codes** (New code on the PC);
    **too many tries from this device** (wait the seconds it shows); **the PC did not accept
    this request** (use plain letters and digits in the device name); **could not reach the PC**
    (same network, LAN view on). A QR link opened again in a tab that is still open (a new
    code) is used at once, without a reload. Each refused try is noted in Activity with the
    reason and the device's address range, never the code (at most one line a minute per
    reason and range, at most 3 per range and 4 in all every 10 minutes, with a count of the
    rest). A device
    listed as **never connected** was accepted on the PC but has not opened its page since
    (its pairing may not have finished): remove it and pair it again if it does not show up.
  - **Any screen size.** The paired page lays itself out by the room it has, upright or lying
    down: on a phone held upright the bar is the link as a dot and a word, what you are doing
    and where on one line, and the page tabs on a row of their own (they slide sideways if the
    words do not fit); lying down, or on a tablet, it is one slim row. The cockpit lights show
    as many equal lenses per row as fit (never fewer than two), the on-foot buttons and the
    Actions page use the same grid of equal buttons, and the quick bar is one row that slides
    sideways. It keeps clear of a notch and the home bar, and nothing runs off the side. Taps
    on the page's buttons never stop a page from scrolling.
  - **The phone keeps the live data running.** While Live telemetry is on and a paired device
    has its page open, the PC reads the game by itself, even with the Live telemetry page
    closed, and keeps reading when you press Stop there while a device watches. It stops 10
    seconds after the last device's page closes (or goes quiet for 90 seconds, such as a phone
    that left the Wi-Fi). When the PC cannot read the game for the phone, the phone's Stopped
    page says why: the game is not set up for live telemetry yet (finish the setup in Settings >
    Live telemetry), or the PC could not start reading it (open Live telemetry on the PC to
    see why). Turn Live telemetry off and nothing runs for any device.
  **Paired devices**, in the LAN view card here and in Settings:
  each device's name, **Online** or when it was last seen, and when and how it paired, with
  **Rename**, **Remove** and **Remove all** (asks first: every device must pair again).
  **Allow actions** is off when a device pairs and only this PC can turn it on (it asks
  first). While it is on, **Allow game actions** is on and the game runs, the device's page
  has an **Actions** tab: the game's actions grouped as on the Actions tab here, one tap per
  press (no holds), at most 4 a second. Dangerous actions (self destruct, eject and the like)
  are never pressed from a device: the page lists them under **Pressed on the PC only**, greyed
  out with *On the PC only*. The device also has its own quick bar (below), saved on that
  device. When
  presses cannot go through, the page says why (actions off for this device, game actions off
  on the PC, the game not running) and shows no buttons. Every press is a line in Activity
  with the device's name and the action; refused presses are written once and then counted,
  so they cannot push the real ones out. Turning the switch off or removing the device
  refuses its next press at once.
  On the device, **This device** shows its name on the PC, the PC it is paired with,
  **Sound on this device** and **Forget this device** (deletes the key that browser keeps;
  remove it on the PC too). The alerts the PC's rules fire show as banners there, silent
  until you turn on **Sound on this device** (under **This device** at any time, or next to
  the banners). It then plays what you chose for each alert on the PC, your own sound files
  too, also when the PC itself is silent (Notifications on **In app**); with Notifications
  **Off** there are no alerts anywhere. **Mute**, **Critical only**, the volumes and **Test
  sound** are the device's own and are kept there; after the page loads again, tap it once to
  start the sound (browsers ask for that). An alert that reaches the device late, such as after
  it slept, is dropped. When an alert fires, the page's edge blinks in the alert's colour for a few seconds (see
  **Alert edge**, under the cockpit display). Where the browser allows it, the bar has
  **Full screen** (and **Exit full screen**) beside **This device**; iPhone Safari has no full
  screen for pages, so the button is not there. While the page waits (connecting to the PC,
  stopped, waiting for the game, or the PC lost), a small **PC app — Game** drawing under the
  sentence shows which end is there and whether the link is up, being made or broken;
  **Removed on the PC** keeps its own screen.
- **Cockpits**: the one place to open a cockpit, a screen of live panels, on a second monitor, a
  touch strip, a phone or in this window. From top to bottom:
  - **Open now**: each open [display](#cockpit-display-second-screen) with the cockpit it shows (pick another there), its mode and
    monitor, and **Close**; **Close all**; **Save as a set**; and your saved
    [sets](#several-displays-and-display-sets), one click each.
  - **Theme**: the colours and frames of every cockpit below, with a swatch of each: **Each cockpit's
    own**, **Ship maker's colours** (of the ship you fly), one of the built-in [themes](telemetry-designer.md#looks), or
    a look of yours or a pack's. The pictures change at once, and what you open or duplicate takes it.
    Nothing is written into a cockpit. An open display has its own **Theme** under **Open now**, so two
    displays can differ; Cockpit view has one too, and a display set keeps each display's.
  - The cockpits: yours, the ready-made ones (Full dashboard first), and those from packs.
    **Open** puts one in a window of its own. If it is open already, the
    card says on which display and the button brings it to the front. With all six displays in
    use it asks which one to replace. **Open on…** lists your
    [monitors](#which-monitor-a-cockpit-opens-on), **This window** (full view;
    Escape leaves it, **Back to Cockpits** goes back) and the paired phones and tablets that have
    **Screens on this device** on, and has **Edit in the Designer** and **Duplicate to change it**.
  - **Display settings**, closed until you open it: the sets to edit, and for each display
    (**Display 1**, **2**, **3**, and more once you have or use more) the **Monitor** it opens on (centred there at its last size; **Where the desktop puts it**
    forgets the place) with **Fullscreen when it opens**, the **Window mode** (Windowed, Borderless,
    and Fullscreen while it is open), the **Cockpit** it shows, whether it is a touch screen (**This
    display is**). The monitor is
    chosen while the window is closed (open, drag it there: its place is remembered), and not on
    Wayland, where the desktop places windows. Opening it when the game starts is there too.

**What moves on a cockpit.** Only what tells you something: a bar, ring, needle, compass or scale
glides to its new value (a jump you can see; a hair's change is simply set), a lamp's colour fades
to its new state and gives one short wash when it turns to caution or warning, the lit step slides
to the next one, a new message fades in over the old, and a key gives under your finger and its
switch slides. A warning message (red) breathes slowly; nothing else repeats, and nothing moves when
a cockpit opens. Numbers change at once and keep their width. The same holds on the game overlay
and the stream overlay, where the breathing stands still too. With *reduce motion* set in your
system, a look without motion, or the overlay's performance mode, nothing moves: every state is
still shown, at once.

**One setting, one place to save it.** The pages under Sharing show the same sections as Settings
(the bridge on its plugin's page, LAN view under **LAN view**): a change on one shows on the other. The window mode is the same row in Settings and on
Cockpits > Display settings; the monitor and the first page are set there only (Settings links
there). Settings search and links into Settings land where they did.

### Finding a panel in the Designer

With many panels of your own, **Overlays & screens > Designer > Panels** and the **Panels** column
of the screen editor help you find one:

- **Search panels** by name or group.
- **Group by** *What it shows* puts yours and your packs' panels in with the built-in ones: Flight, On
  foot, Combat and so on, **Mixed** for a panel about several things and **Other** when nothing says
  what it is about. *Where from* keeps yours apart. The screen editor starts with the first, the
  Panels page with the second.
- **Sort by** name or size.
- Show only **Yours**, **Built-in**, **Packs** or, in the screen editor, what is **Not on this page**
  (behind the filter button). A line says how many are left; **Show all** brings the rest back.
- **2×** beside a panel: it is on this page twice.

The app remembers your choices on this PC, for each place by itself. More in
[Designer](telemetry-designer.md#finding-a-panel).

### Game log watches

What the game writes to its log can drive your panels, alert sounds, stream overlays and lights. It
needs **Read Game.log events** (Settings > Add-ons > Plugins > Live telemetry), and **Missions**
for contracts and blueprints.

- **Ready-made events.** In the Designer, search the signals for "log": contract accepted,
  completed, failed or shared, blueprint received, spawned, respawned, ship destroyed nearby, own
  ship lost, quantum route set and arrival, armistice and monitored space entered and left,
  jurisdiction changed, refinery order done, session joined and left, disconnected, ATC called.
  Each is a pulse and a "since" in seconds. There are also: in a session, menu / in game / Arena
  Commander, time on this server, queue position, ships nearby (a count) and disconnects.
- **Your own.** Settings > Add-ons > Plugins > Live telemetry > **Game log watches** holds up to
  eight. Give one a name, the text to look for, and how many seconds it stays active. Use `*` for
  any text in between: `Door * open`. Upper and lower case count, and at least four characters
  besides `*` and spaces are needed. **Test against Game.log** says how many lines of the current
  log match and when the last one came, and shows the newest five, only there.
- **Using a watch.** Panels and lights offer "Log watch 3" (a pulse), its count since the game
  started (or since you changed the text), its seconds since, and "active". For a sound, open
  Alerts and sounds -> Game.log events and choose one for that watch or event.
- **Panels.** The group **Game log** has Session, Recent events and Log watches.
- **Sharing.** Watches stay on this PC. On another PC a design that uses watch 3 shows **Needs a log
  watch**, and Cockpit view links to where to set it up.

The log is the game's own debug text and changes between patches: an event can stop coming until the
app learns the new wording. A quantum arrival is noticed only when the log names your ship, so
some are missed.

### Telemetry settings on the Live telemetry page

**Telemetry settings** in the page's status strip opens the few settings you change while
playing, beside the cockpit (docked on a wide window, over the page on a narrow one; Esc or the
X closes it; only one drawer shows at a time, so it closes Relay settings or Pair a device when
it opens, and the other way round):

- **Notifications**: Off, In app or In app + sound. Also a tab of the Designer (Overlays & screens > Designer > **Notifications**).
- With sound: **Mute**, **Critical alerts only**, the **Volume**, and a link to every alert
  sound in Settings.
- **LAN view** ([below](#lan-view-phone-or-tablet)): the **LAN view** switch, one line saying
  whether it listens and at which address and port (or why not), how many devices are paired,
  **Pair a device** (opens the Pair a device drawer in its place) and a link to the LAN view card
  in Settings for the address, port and paired devices.
- **Stream overlay** ([below](#stream-overlay-obs)): the **Stream overlay** switch, one line
  saying whether it listens and whether an OBS page is open, an **Overlay** list with **Copy
  browser source link** (the same OBS URL as **Copy OBS URL** on its card) and its size, and a
  link to the overlay card in Settings for its overlays, privacy switches and port.
- **Game overlay** ([below](#game-overlay-experimental)): the **Show over the game** switch, what is
  happening in one line, and a link to its page.
- **Cockpit display**: **Open cockpit** or **Close cockpit**, **Open it when the game starts** (the
  same switch as in Cockpits > Display settings), its **Window mode**, and a link to Display settings
  for its monitor and first page.
- **Telemetry bridge**: **Serve telemetry to programs on this PC** and **Allow key presses from
  the bridge**, with the same warnings as in Settings, and a link to choose the dangerous
  actions there. With the bridge's plugin off: one line with a link to its switch.
- **All telemetry settings** opens Settings > Add-ons > Live telemetry.

LAN view and the stream overlay show there only in a build that has them (every released one
does). They are the same settings as in Settings, saved the same way: a change in one place
shows in the other. The Live telemetry mode and the channel are not there, because they change
`USER.cfg`; nor are LAN view's address and port or the overlay's port and privacy switches.

### Drafts from your assistant

"Make me a mining cockpit for my tablet, big fuel gauge, orange", or "move the shields to the left
on Night desk": an assistant connected over the [local MCP server](mcp.md) can draft cockpits, panels,
looks and stream overlays. Turn on **Let an assistant draft cockpit designs** (Settings > Add-ons > Plugins >
Local MCP server; off by default), then reconnect the assistant once.

The names and texts you typed into your designs go to that assistant. It only hands in drafts: it
cannot save, replace or delete one, open a display or press a button. Your comments on a draft go to it too.

A draft waits on the **Cockpits** page, under **Draft from your assistant**; a dot beside Cockpits in
the sidebar says that one is there. You see:

- the draft drawn with sample values, page by page. For a change of one of yours, the version you
  have now beside it, and what changes in a short list;
- every button, with the action it really presses. Dangerous ones are left out unless you tick to keep
  them, as for an import;
- what is not shown (who you are), what needs a newer version, and which other cockpits use a panel
  that the draft changes.

For a stream overlay, CrimeStat and alert sounds stay as you set them: a draft cannot turn them on.

**Save as new** adds it beside yours. **Replace** writes it over the one it is a change of; it asks
first when your designs were saved after the assistant read them. **Discard** throws it away. While
you look at the card, a newer version of the draft does not come in by itself: **Show the newer version** does
that. The live view follows by itself.

After a Replace the page keeps the version before it: **Bring it back** swaps the two, also after a
restart of the app, and again if you change your mind. One such version is kept. When
your assistant changes the same design again and you did not edit it in between, your own version from
before its first change stays the kept one; else the new one takes its place, and the page says so beside
**Replace**. If you deleted the design since, **Bring it back** puts it back and keeps the panels and looks you
have now. **Forget it** removes the kept version, and Undo keeps it again.

The assistant can ask for a picture of a draft or a design, to check its own work. The app draws it with
sample values, never from your screen, and only while its window is open.

#### Steer it while it works: the live view

**Open live view** on the draft's card shows the draft large and follows your assistant: each new version
takes the place of the one before, the parts that changed are outlined for four seconds, and the
changes are listed under the drawing. It never changes under your pointer, while you write or while a question is
open: then it says that a newer version is here, with **Show it now**. **Follow changes** off keeps
each version until you ask for the next. **Live values** draws it with your own telemetry while that
runs: an open display or overlay keeps it running while you are on this page.

**Say what should be different.** Click a panel or a part of it, or drag over an area, and write.
**Bigger**, **Smaller**, **Move it**, **Other colour**, **Remove it** and **Another version** start the
sentence for you. On a touch screen press **Draw an area** before you drag. With the keyboard, **Parts of
this page** lists every part (arrow keys, then Enter), and **Draw an area** gives a box that the arrow keys move
and Shift with the arrow keys sizes; Ctrl+Enter sends the comment. Each comment has a number in the
drawing and in the list, where you see whether your assistant has read it and what it answered.
**Open again** asks once more; you can edit and delete each one. A comment stays with its part from
version to version, and says so when that part is gone, or when it is not sure that it is the same one. A draft has room for 40.

**Your assistant reads comments only while it runs and asks.** The live view says when it is waiting for
them. When it is not, say "check my comments" in its chat; **Copy** beside that line copies the
words. If it cannot find your comments, restart its program, so that it uses this version of the app.

**Earlier versions.** The five before the newest are under **Versions**. Picking one only shows it;
**Go back to version 3** makes it the newest again, and your assistant is told. When a newer version came
meanwhile, look at that one first (**Show it now**). **Compare** puts another
version, or for a change the one you have now, beside it (on a narrower window, in the same place).

**On one of your displays.** **Show on…** puts the draft on Display 1, 2 or 3 to try it at its real size, and it
follows the new versions there. A line over it says that it is a draft, and none of its buttons does
anything. **Stop**, there or in the live view, brings back what the display showed before; a display that
was closed closes again. It also ends when you save or discard the draft, open another cockpit on
that display or restart the app. A draft never goes to your stream, the overlay over the game or a phone.

Saving is as on the card: **Save as new** and **Replace** save the version you see, never one that
arrived a moment ago.

#### Overlays over the game from your assistant

"Make me an overlay for over the game with my team on the left and my vitals": the assistant can draft
an overlay for your stream or for over the game on your own monitor, and asks which you mean. For the
game it makes the canvas your monitor's size: the app tells it the pixels of the monitor the game overlay
shows on (the one you chose on the **Game overlay** page, else your main one), never its name. When the app
has not told it yet, the assistant asks you.

With each draft the assistant gets advice for the game, which it follows unless you want otherwise: keep
the middle of the screen free, keep away from the edge, not too small to read over the moving picture,
not too many parts at once. Its pictures show made-up teammates, never your team.

Then it is your turn, as for any draft: on **Overlays & screens > Cockpits**, **Save as new** (or
**Replace**). Then on **Overlays & screens > Designer > Overlays**, the overlay's card has **Show in game**,
and **Build on screen** to add, move, size and set its parts over the game. The assistant cannot save, show or
arrange an overlay or turn anything on. Teammates, CrimeStat and alert sounds stay yours to turn on.

### Cockpit display (second screen)

**Open cockpit** (on the Live telemetry page beside Start and Stop, and in Telemetry settings), or
**Open** on a card of Cockpits, opens a second
window made for a touch strip such as the Corsair Xeneon Edge (2560x720, or 720x2560
upright); it works on any screen. **Close cockpit** on the same page, or **Close** in
the window, closes it. It is never opened on its own at app start, unless **Open the display
when the game starts** is on and the game is already running.

On Windows a tap or click on the display does not make it the active window, so the game keeps the
mouse and keyboard. To use the display's own keys (Tab, F11, Esc), pick it in the taskbar first.

The first time, **Open cockpit** opens **Full dashboard**. After that it opens what you opened last.
If you used the display in 1.x, or picked **Classic pages** for it before 2.2, it opens Full
dashboard instead of the pages it had, and the app says so once. What you pick stays.

The display always shows a cockpit. Its own pages from before cockpits (Cockpit, Missions, Session
and Actions, with the quick bar under them) are gone from it. What was on them is on the **Live telemetry** page (missions,
session, every action, the quick bar), on **Missions & stats**, and on a paired phone, whose own tabs
did not change. If the app cannot store settings, the display shows Full dashboard each time it
opens and the app says why. A cockpit you deleted, or whose pack is gone, reads **missing** and its
name, with a button for Full dashboard.

**Place and destination.** A cockpit can show where you are (a place and its places around it), your
quantum destination and *how far to climb for quantum travel* near a planet or moon. The ready-made cockpits
have them where they help, and the Designer has the panels **Place** and **Climb height** for yours. They show only in the
app's own windows on this PC: the displays, Cockpit view and the cockpit on Live telemetry. On a stream, a
phone or tablet, through the relay and in other programs the same place reads **Not shown here**.
They are on by default. To hide them on one display, turn off **Place and destination** in Cockpits >
Display settings (**What it shows**); each display has its own switch, and Cockpit view has one above the
open cockpit.

**Which server you are on.** Add the ready-made panel **Server info** (the region, the shard and how long you have
been there, large; the game channel and the disconnects small; *Not on a server* in the main menu, with your place in the
login queue), or search the values for *server*, *shard*, *region*, *channel* or *queue* to build your own:
**Server region** (*US East*), **Server shard number** (*020*, as the game writes it), **Server region and shard** in one line
(*US East · shard 020*), **Server shard** (*USE1B · 020*), **Server region code** (*USE1B*), **Full shard id**, **Game
channel**, **Time on this server** and **Login queue estimate**. No ready-made cockpit has them. They show on your own
screens on this PC only: Cockpit view, the cockpit on Live telemetry, the displays, and the
[overlay over the game](#game-overlay-experimental). On a stream or a phone or tablet the part stays and reads **Not
shown here**, and a file you share holds the part, not your server. Turn on **Read Game.log events** for them:
without it the region, the time and the queue say so, and the shard shows only if the game sends it with its
telemetry. They go away when you leave the server or close the game, and need the game's live telemetry connected.

**All emotes.** The **All emotes** panel has every emote the game lists, as large keys in pages:
the arrows go to the next and the last page. **On foot** and **Controls pad** use it. The smaller **Emotes**
panel keeps its eight.

**A hit and a jump.** When your hull or shields lose strength, the bar or ring on a cockpit shows for a moment how
much was lost, and flashes; the first reading, another ship and a reading after a pause are never shown as a hit. During a jump the jump view
shows how fast you travel beside the time left (*212K km/s est.*: worked out from the distance, the game does not send it).
With reduced motion on in your system, or a look without motion, nothing flashes or moves: the lost part
stands there in its colour for about a second and goes, and the jump view stands still.

**What a key really presses.** You can give a key any label in the Designer. When a label says something
else than the action, a small line under it says it: *Press:* and the action's name. A key too small for
that line shows the action's name in place of your label, and so does any key while it says *Sending...*
A key with a warning turns its line to the warning's colour.

A key on a cockpit that cannot be pressed now is drawn dimmed with a dashed edge. Its panel says
why once, beside its title (*Not available now*, *On the PC only*...), and the key's tooltip says
it too. A panel whose values stopped coming shows **STALE** beside its title, a dashed edge and
quieter colours; its words and numbers stay as readable as before.

#### Several displays and display sets

Up to six displays can be open, each with its own cockpit, size, place and mode. Each open one is a
window of its own that costs memory and processor time; one that is closed costs nothing. The
arrow beside **Open cockpit** lists **Close all**, your display sets, your own cockpits, the
ready-made ones, those from packs, and **All cockpits…** for the page. The button
itself opens what you opened last (**Open** and the set's name for a set), or closes it.

##### Which monitor a cockpit opens on

**Open on…** lists the monitors of this PC, the main one first: the model (such as *XENEON EDGE*) and its
size, where it sits, and what happens there.

- *Opens here as Display 2*: the monitor is free. It takes the display that was there last, else one that
  never had a place, so your other displays keep theirs. It opens at its last size, centred the first time.
- *Replaces Combat on Display 1*: a display is open there, and its cockpit changes. No other
  display moves or changes.
- **Another window** opens one more display beside those that are open, up to six in all.
- "Display 2" is the app's own number for a window. It is not the number Windows gives a monitor.
- A monitor that gives no name reads *Monitor 4*, with its size and where it sits.
- On Wayland the app cannot place windows, so a new display opens **fullscreen** on the monitor you
  pick. **Another window** opens where the desktop puts it; drag it from there.

A **display set** is a named list of displays: which cockpit, on which monitor, windowed,
borderless or fullscreen. One click opens the whole set, moves displays that are open already, and
closes those that are not in it. It can also set the screen of paired phones and tablets. Open what you want
and press **Save as a set** at the top of Cockpits, or make one in Display settings with **New set**.

- You can keep up to 12 sets, each with up to six displays. An app older than this version opens the
  first three of a longer set, and drops the rest if you change any set there.
- They stay on this PC and are not in the file you export from the
  Designer, because the monitors are this PC's.
- A monitor that is not connected: that display opens windowed and the app says so. A screen that
  is gone: the display says **missing** and its name.
- **Phones and tablets.** With a device paired (**Sharing > Phone or tablet**), **Add a phone or
  tablet** in the set gives it one of your screens or a ready-made one. A set has up to eight, one line per
  device, and can have nothing but devices; then displays that are open stay open. A device that is
  online opens the screen at once, one that is away when it comes back. Devices that are not in
  the set are left alone, and **Close all** and the button close windows only. **Save as a set** takes the devices whose screen you set on this PC too.
- If a device in the set cannot get its screen, the rest still opens and the app says why: it is no longer paired
  (pair it again and pick it in the set), **Screens on this device** is off (**Turn on** in the
  set, or its row under Phone or tablet), LAN view is off, the screen is from a pack (duplicate it
  in the Designer first), or the screen is gone.
- On Wayland the desktop places windows, not the app. Only a **Fullscreen** display goes to the
  monitor you picked; drag the others there. Checked with KWin (KDE Plasma). If the desktop puts it
  on another monitor, the display leaves fullscreen.
- Alert sounds play in one display only: the open one with the lowest number.

- **Same data.** It shows the stream the Live page runs, with no second connection to the game.
  Opened on its own (the main window on another page, or in the tray) it starts the chosen
  channel itself as soon as Live telemetry is on and a channel is there (also when the game
  starts after the window opened), as the Live page does when you open it; a **Stop** in
  either window keeps it stopped, and it never interrupts a replay the main window plays.
  It has no channel picker: it follows the channel of the main window. Its bar has **Start
  telemetry** whenever the cockpit offers Start (nothing running, or a stream that cannot read
  the game, such as a build it cannot read; it starts the channel the main window would) and
  **Stop telemetry** otherwise, which stops it for both windows and keeps the main window on
  the same channel; neither shows during a replay (the main window controls that). Without a
  5.0 channel Start is greyed out and says why next to it (on a wide bar; the reason is its
  name for screen readers on a narrow one). Closing it
  keeps the stream running in the main window, and closing the Live page keeps it running for
  the display.
  Alerts toast in the main window only; their sounds play here instead with
  **Play sounds in the display** on (Settings, Sounds). With In app + sound the bar
  has **Mute sounds** (it mutes both windows), or **Tap to turn on sound** while this window
  should play the sounds and its sound has not started (the main window plays them meanwhile).
- **Alert edge.** When an alert fires, a 5 px border round the whole window blinks in its
  colour (red critical, amber warning, violet info) a few times (4, 2 and 1 blinks, never more
  than 3 a second, even when alerts come in a burst), then stays a little dimmer until it goes
  after 6, 5 or 4 seconds. It covers nothing and takes no tap; a more severe alert restarts it, a lesser one leaves it, and an alert that keeps holding blinks again only
  when its rule fires again (its cooldown). With reduced motion on in the system it does not
  blink: it shows steady for the same time. LAN view's paired page does the same.
- **Alert line.** The alert's words show at the top with its severity (*Critical: Pull up*) for 6, 4
  or 3 seconds (critical, warning, info). Tap its X to close it; a tap anywhere else goes to the key under it. A newer or more
  severe alert takes its place. It follows the same choices as the edge. A cockpit screen open on
  a phone and Cockpit view in full window show it too.
- **Pages.** A cockpit has pages of its own, such as **Flight** and **On foot**: tap a tab, or swipe
  left and right; it also goes to the page that fits what you do by itself, by the page rules in
  its design. Alerts, History, Events, People, Stats and Recordings stay in the main window.
- **Helmet where there is no air.** When the last reading says the air is not breathable, the
  **Helmet on / off** button reads **No air here** (**Open space** while you float outside without
  a reading) and a tap asks first; **Press anyway** sends it. The game does not say whether your
  helmet is on, so it asks either way. It is a warning, not a promise: with good air, or no
  reading at all, the button works as always and nothing says the air is safe. The same goes for
  the quick bar, your own panels and a paired phone.
- **Actions.** The keys on a cockpit press game actions while **Allow game actions** is on (Settings >
  Add-ons > Live telemetry, "Metrics + actions") and the stream is connected to the game. One tap is
  one press; dangerous actions (self destruct, eject, power off...) ask first, every time. Every
  action the game lists is on the **Actions** tab of the Live telemetry page. A paired phone or
  tablet (LAN view) has its own Actions tab: big buttons in groups on one grid, the **On foot** group first while you
  are on foot, big groups such as **Emotes** folded behind one button, and groups that cannot work where you are
  in one muted **Not available now** line at the end. There dangerous actions are pressed on the PC only.
- **Signals on foot.** The ready-made screen **On foot** has a **Signals** panel in every shape,
  with large keys for the emotes that tell your squad something: **Point** across the top,
  **Come** and **Wait** under it, **Agree** and **Disagree** at the bottom (in a low, wide place
  one row with Wait in the middle; in a narrow, tall one a column). The game lists no forward,
  left, right or stop signal, so the panel has none. It shows on foot only, and you can add it to
  a screen of your own from the Designer's **On foot** group. The **Emotes** panel keeps its eight
  emotes; **All emotes** has every one, in pages.
- **Panels for a seat.** On a screen (this PC, the display, a phone or tablet) some panels are
  for one seat: the flight keys only for the pilot, the gun and mining keys for a pilot or a
  gunner. In another seat, as a passenger, or walking about the ship, such a panel keeps its
  place and says one line instead (*Pilot seat only*); nothing on it can be pressed and it shows
  no old numbers. Until the game says your seat, and in a replay, every panel shows. Ship state
  you can only read (hull, shields, fuel, lamps, alerts) shows in every seat. Your own panels can
  do the same: in the Designer, with no element selected, tick the seats under **And only from
  the seat**. Overlays (stream and over the game) are not changed by it. The ready-made
  screens send a passenger to a **Passenger** page of their own (the jump and its time, shields
  and hull, fuel, threats, the contract, you), as they send a gunner to the **Gunner** page; the
  screens made for the pilot alone (Flight, Landing, Navigation, Controls pad) show a gunner or a
  passenger an **Aboard** page. No ready-made page shows another seat more than one such line.
- **Cockpit buttons.** The lamps, gauges and pills of the cockpit on the **Live telemetry** page press
  their game action (see **Cockpit buttons** there: tap, hold, hold 1 second to arm a dangerous
  one). Turn them on or off with **Cockpit buttons** in Cockpits > Display settings, on by default. The
  keys of a cockpit on a display are its own and do not follow this switch. A paired phone or tablet shows them
  while the PC lets it press (its **Allow actions**): there a tap is always a tap (no hold is
  sent from a device), the Shields gauge, the SHLD lamp and the G-SAFE cell still switch off
  with a 0.6 second hold (the switch-off itself is a plain press), and the dangerous lamps
  (PWR, THR, QDRV) read *On the PC only*. With the switch off, or on a device
  not allowed to press, the cockpit looks as before.
- **Follow what I'm doing.** Off by default. Turn it on in Cockpits > Display settings or
  Settings > Add-ons > Live telemetry. It is for the main window's Live telemetry page. When what you do in game changes (going on
  foot, taking a seat in a ship or a ground vehicle, quantum travel, the mining or salvage
  mode), the Live telemetry page goes back to **Now** with the cockpit on top. It never moves a page
  you are using: it waits until the window has been left alone for 10 seconds. A page you pick
  yourself stays until the next change, and a page you open (Live telemetry after
  Missions & stats too) stays until then. The menu, loading screens and replays switch nothing, and
  Missions & stats is never switched. A cockpit on a display turns its pages by its own page rules,
  whether this is on or off.
- **Open the display when the game starts.** Off by default; the switch is on Cockpits > Display
  settings, and setup asks it under **Starting up**. With it and Live telemetry on, a display opens once per game (also when the app
  starts while the game already runs), without taking the focus
  from the game (on Windows a display set to open fullscreen still takes it). **Which** picks what opens:
  **What I opened last** (the default: that display or display set, where and how it was) or one of
  your display sets, each display on its own monitor. If that set is deleted, what you opened last
  opens. **Open it** picks
  when: **When I am in the game on a server** (the default: once you have been in the world for
  2 seconds, not at the menu or a loading screen; with Game.log events on it waits up to 10
  seconds more for the log to name the server) or **As soon as the game starts**. For the first,
  the app reads the game's local telemetry in the background while the game runs, even with the
  Live telemetry page closed, and Record sessions and alerts use that stream too. It goes where
  the live data already goes: nowhere outside this PC, unless relay sharing (the data you
  chose) or LAN view (your paired devices) is on. A **Stop** ends the wait until the next game
  start. **Check for the game every** (5, 10, 30 or 60
  seconds, 10 by default) is how often the app looks for the game program while it waits.
  Close the display by hand and it stays closed until the game stops and starts again; **Close
  it when the game closes** closes only displays that opened this way, when the game program
  ends (not on a server disconnect).
- **Touch.** Every button is at least 44 px with 8 px between them; nothing needs a mouse
  hover; a long press selects nothing and opens no menu; pages scroll with a finger. A button
  you hold (arm, hold for off, a held key) never turns into a scroll, so a finger that drifts a
  little still completes the hold; a tap is counted once however the screen reports it.
- **The bar.** One slim row: the link as a dot and a word, the channel, what you are doing and
  where on one line that shortens to fit, **Stop** (or **Start**)
  **telemetry**, and one **window mode** button naming the mode
  (tap it for Windowed, Borderless and Fullscreen). On a narrower bar Start / Stop, the
  mode and Close keep their icon only; they keep their full names for the keyboard and screen
  readers.
- **When it shows nothing.** If live telemetry is off, none of your channels runs game version 5.0 or newer,
  or the game's passphrase is missing or wrong, one line at the bottom of the display says so and that
  you change it in the main window.
- **What it can do.** The display window can call only the app commands it needs (live
  telemetry, a cockpit's keys, Mute, its own mode); anything else, such as LAN devices or
  settings, is refused for it and stays in the main window.
- **Windowed, Borderless or Fullscreen.** Pick one with the mode button in its bar, in Cockpits > Display settings,
  or in Settings > Add-ons > Live telemetry > Cockpit display. **Windowed** has the usual
  title bar and edges: move and resize it like any window. **Borderless** has no frame, for a
  touch panel: drag the handle at the left of its bar (mouse or touch) to move it, and drag
  its outer edges or corners with the mouse to resize it (a touch there taps or swipes the
  page under it, as anywhere else).
  **Fullscreen** covers the screen; Esc or F11 go back to the frame you had (F11 also enters
  it). The first time it opens windowed, so you can size it first, and it stays windowed until
  you pick another; if you used the display before there were modes, it stays borderless. On Wayland, switching between Windowed and Borderless opens
  the window again at its size (a blink). See [Linux](linux.md#troubleshooting).
- **Size.** Text scales with the window's short side (1.5 times at 720 px tall), so a 2560x720
  panel reads like a desktop window at arm's length. Settings > Interface size does not apply
  to it. It follows the app's theme, accent and reduced motion.
- **Remembered.** Its size, place, mode and cockpit are kept for next time. Fullscreen
  comes back only on the same screen it was on, and only when the app can tell that screen
  apart (on Linux not when two screens are the same model); otherwise it
  opens in its frame, centred. The first time it opens at 1920x540 (smaller on a small screen).

### Ship maker theme

**Settings > Look and window > Appearance > Ship maker**: **Default** (off, the accent you
picked) or **Auto: ship maker**. On Auto, while Live telemetry knows the ship you sit in, the
app takes its maker's look: the maker's HUD colour becomes the accent everywhere (buttons,
switches, highlights), and the cockpit's card and gauges get the maker's border, on the Live
telemetry page, in the cockpit display and on a paired phone or tablet (LAN view).

| Maker | Border | Colour |
|---|---|---|
| Aegis | a rail: thin sides with short top tips, and a thick segment of the bottom line where the widget sits (left part and corner on the left, the middle, right part and corner on the right), 1 px | `#6EDFF3` |
| Anvil | brackets, 1.5 px | `#5FFAEE` |
| Drake | brackets with corner dots, 2.5 px, and an amber glass tint on the cockpit card | `#E59A3C` |
| Esperia | round brackets, 2 px | `#FC7057` |
| Gatac | a hexagon with a separate, heavier bar above it, 1 px | `#776EFF` |
| Kruger | rounded on all sides, 2 px | `#95FDDC` |
| Mirai | slanted ends: the left corners on the left, both ends in the middle, the right corners on the right, 1 px | `#3AC2EE` |
| Origin | round brackets, 1 px | `#92C7FB` |
| RSI | a faint outline with bright brackets left and right whose ends angle inward, 2 px | `#C3E4FF` |
| MISC | round brackets, 3 px | `#F1D256` |

- Other makers (Crusader, Argo, Aopoa, Banu, Consolidated Outland, Tumbril, Greycat and the
  rest), on foot and no ship keep the normal theme.
- Leaving the seat keeps the last ship's maker (on foot, in a station, between seats) until you
  sit in a different ship, so the colours do not change at every exit. With Live telemetry
  stopped the normal theme comes back.
- In the light theme the colours are darker shades of the same hues, so text stays readable on
  white. On Drake's amber glass the card's text colours are adjusted the same way, so they stay
  readable on the tint in both themes.
- A gauge under its LOW mark draws its maker frame in red, with its LOW tag.
- Starting a new telemetry stream (another channel, or after a restart) starts from the normal
  theme until it sees a ship.
- With reduced motion on in your system, the colours change at once instead of fading.
- A paired phone or tablet follows the PC's setting: the PC tells it only which maker it shows.

Credit: the colours, border shapes and weights of each maker's HUD were pulled from the game by
**AdobeWan AVS**.

### Share with a relay

**Not in this version.** The relay left the app in 2.3 and returns as a separate plugin, which is not out yet.
Nothing in the app sends to a relay, signs in to one or reads its keyring entries, whatever was on
before.

- **After an update from 2.2 or older** sharing and See my team have stopped. The Telemetry relay is no longer in
  the Plugins list, and Team relay and Relay settings are gone. The app does not say this by itself.
- **Your settings are kept, unused**: the address, room, name, data groups and choices (`[relay]` in `config.toml`), and
  the sign-in and room password in your system's keyring. If you go back to 2.2 it finds them, and
  sharing follows its start setting there (it asks first unless you chose **Reconnect by myself**). To remove the sign-in, click **Sign out** in 2.2 before you
  update, or delete the entries in your keyring's own app.
- **A join link** does nothing here but add a line to Activity.
- **Team parts** (Party, My squad, Fleet list, Called target, Need help) stay in your designs and can
  still be placed. They say that they need the relay plugin.

**The rest of this section is how the relay works in 2.0 to 2.2.**

**Off by default.** If your team hosts its own telemetry relay, the app can send it the parts
of your live data you choose, so the team sees each other on the relay's page. It sends
nothing until all of these are true:

- the **Telemetry relay** plugin is on ([Plugins](#plugins); off by default);
- Live telemetry is on and streaming the game (never the practice stream or a replay);
- you clicked **Start sharing** and answered its question;
- a relay address is entered (`wss://relay.example.org`; the field is empty and suggests
  nothing);
- a room is set, with its password, or an invite from a join link;
- you are signed in to that relay (**Sign in** opens the relay's Discord sign-in in your
  browser; or paste a client token from the relay's page);
- at least one data group is on.

With the plugin off, the Team relay page only says "Telemetry relay is off." with a link to its
switch, and the relay is nowhere else in the app. With it on, the same relay panel is on
**Live > Sharing > Team relay**, on the plugin's page in Settings and behind **Relay settings** on the **Live telemetry** page (the gear button
in the status strip; the drawer docks on the right of a wide window and covers a narrower one; Esc,
the X or a click beside it closes it), so you can change it while you play:

- On top, always open: whether it shares and why not, with **Start sharing** (grey until nothing is
  missing; it asks first) or **Stop sharing**. Stopping keeps your sign-in and choices.
- **Relay and room**: a join link, or the address, room, password and your name.
- **Sign-in**: **Sign out** removes the sign-in and stops sharing.
- **What is sent**: one switch per kind of data, with its exact fields.

- **Your team**: the **See my team** switch ([below](#see-my-team)). It is apart from sharing.
- **Starting and leaving**: what happens without a click (below).

**When the app starts again**, it joins no room by itself. If you were sharing or seeing your team
when it closed, the Live telemetry page asks "Room “test125”: reconnect?" (on another page a
notice in the corner asks). The app checks only that the relay answers; whether the room is still
open shows once you join. **Reconnect** turns on again what was on, with the same kinds of data.
**Not now** keeps it all off; the room stays filled in and the app asks again at its next start.
If the relay cannot be reached, it says so, with **Try again**. If the room is gone (or its
password changed), Reconnect shows "Room “test125” has closed." and **Dismiss** switches it off.
Set **When the app starts** to **Reconnect by myself** to skip the question.

A relay that knows room ids (newer relays; this part may still change) lets the app check the
room for real when you are signed in: "Room “test125” is open, 3 online. Reconnect?"; "A different
room uses the name “test125” now." (the room you were in closed and someone made another under the
name: **Join the new room** only if you know it is yours); or "Room “test125” is closed, or you are
no longer in it." with **Dismiss** only. If the relay refuses the room from last time when you
reconnect, the same "different room" notice comes, and nothing retries by itself.

**When the game is closed**, the app leaves the room after **Leave the room when the game has been
closed for** (5, 10 or 15 minutes, or Never; 10 by default), as Stop sharing does: you stay signed
in. Meanwhile the page says "Game closed. Leaving the room in 7 min." with **Stay connected** (stays
until the game next starts). Afterwards it says "Left the room: the game was closed for 10
minutes.", and when the game starts again it asks before it reconnects. Started sharing without the
game running? The time counts from your click.

The three parts are closed, each with a line that says what is set; the first one that still needs
something is open.

**Once the relay plugin is out** ([not yet](#share-with-a-relay); up to 2.2 the relay is part of the app), all
of the above stays the same, and:

- **Install** it first, on the Team relay page or on its page under **Settings > Add-ons > Plugins**.
  You see what it asks for before anything is installed. The app keeps your choices, the
  connection and the sign-in; the plugin gets only the data you share, only while you share it.
- An update, removing it, or a version that StarOrg stopped ends sharing and See my team.
  Turning the plugin off ends sharing. The app does not ask to reconnect after that: click
  **Start sharing** again. If the app cannot save that sharing ended, it does not install the update.
- If the plugin is off or cannot run when the app starts, the app forgets the room it would have
  reconnected to.
- **Uninstall** always deletes the relay sign-in and the room password from this PC, also with
  **Keep its data**. The address and room stay unless you tick **Also forget the relay address and
  room**.

#### Set up the relay

In 2.0 to 2.2 only ([not in this version](#share-with-a-relay)). You need a relay your team runs, a room on it and its password (or a join link), and a Discord
account that relay lets in. Then:

1. **Settings > Add-ons > Plugins**: turn **Telemetry relay** on. This shows the relay's parts in
   the app and sends nothing.
2. **Set up step by step** on the plugin's page (or on Live > Sharing > Team relay). It opens at the
   first thing still missing.
3. Fill in the five steps below and click **Turn on sharing** in the last one. Nothing is sent
   before that.
4. To stop, click **Stop sharing** in either place. Turning the plugin off
   stops too.

If something stops it, the plugin's page, the Team relay page and the setup say the same thing and what to do:

| It says | Do this |
|---|---|
| Sign in again / your sign-in ended | **Sign in**: your browser opens the relay's Discord sign-in |
| The sign-in was not allowed | Try again and allow it in the browser; if the relay itself says no, ask who runs it |
| The relay refused the connection | **Check room and password**, then **Try again** |
| The relay cannot be reached | Check the address; the app keeps trying by itself |
| The room has ended | The relay closed the room for good; the app does not reconnect. Join another one |
| The relay needs a new permission for this room | Ask who runs the relay; the app does not reconnect |
| Another connection took over | You share from another PC or app with the same account and name; **Try again** takes it back |
| Waiting for someone in the room to let you in | They have to let you in; nothing to do here |
| Waiting for the game | Start the game with Live telemetry on |

The setup has five steps:

1. **Relay**: type the address, or paste a join link and click **Check link**. The link's
   relay host is shown large with its room; only **Use this relay** fills them in.
2. **Room**: the room name and its password (not asked when the join link had an invite), and
   your name in the room if you want another one than your sign-in's.
3. **Sign in**: **Sign in with Discord** opens your browser (**Cancel** while it waits), or
   **Paste a token instead**. Skipped when you are signed in to this relay already.
4. **What to send**: one switch per group, all off at first, each with its exact field list,
   and what is never sent. You need at least one group that sends.
5. **Review**: the relay, room, sign-in and groups, each with **Change**, and who can read
   what you send. **Turn on sharing** is the only button that turns sharing on; **Save without
   turning on** keeps everything off.

Each step is saved when you click **Next**, which stays greyed out with a sentence saying what
is missing. **Back** keeps what you typed. Closing the wizard part way keeps what you saved and
turns nothing on. After the last step it shows the live status (connecting, sharing, or what
still stops it). Everything stays editable in the section itself.

Where the relay is a plugin you install there is no step-by-step setup: the page opens at the first
part that is missing.

The section says which of these is missing. The groups, all off at first, each list the exact
fields they send: **Ship** (class, hull, shields, fuel, the ship's name), **Pilot** (health,
oxygen, heart rate, role, and while See my team is on whether you are down, incapacitated or dead), **Flight** (speed, boost, mode, gear; only together with Ship),
**Location** (zone, armistice, star system; needs Read Game.log events) and **Crime** and
**Contract** (they send nothing yet). A preview shows the next message as it would leave the
PC, and a counter the frames sent. Other players' names, your wallet, ids, the server and
shard, and game actions are never sent.

The token and the room password stay in your system's keyring, tied to that relay and room.
**Sign out** forgets the token; **Stop sharing** keeps it. A short loss of the game's
service keeps the connection for about 15 seconds; longer, or closing the stream or the app,
ends it.

A **join link** (`starorg-codex://relay/join?...`, from your org) opens a dialog with the
relay's host and room; **Use this relay** saves the address, room and invite and opens the setup
at what is still missing. It never turns on
Live telemetry, sharing or a group, and never signs you in: you still do each yourself. If the
Telemetry relay plugin is off, the dialog says that accepting turns it on too; it then connects
to nothing until you start sharing or See my team. If
sharing is on and the link names another relay or room, accepting it turns sharing off (the
dialog says so first): turn it on again to share in the new room.
([privacy](privacy.md#telemetry-relay-off-by-default))

How a join link reaches the app:

- Discord does not open `starorg-codex://` links. Your org shares the relay's own page link
  (`https://<relay>/#room=...&invite=...`); that page has an **Open in Star Org Codex** button.
- The link starts the app, or goes to the copy that is open already (also from the tray). The
  window comes to the front with the dialog. Nothing else happens until you click **Use this
  relay**.
- The link only fills in the dialog. It carries no sign-in, and nothing is sent because of it:
  sharing to a new room always waits until you turn sharing on for it.
- The dialog waits 10 minutes. After that, open the link again.
- A link that is not a valid join link is ignored. Activity notes it, with its length and the
  reason only.
- The installers register the link: deb, rpm, the Windows installer and the Microsoft Store
  version. The AppImage and a copy you unpacked yourself register it the first time they start,
  unless an installed copy handles it already. To set it up by hand on Linux, see
  [Linux](linux.md#the-app-link-starorg-codex).

#### See my team

In 2.0 to 2.2 only ([not in this version](#share-with-a-relay)). **Off by default.** See my team shows the other members of your room inside the app, in a panel of your
cockpit. Turn it on in **Relay settings**, under Your team. You need what sharing needs (the address,
the room, a sign-in, the game streaming), but no data group: you can see your team and share nothing.
Everyone in the room then sees that you are there, with your Discord user id and name. The line under the switch says
whether you are connected, or what is missing.

Then open the ready-made screen **Team**, or add one of the ready-made panels to a screen of yours:

- **Party** in three sizes: full rows, compact rows (one line a member) and a small strip. A row has a
  sign for the state, the name (yours is marked YOU, the room's host has a star), the ship or "On
  foot", and hull and shields in a ship or health on foot, each as a bar with its number.
  **Leave me out of the list** (in the element's settings, off by default) lists only your
  teammates; the heading still counts you, and alone in the room the part shows "No teammates yet".
- **My squad**: your squad in the room, its type, the squad it reports to, its lead, and how many of
  it are up and down. It says "You are in no squad" or "This room has no squads" otherwise.
- **Fleet list**: who is in a ship, the worst hull first, with place and fuel.
- **Called target**: the target the room called, who called it and how long ago.
- **Need help**: who called for help, where, and how long the call still runs, and your own key.

Over the game and on a stream overlay a team part draws nothing while there is nothing to show: no
room, the relay not connected, nobody in the room but you, no target or no call. In the app, on a
cockpit screen and on a device it says why instead, unless its **Draw nothing while there is nothing
to show** is ticked.

What a row can say instead of numbers:

| It says | It means |
|---|---|
| INCAPACITATED (INCAP where it is narrow) | They are down and can be revived. The time is how long. |
| DOWN | Their health reads 0. The game did not say whether they are incapacitated or dead. **With the game's current build most rows say this.** |
| DEAD | The game itself said so |
| Not shared | They do not share this. It is not 0 %. |
| STALE | Nothing came for 15 seconds or more |
| DISCONNECTED | They left the room a moment ago |

Members who are down come first, then the dead, then the rest. At most 12 are shown; the heading counts all.

**Squads.** When your room has squads (whoever may edit the room sets them on the relay's own web
page; the app only reads them), the party lists its rows under a heading a squad: the name, the type
as a word (command, flight, ground, support, logistics) with a small tick in a colour of your look,
and how many are in it. Your squad comes first and the head reads, for example, "PARTY 9 · ALPHA 4";
members in no squad come last under "No squad". When the part is too short, the other squads fold to
one line each, such as "Bravo · flight 5: 1 down", and who is down or dead in them stays listed. The
strip and the fleet list keep their order by squad with the tick beside each name, without headings.
Need help names the squad beside the caller. In the element's settings: **Group by squad** (on),
**My squad first** (on) and **My squad only** (off). A room without squads draws the list as before.
Squads are never shown on a stream, a paired device, LAN view or to the MCP server.

**Need help**: hold the key. It sends the name of the place you are at to your room, never
coordinates, and only when you hold it. Press again to take it back; it also ends by itself. It works while
you share and are in the room; when it cannot call, the key says why (not sharing, not connected to
your room, or a relay that does not carry calls for help). An overlay has no key: overlays take no clicks (the game overlay only while you arrange it, and it has no key then either).

The team's data stays in this PC's memory and is gone when you stop. It never goes to a phone or
tablet. A [stream overlay](telemetry-overlay.md#panel-overlay-sources-your-own-panels) shows it only
with that source's own switch on. Three alerts (teammate down, dead, needs help) follow your
[Notifications](telemetry-alerts.md#alerts-about-your-team) choice. In a version of the app without
the relay (2.3) the parts read "Needs the relay plugin, which is not installed".
([privacy](privacy.md#see-my-team-its-own-switch-off-by-default))

### Telemetry bridge

**Off by default.** The telemetry bridge lets other programs on this PC read your live
telemetry, for example Stream Deck keys or a dashboard. Another program that serves the same
routes should not run on the same port.

It is a plugin: turn it on with its switch in **Settings > Add-ons > Plugins > Telemetry
bridge**. Its settings are on the same page and on **Live > Sharing > Programs on this PC**;
while it is on, **Telemetry settings** on the Live telemetry page has them too. Your choice and the port are kept for the next start. It works only
while Live telemetry is on, for the channel set up for it; the Live telemetry page does not
need to be open. With Live telemetry off its row reads "Waiting" and the bridge keeps its
switch.

- **Port**: 8765, the port both plugins look for. If you choose another one (1024 to 65535,
  not Live telemetry's own port), set the same port in each plugin.
- **Status**: **Listening** (with how many programs are reading the live stream), **Waiting
  for telemetry** (Live telemetry is off, or no channel is set up for it yet), **Port in use**
  (another program, often sc-telemetry's own bridge, holds the port: close it, or choose
  another port; the app never picks another port by itself) or **Off**.
- While it is on, **any program on this PC can read your live telemetry, without a
  password**. Other computers cannot reach it. Your wallet balance and your player name are
  never served, nor the People list. Everything else the game sends is, as it sends it: that
  includes the mission you track (its text can name another player), your ship's name and
  the shard. The OpenDeck **BALANCE** key shows `N/A` with this bridge, because the balance
  is not served.
- **Allow key presses from the bridge** (off by default, its own switch): lets those programs
  press the game keys the game lists, like the buttons on the Live telemetry page. It works
  only while **Allow game actions** in Live telemetry is on too. While it is on, **any program
  on this PC can press these keys in the game, without a password**; Settings says so under
  the switch.
- **Dangerous actions programs may press** (shown with that switch on, none ticked by
  default): self destruct, eject, emergency exit, power off, thrusters off, quantum drive and
  jettison cargo. A program is refused each of them unless you tick it here, and must still
  confirm each press itself. The Live telemetry page keeps asking you before these, whatever
  is ticked.

Activity notes when the bridge starts, stops or cannot start, and each key press a program
asks for (the action, and whether it was done or refused); never a read. After one refused
key press, the next refused ones for 10 seconds are counted into a single line. While the
bridge is on, the game stream keeps running with the Live telemetry page closed, so relay
sharing, alerts and shard history keep running too when their own switches are on. Opening
`http://127.0.0.1:8765/` in a browser shows a short page that says what the bridge is and lists
the routes programs use; it shows no data and runs no script. The routes
it serves, and the sc-telemetry ones it does not, are listed in [Telemetry
bridge](telemetry-bridge.md). ([privacy](privacy.md#telemetry-bridge-off-by-default))

### LAN view (phone or tablet)

LAN view shows the Live telemetry display (Cockpit, Missions, Session) in the browser of your
own phone or tablet on the same home network. Nothing to install on the device. It is **off
until you turn it on**, under COCKPIT > Sharing > **Phone or tablet** or Settings > **LAN view** (the same card, just its switch until then), or with the switch under **Telemetry settings** on the Live
telemetry page.

1. Turn on Live telemetry, then **Turn on** on the LAN view card. It listens only while both
   are on, on this PC's private network address (found by itself; type one under **Address**
   if the card names the wrong network, for example while a VPN is on), port **8766** unless
   you change it (never the game's telemetry port, the bridge's or the stream overlay's: those
   are refused). The card shows the address in use. The app never picks another port: a port
   in use is shown as such.
2. Press **Pair a device**, scan the QR code with the phone's camera (or open the address shown
   and type the code; the QR code is the safer of the two), and **Accept** on the PC once the 4-digit check numbers match. Only
   paired devices get any data; any other device on the network sees only the pairing page.
3. Remove a device, or **Remove all**, on the PC at any time. Turn LAN view off and nothing
   listens.

Who can reach it: any device on the same network (including other users of a VPN or a shared
network such as a dorm, hotel or office network that gives this PC its address), but only
paired devices see your data. The connection is plain HTTP, not encrypted: use LAN view only on
a home network you trust. Windows may ask, the first time LAN view listens, whether to allow
StarOrg Codex on private networks: allow it for **Private networks** only. On Linux a firewall
that blocks incoming connections must allow the port ([Linux](linux.md)).
([privacy](privacy.md#lan-view-off-by-default))

**Screens on a device.** The pairing question has **Show screens on this device** (ticked);
the device list has the same switch, **Screens on this device**. It is off for a device you
paired before this version. While it is on, the device's page has a **Screens** tab:

- It lists the ready-made screens and your own from Overlays & screens > Designer > Screens, the best for
  the way you hold the device first. Tap one: it takes the whole page. The arrow at the top right
  goes back. After a reload the same screen opens again.
- **On a second monitor or a large tablet** lying down, the Cockpit page offers **Fill this
  screen**: one press opens *Full dashboard*, which fills the window without scrolling and follows
  what you do. It is offered until you open any screen or press **Not now**.
- Ready-made screens arrange themselves for the window's shape, from a long strip to an upright
  phone: nothing to set up. A phone lying on its side scrolls, so its keys stay large enough.
- **Full screen**, beside the way back, hides the browser's bars where the browser allows it (on an
  upright phone it is on the page's own bar, before you open a screen).
- **Theme** above the list draws the screens on this device in one theme. It is picked and kept on the
  device, not set from the PC, and offers the built-in themes and the ship maker's colours.
- Swipe between pages, or let the page follow what you do if the screen has page rules. Turning
  the device picks the arrangement for that shape.
- Keys press only while **Allow actions** is on for that device, as on its Actions tab; else
  they are dimmed with the reason. Dangerous actions stay on the PC.
- Shields, Weapons and G-safe off, doors open and unlock need a 0.6 second hold, on a phone and on
  the PC's own screens: a tap says *Hold to switch off*. Everything else is a tap.
- A pack's screen is not offered: duplicate it in the Designer, and the copy is yours. A pack's
  single panel placed on your own screen reads as missing on a device: duplicate that panel too.
- CrimeStat, your place, jurisdiction changes, the log's last event, log watches, the tracked
  contract's text and everything about who you are show no value on a device's screens.
  Armistice and monitored-space readings do show.
- A device cannot change, save or delete a screen.
- **A PC with two monitors**: open the page in two browser windows, one per monitor, and pick a
  screen in each. Each window keeps its own screen and page through a refresh. After the browser
  was closed, a new window starts with the last pick. A screen set from the PC opens in both. Two
  windows per device are served; for more, or to set each one from the PC, pair a second browser
  as a device of its own.

**Pick the screen from the PC.** Each device has a cockpit screen of its own, never this PC's or
another device's. In the device list, under **Screens on this device**, **Cockpit screen** says
which one:

- **The device chooses** (the default): whatever you open on its **Screens** tab.
- One of your own or the ready-made screens: it opens on the device over whatever is there, at once
  when its page is open, else when the page is next opened. **Open it now** does it again.
- It opens once each time you set it. After that the device decides: go back or open another one
  there and that stands, also after a refresh, until you set one here again.
- The list on the device marks the one **Set on the PC** and the one that was **Last open**. If a
  screen was deleted meanwhile, the device shows its list and says so.

### Stream overlay (OBS)

The stream overlay is **off until you turn it on**.

The stream overlay shows your ship status, alerts, the tracked contract and session stats as a
transparent **Browser Source** in OBS on the same PC. It is served only on `127.0.0.1` (this
PC); other computers cannot reach it, and it can never press a key or change anything in the
game.

1. Under Overlays & screens > **Stream overlay** (just its switch until it is on; the switch is also under **Telemetry settings** on the Live
   telemetry page), turn on **Stream overlay**. It listens
   while Live telemetry is on: **Listening on 127.0.0.1:8768**, **Waiting for Live telemetry**,
   **Port in use** (another program holds the port: close it or pick another; the app never
   picks one by itself) or **Off**. The port is 8768 unless you change it. Changing the port
   changes every OBS URL: paste the new URL into each Browser Source.
   Turning the overlay on does not start the game stream by itself: **Listening on
   127.0.0.1:8768, waiting for an OBS page** means no OBS source has an overlay open yet. The
   stream starts when the first source opens an overlay URL (with the Live telemetry page
   closed too) and stops 10 seconds after the last one closes, unless something else still uses
   it. A source that reloads within those 10 seconds (a scene switch, a refresh) keeps the same
   stream.
2. Pick an overlay: **Ship status bar**, **Ship card**, **Shields**, **Hull and fuel**,
   **Speed**, **Alert pop-ups**, **Mission tracker**, **Session stats** or **Everything**. Each
   one has its own URL and size, so each is its own Browser Source you can place, resize and
   hide per scene; **Everything** puts the ship bar, alerts, mission and session on one
   full-screen source instead. **Duplicate as custom** makes your own copy (up to four).
3. Check **What this overlay may show**. On every overlay, earnings and mission rewards are on;
   location, ship name, CrimeStat, other players' names and the shard are off. Mission rewards
   shows the number of blueprints a contract rewards (the aUEC reward is not shown yet). Your
   wallet balance and your handle are never shown.
4. Press **Copy OBS URL**, and **Copy size** for the width and height. **Copy URL with options**
   writes the size, corner, theme, background and scale into the URL, for one source shown at
   different sizes in different scenes.
5. Put it into OBS, in one click or by hand (under the overlay, **Add <overlay> to OBS**):
   - **Add to OBS** makes a Browser Source named **StarOrg Codex: <overlay name>** in the
     scene OBS shows now, with the overlay's address and size (and **Control audio via OBS**
     ticked while the overlay plays alert sounds). Each overlay has its own source: pressed
     again for the same overlay, it updates that overlay's source (found by its address, so
     one you made by hand under another name, or renamed, is updated too) and never changes another overlay's. It needs OBS 28 or newer with its
     WebSocket server on: in OBS, **Tools** > **WebSocket Server Settings** > **Enable WebSocket
     server**. The port there (4455 unless you changed it) goes into **WebSocket port**, and the
     password (**Show Connect Info**) into **Password**; leave it empty if OBS has none. The app
     only ever talks to OBS on this PC (`127.0.0.1`).
   - The password is used for that one connection and not kept, unless you switch on
     **Remember the password on this PC**: then, once OBS has asked for it and taken it, it goes
     into this PC's secure store (Windows Credential Manager, or the Secret Service on Linux; an
     owner-only file when neither is there), never into `config.toml`, and is never shown
     again. If OBS asks for no password, nothing is remembered and the card says so.
     **Forget password**, or adding again with the switch off, removes it. The field is
     emptied after each try.
   - What the card says when it does not work: **Could not reach OBS** (OBS is not running, or
     its WebSocket server is off or on another port), **OBS asks for a password**, **OBS did not
     accept the password**, **This OBS is too old** (OBS 27 or older: add it by hand), that what
     answered on the port is not OBS's WebSocket server, or that OBS has another source with
     that name (rename it in OBS). If this overlay's source is not in the scene OBS shows now,
     Add to OBS puts it there too.
   - **Or add it by hand**: in OBS, under **Sources**, **+** then **Browser**. Leave **Local
     file** unticked and paste the address (**Copy address**) into **URL**. Set **Width** and
     **Height** to the numbers shown (**Copy size**). Tick **Control audio via OBS** when the
     overlay plays alert sounds, else leave it unticked. Leave **Custom CSS** as OBS sets it.
     Recommended: tick **Shutdown source when not visible** and **Refresh browser when scene
     becomes active**, and set **Page permissions** to **No access to OBS Studio**.

- **Look** sets how the overlay is drawn:
  - **Style**: **Graphic** (the default) draws a shield diagram with one arc per shield face,
    a segmented hull bar, H2 and quantum fuel tanks, a speed dial with a G meter, a quantum
    ring and icon chips for your ship systems, on framed plates. **Text** is the plain labels
    and numbers look. Four shield faces read Front, Back, Left and Right, each on its side of the ship; each fills from its
    middle and turns red along its whole arc when it is nearly down. A ship with
    another number of faces reads F1, F2, ... clockwise from the top: their order is not known.
  - **Frame colours**: **Overlay colours** or **Ship maker** (overlays with ship widgets only).
    With Ship maker, the frames take the colour and border shape of the maker of the ship you
    fly, so viewers can tell who built it. The gauges keep their own colours (green-blue, yellow,
    red), whatever the maker's colour. Maker colours pulled from the game by AdobeWan AVS.
  - **Motion**: on by default. Off stops the LOW pulse, the flash when a shield face takes a
    hit and the slide of new alerts. It is also off when your system asks for less motion.
  - **Width** and **Height** (120 to 3840 and 40 to 2160 px): the layout box; enter the same
    numbers in the OBS source (**Copy size**). **Corner**: where the widgets sit in the box.
    **Theme**: HUD, Dark or Light. **Plate opacity** (0 to 100 %; 0 draws no plate, outlined
    text). **Scale** (50 to 300 %): text and spacing; when it does not fit the box the overlay
    lowers it by itself, never below half.
  - **When data stops**: hide the overlay, or keep it dimmed. **On foot** (overlays with the
    whole ship bar): hide the bar, or show health and oxygen. **No contract** (overlays with the
    mission tracker): hide it, or say "No tracked contract".
  - Each change is saved at once and reaches open OBS sources. A number outside its range is
    brought inside it, and the card says so. **Reset** puts every setting of a preset back.
  - The speed dial has no fixed top speed (the game does not say it): it fills up to the
    highest speed seen in this ship since the source opened, at least 300 m/s, and prints that
    value at the end of the arc. The small dial in the ship bar shows the number only.
- **Sample data** fills every overlay with made-up values so you can place the sources without
  playing. It turns itself off after 5 minutes.
- **Test alert** shows one sample card on an overlay with alerts that is open in OBS (the button
  waits until a page is connected).
- The [OBS plugin](https://github.com/voidput/starorg-codex-obs) has **Sample data on**,
  **Sample data off** and **Test alert** buttons of its own. They ask the app with a link
  (`starorg-codex://overlay/...`) that works only while the overlay is on and turns nothing
  else on ([details](telemetry-overlay.md#links-from-another-program)).
- **Alerts in this overlay** picks the lowest severity shown (default: Warning and up) and the
  kinds: Ship, Combat, Missions and Session (Session is off by default; Leaving armistice shows
  only with Location on).
- Alerts follow your **Notifications** setting: with Notifications Off, only Test alert shows.
- **Play alert sounds in the overlay** (overlays with alerts; off by default): the overlay plays
  the tones and recorded voice lines its alerts have under **Alerts and sounds**, so viewers hear
  them. Only an alert the overlay shows makes a sound: its severity filter, kinds and privacy
  switches apply to the sound too. It needs Notifications set to **In app + sound**.
  - In OBS, tick **Control audio via OBS** on the source (Add to OBS does it), so OBS mixes the
    sounds into your stream; set the level in OBS's Audio Mixer.
  - The app window plays the same sounds on your PC. If OBS also captures your desktop audio,
    viewers hear every alert twice: press **Mute sounds** on the Live telemetry page (the app
    goes quiet, the overlay keeps playing), or leave this switch off and let OBS capture the app.
  - Two overlays with sounds on, both in your scene, both play every alert: turn it on for one
    of them only.
  - A spoken alert plays its recorded voice line. Where there is none, the overlay plays a tone
    instead: it never speaks with the computer's own voice (OBS's browser usually has none, and
    the words could name a place). Your own sound files stay on the PC: the overlay plays the
    alert's tone for them. Volume, Mute and Critical only of the app do not apply to the overlay.
  - To give viewers other sounds than you hear, set **Change sounds for** in the alert settings
    (Designer > Notifications) to **Stream** and pick them; **My sounds** changes only what you
    hear, **Both** changes the two together. A sound that differs says **Different on stream**;
    **Link again** makes it follow yours, **Use my sounds for all** does so for every one.
    **Test** under **Stream** plays the alert in your open overlays.
  - With the switch on, **Test alert** plays the Hull critical sound, so you can check OBS hears
    it.
- With Location off, the mission tracker shows "Contract" with its progress and time left, but
  no title or objective: the app cannot yet tell place names apart in mission text. With **Other players' names** off, contracts made by other players read "Player
  contract" and their objective is not shown.
- **Listening on 127.0.0.1:8768, no game channel**: no game channel is set up for Live telemetry
  yet, so the overlay has nothing to show. Set one up under Settings > Add-ons > Live telemetry. Or open
  an overlay in an OBS Browser Source first, then the Live telemetry page: the stream it starts
  goes on for the overlay after you leave the page, as long as an OBS source has an overlay
  open (opened in the other order, the stream stops with the page). The app never starts a
  stream for a channel you have not set up.
- **Blank source**: the app is not running, the overlay is off, or Live telemetry is off. While
  the app runs, a source that was showing goes blank and picks up again by itself when the
  overlay comes back. If OBS loaded the source before the app was running, OBS may show its own
  page instead: right-click the source and choose **Refresh** once the app is up (or tick
  **Refresh browser when scene becomes active**). How OBS behaves here has not been checked yet.
- **N of 8 overlay pages open**: each open OBS source counts one (its live event stream); at
  most 4 per overlay. A browser keeps at
  most 6 connections to one address, so keep at most 6 overlay sources open at once (tick
  **Shutdown source when not visible**, or use **Everything**); a 7th may stay blank.

#### Your own stream overlay

**Overlays & screens > Designer > Overlays** makes a whole overlay of your own: one Browser Source, any panels you
like, placed anywhere.

1. Press **Use this** on a ready-made one (pick a theme above them first), or **New overlay**.
   Flight strip, Combat corners, Quantum banner, Mining, Mission tracker, Navigation and Quiet are
   panels along the edges. Five are made to play with: they have no boxes and leave the crosshair free.
   **Visor** has speed and height as walls beside the crosshair, with a landing line while the gear is
   out. **Dogfight** and **Turret** put shields, guns and threats around it. **On foot** shows health
   and oxygen, and the body figure once you are hurt. **All round** turns its page itself: flying, a
   jump, mining, driving, on foot. **Lower third** is for a stream: your session in one line.
2. **Canvas**: one size for both uses, 1920 x 1080 to start with. Over the game, pick your monitor
   from the list so the parts reach its corners; in OBS it is the Browser Source's size, so take your
   stream's. Or type a size up to 7680 each way. **Copy for another size** makes a
   second one, for example upright.
3. Click a panel in the **Parts** list, or drag it onto the canvas. The list is in groups: Alerts,
   Your panels, then the built-in ones by kind (Dashboard rows, On foot, Flight, ...) and those of
   packs. Click a group's name to fold it; the app remembers that. **Search parts** finds a part by
   its name or its group, without accents and in any case; every word you type must match. Esc or
   the cross clears it. Under it you pick the groups (**Where from**, **What it shows** or **No
   groups**) and the order (**As listed**, **Name** or **Size**). Parts that cannot work right now are not in the list at all: the party parts
   (Party, My squad, Fleet list, Called target, Need help) need the
   [relay plugin](#share-with-a-relay), which is not installed, and the Navigation parts
   appear only while Navigation is on. A line at the foot of the list says so, and
   the list changes by itself when you switch Navigation. Parts already on
   your overlay stay where they are, and you can still move, duplicate or remove them. The ready-made
   overlays follow the same rule: **Navigation** is listed only while Navigation is on. Drag a part to move it. A **corner** scales
   it: the panel, its text, bars and gaps grow or shrink together and keep their shape. A **side**
   sizes the box only, and the panel lays itself out again in it; Shift on a corner does that too.
   **Size (%)** sets the scale by number, from 40 % to 300 % (text stops shrinking at the smallest
   size a panel can still be read at). Or type the pixels; arrow keys move it too. Parts snap to the
   edges, the centre, a margin and each other. **Alerts in words** is a part as well, one a page.
   **No box** takes a panel's box and title away and outlines its text, so it reads over the bare
   game picture, bright or dark. It is for small parts near the middle; the group **Slim parts for
   overlays** has some made for it.
4. A part can show **only while** something is so (fuel below a quarter, a quantum jump, an alert), and
   come with a fade, a slide or at once. An overlay can have up to 8 pages, picked by what you do in the game.
5. **Picture behind** shows a screenshot of yours behind the canvas to line things up. It is never
   saved and never on stream. **Cockpit guides** marks where a ship's own instruments are (HUD strips,
   screens, radar, crosshair), so you can keep your parts clear of them ([below](#cockpit-guides)).
6. **Save**, then **Add to OBS**. Changes you save show in OBS within about two seconds.

Buttons on a panel are lamps on a stream: nothing can be pressed. **CrimeStat** and **Play alert sounds**
are off until you turn them on for that overlay, also on one you import. Let only one overlay play
alerts; the editor says when another does already. You can have eight overlays of your own, with 12 parts a
page. Share one as a file or a code, or in a content pack. An assistant can draft one too
([Drafts from your assistant](#drafts-from-your-assistant)). The overlays above and panels used as an overlay go on
working as they are; **Make a design from this** starts one from a panel overlay.

OBS draws the overlay into your stream or recording: anything you switch on is visible to
everyone watching, and with alert sounds on, audible. The URL holds no password and no private
settings, so showing it on stream is safe.

#### Cockpit guides

Over the game, an overlay can hide what the cockpit itself shows. Pick a ship under **Cockpit guides**
above the canvas (**None** to start with) and faint yellow boxes mark its instruments, for 20 ships. A line under
the canvas names the parts that lie over one; nothing stops you from placing them there. The boxes are
a help while you edit: they are not saved with the overlay and never show in the game or on stream.
**Build on screen** draws them too, for the ship you picked in the editor; pick **None** to leave them
out. The choice is kept until you close the app.

A cockpit looks larger or smaller with your **Field of View**, so the boxes follow it. The app reads that one
number from the settings the game saved for the channel you chose. When there is none, or they cannot be read,
type the number from the game's options. It is the number for the monitor your game overlay is set to (the main one
unless you chose another). The canvas should have that monitor's shape: on a wider one the cockpit is in the middle,
on a taller one (16:10, 4:3) its sides are cut off.
The boxes were measured on pictures and are approximate: a patch or a moved seat can shift a cockpit. They
are from Stay On Target by AdobeWan AVS (MIT).

### Game overlay (experimental)

The game overlay is **off until you turn it on**.

It shows one of [your own overlays](#your-own-stream-overlay) on top of the running game, on your
own screen. It is see-through and takes no click and no key: everything goes on to the game
(except while you [build it on screen](#build-on-screen)).
Nothing is put into the game, and neither its memory nor its picture is read. It needs Live
telemetry on; the Stream overlay switch and OBS are not needed.

1. In Overlays & screens > Designer > **Overlays**, press **Show in game** on one of your overlays, or
   in its editor (unsaved changes are saved first). That chooses it, turns the game overlay on and
   shows a preview for 20 seconds. Or open Overlays & screens > **Game overlay**
   (Ctrl+K, "game overlay", finds it while it is off), pick one of your overlays or a ready-made one
   and turn on **Show over the game**.
2. Start the game. The overlay comes with it and goes when the game stops. The line under the
   switch says what is happening now, or what is missing.
3. **Preview for 20 s** shows it with made-up values and teammates, with or without the game. **Hide now** takes
   it away until you press **Show again** or the game stops.

On the page you also choose:

- the **monitor** (**The main monitor** says which one that is now), the **size** and the **opacity**;
- what happens on a screen wider or taller than the overlay, shown in a small picture of the monitor:
  **Keep the overlay's shape** keeps the panels the size and distance you designed, and you click
  in the picture where the block sits; **Spread to the screen's edges** moves panels near an edge out
  to the screen's edge, and those in the middle stay in the middle. Nothing is stretched. When the
  overlay already has the monitor's shape, the page says so and there is nothing to pick;
- **CrimeStat**, off by default. This switch counts here, not the overlay's own, which is for your stream;
- **Only while the game is in front** (on by default): the overlay goes a moment after another
  window gets the focus, a browser over the game or a window on another monitor, and comes back with
  the game. On KDE Plasma (Wayland) the app asks KWin, with a small script it loads while the game
  runs and removes after: this also sees a game run by a Wayland Wine. On other desktops it works
  when the game runs under Proton or Wine as an X window (desktops with XWayland say which one has
  the focus). Where the desktop cannot tell (a native Wayland game off KDE, gamescope), the page
  says so and the overlay stays visible while the game runs.

Party, called target, fleet and need help parts draw nothing here: they need the
[relay plugin](#share-with-a-relay), which is not installed. Buttons on a panel are lamps, and an
overlay makes no sound here.

The ready-made **Vitals** panel shows food and water too, small, beside health, oxygen, pulse and
body temperature ("FOOD 82%", "WATER 64%"; a dash while the game has not said). They turn amber under
25 % and red under 10 %, with the Food low and Drink low alerts. (**Vitals, large** has them as
bars.) Anywhere, a readout in a low, wide row puts its name beside the number instead of above it.
With **Read Game.log events** on, **Vitals** also shows your injuries when the game reports one:
the worst as a word (**Severe** in red, **Moderate** in amber, **Minor** plain) and the body parts
with their treatment tier, worst first ("TORSO T1 · L ARM T3"). With none, the gauges keep their
whole height.

The ready-made **Body** panel draws the same injuries on a plain figure, seen from behind (your
left on the left, **L** and **R** under the feet): a part the game reported is filled in red for
tier 1 (severe), amber for tier 2 (moderate) and the accent colour for tier 3 (minor), with its
tier written on it ("T1"). Health and oxygen sit beside it as gauges, and under them the worst
alert about your body by name with what to do (**Oxygen low: get to air**, **Health at half: heal
up**...), or **No body alert**. It is last reported, not live: the game writes no line when you
heal, so a part stays marked until 30 minutes after its notice, and **No injury reported** does not
mean you are unhurt. With **Read Game.log events** off the figure is a dashed outline and says
**Turn on Read Game.log events**. The game reports nothing about armour, your suit, stamina or a
drawn weapon, so the figure shows none of them. The ready-made screen **On foot** has it beside
**Vitals, large** in every shape; add it to a screen of your own from the Designer's **On foot**
group, or draw your own with the **Body figure** element (Instruments).

The ready-made **Jump view** panel draws a quantum jump as a picture, with the phases (**Idle**,
**Spool**, **Align**, **Ready**, **Jump**, **Cool**) over it. While the drive spools, a faint
outline fills in; while it calibrates, a bright dot draws the portal's outline over it, the line
just behind the dot hot and cooling to the look's colour, with **Calibrating** and the share under
it. Fully calibrated, the outline closes and flares once: **Ready to jump**. When you engage, two
dots race to the middle, a spark throws the portal open and you fall into a tunnel of the same
shapes; under it the time left (**Arrival in 1:12**) and, where the game sends them, the distance
left and how much of the jump is done. In the last 12 seconds a marker grows in the middle
(**Arriving**); in the cooldown the view settles and dims. The portal takes its shape from the look:
each ship maker look has its own (Drake's heavy brackets, Origin's thin orbits, Mirai's pointed
rings, Grey's old tube...), every other look a plain ring; the element's **Portal shape** picks one
yourself. It always shows a plain marker as the destination: the game does not say whether a jump
ends at a planet, a station or a point in space. It moves only while the drive calibrates or
travels, at most 30 frames a second, and not while it is off screen or the window is hidden; over
the game, on a stream, in a look without motion, in performance mode and with reduced motion it is
a still picture with the same words. With the drive off it says **Drive off**; without data it
shows the dash the other parts show. Beside it: what the drive waits for, spool and calibration
before the jump, the distance and progress in it, the quantum fuel in a jump the game sends no
figures for. The ready-made screen **Quantum travel** has it in the place of **Jump, large**, which
stays in the Designer's **Quantum** group; draw your own with the **Jump view** element
(Instruments).

#### Build on screen

<a id="arrange-on-screen"></a>
**Build on screen** (on an overlay's card, in the overlay editor and on the Game overlay page; it
was called Arrange on screen) builds the overlay where you will see it, over the game or the
desktop: add and remove parts, place and size them, and set each part. Only this button and **New
overlay on screen** start it.

- Every part gets a frame and shows made-up values and teammates, also parts that a rule hides
  right now. The live overlay is not drawn at all meanwhile, so nothing shows twice; it comes back
  at its saved (or kept) place when building ends. Drag a part to move it. A corner scales it, text
  and all; a side sizes its box only (so does Shift on a corner). It snaps to the screen's edges and
  centre and to the other parts (hold Alt to place freely). The picked part shows its place, its
  size in pixels and its scale (for example `X 318 Y 798 W 200 H 250 85%`). The overlay's own Size
  setting still applies on top.
- A small bar, which you can drag out of the way, has **Save**, **Save as a copy**, **Open in
  editor**, **Cancel**, **Undo**, **Redo**, **Parts**, and the pages when the overlay has several.
- **Parts** opens the parts drawer: the editor's parts list, in the same groups (a group you fold
  stays folded, here and in the editor), with **Search parts** on top when the keys reach the
  overlay. As in the editor, the party parts are not offered in this version and the
  Navigation parts only while Navigation is on; a line at the foot of the drawer says so. Click a part to add it: it lands in a free place away from the middle of the screen. Or
  drag it onto the screen and let go where you want it. The drawer can be moved by its grip and
  folded to its title row; it stays where you put it until you close the app.
- Click a part for its settings, in a small panel beside it: **Size** - and + (5 % a press, from
  40 % to 300 %), how it **comes and goes** (no effect, fade, slide), when it **Shows** (always, or
  only in a ship, on foot, in a ground vehicle, in quantum travel, mining or salvaging; a rule you
  made in the editor is named and kept until you pick another), and **Duplicate**, **Bring
  forward**, **Send back** and **Remove**. On a party list you can also give this part its own
  **Leave me out of the list**, **Group by squad**, **My squad first** and **My squad only**
  (tick **Own settings for this part** first). Every change can be undone with **Undo** or Ctrl+Z
  (Ctrl+Shift+Z or Ctrl+Y redoes). With the keys: Delete removes the picked part, Ctrl+D copies it.
- Pages, looks, page rules and the overlay's own settings stay in the overlay editor. **Open in
  editor** goes there: with nothing changed at once, else it asks first: **Save and open**, **Open
  without saving** or **Keep building**.
- **New overlay on screen** on the Game overlay page starts an empty overlay with your monitor's
  shape and the parts drawer open. If you end without saving anything, it is deleted again.
- While it is on, the window takes the mouse and the keys (on some desktops the keys only once
  you clicked it): the game gets neither. Esc closes what is open first (the search's words, a
  part's settings, the drawer), then ends building.
  It ends with Save, Cancel, Esc, Open in editor, **Stop building** in the app, your show and hide
  command, or two minutes without input (the bar counts the last 30 seconds down). Then every click
  goes to the game again. What you had not saved is offered again by **Build on screen
  (continue)**, except after Cancel or Open in editor or when you had undone every change; it is
  kept until you close the app.
- **Save** gives the overlay your monitor's shape and leaves every part where and as large as you
  see it; the size setting of this page goes back to 100 %. If the overlay is also on your stream,
  the bar asks first, because its shape changes there too: **Save for both**, **Save as a copy** or
  **Keep building**. With the stream overlay off it asks only when the shape changes, in case the
  overlay is a source in OBS. **Save as a copy** leaves the original as it is and shows the copy in game.
- If the overlay was changed in the app meanwhile, nothing is written over it until you press
  **Save over it**. In the overlay editor, unsaved changes are saved before building starts.

**Global keys.** Off until you turn on **Use global keys** at the bottom of the page. They work while the
game is in front, as long as the app runs, and act on this app only: they never press anything in the game.

| Key | Does |
|---|---|
| Ctrl+Alt+O | shows or hides the overlay |
| Ctrl+Alt+B | **Build on screen** on the chosen overlay; press it again to stop, your changes are kept |
| Ctrl+Alt+E | brings the app to the front with the overlay editor open |

- **Windows, and Linux with X11**: click a key on the page and press the new one. It needs Ctrl, Alt or
  Super, except F13 to F24, Pause and Scroll Lock. The page says when another program has the key.
- **Linux with Wayland**: your desktop holds the keys. It asks you to confirm them the first time; **Change
  the keys** or the desktop's shortcut settings change them later. If you say no, the switch goes off.
  Where a desktop has no such window, the page says so: use the command below.

**A command for it.** For a desktop shortcut or a Stream Deck the page also has a command that shows and
hides the overlay, with **Copy**; *Game overlay* in the tray menu does the same. Bind the command to a shortcut of your desktop (KDE: System Settings > Keyboard >
Shortcuts > Add New > Command), or to a Stream Deck key that runs a program. It works while the game
runs and the switch is on. If the app is not running, the key starts it in the tray (minimized where
there is no tray), so nothing opens over the game.

**What your desktop needs.**

- **Windows**: run the game in borderless. Exclusive full screen may cover the overlay.
- **Linux, Wayland** (KDE Plasma, Hyprland, Sway and others with the layer shell): the small library
  gtk-layer-shell ([Linux](linux.md)). The page says so when it is missing.
- **KDE without that library**: the page offers a window rule for KWin. **Add the rule** writes one
  rule to your KWin window rules; **Remove the rule** takes it out again. The app
  never adds it by itself. While it is there, the app keeps the place and size in it right when you
  change the monitor, the size or the overlay.
- **GNOME on Wayland** cannot put a window over a fullscreen game. Use a phone, a second screen or OBS.

A capture of the whole monitor (a screen share, or Display Capture in OBS) shows this window,
with your teammates, and CrimeStat if you turned it on. A capture of the game alone does not.

If the overlay's page stops, the app goes on. On Linux it opens the page again by itself; after the
third time it waits for **Try again**. On Windows it does not notice yet: turn **Show over the game**
off and on.

## Devices (experimental)

**Devices** (**Lights** in the sidebar's Devices group, Experimental) is where you say what the LEDs on your own hardware
show: the gear light green when the gear is down, a red blink on a missile lock. **No light
changes yet:** this version lists supported devices and keeps the lights you set up, and sends
nothing to a device. What the points below say a light does holds from the version that adds
measured support. Devices is off until you turn it on, and only a version of the app built with
device support has it. While it is off, Lights is not in the sidebar and nothing else mentions
it; an old link to it shows one line with the way to turn it on.

- **Not in this version.** A build without device support, and the Microsoft Store version, show
  "Device lights are not part of this version" and never look for a device.
- **Turn it on:** Settings > Add-ons > Plugins > **Virpil LEDs** (the switch is
  `[experimental] devices` in `config.toml`; off is stored as no key). The lights follow the game
  through Live telemetry, so it must be on and running too; until then the screen says why and
  offers **Open Live telemetry setup**.
- **Virpil lights do nothing yet.** The app lists Virpil devices (model, "measured" or
  "untested") and lets you set up bindings, but it sends nothing to a Virpil device until support
  for its lights has been measured on real hardware and added in a later version. Every Virpil
  card says so. A model the app does not know is listed as **Not supported yet** with **Copy
  device details** (vendor, product and usage page, and the driver's counters; never the serial
  number) so you can ask for it.
- **Connect.** Plug the device in; it shows up within a few seconds while the screen is open.
  The app looks for devices every 2 seconds while the Devices screen is open or a light is bound,
  and not at all while Devices is off.
- **Bind in one click.** Pick a device, click a light (a dot), click **Bind a signal** and pick
  one (search, grouped by family; "Not confirmed in game yet" marks signals not yet seen
  changing in a real session). The light follows that signal's defaults: a control on is green,
  off is dark, a caution state is amber with a slow blink, an alert is white, amber (slow blink)
  or red (fast blink) by severity, and no value gives the light back to the device. A binding
  made in one click stores no rules, so better defaults in a later version reach it.
- **Customise** a binding: rules from the top (the first that matches decides): a state (for a
  yes/no signal `ON` or `OFF`), caution, an active alert, below or at least a number, no value,
  or anything else; what the light shows (only the colours that light can show, off, the
  device's own colour, or "nothing", which lets the next binding decide); steady, slow or fast
  blink. **Priority** decides which binding on one light goes first; **Back to the defaults**
  removes your rules.
- **Test** lights the light white for 2 seconds, then it shows what it showed before. It works
  with the game closed.
- **A dot with a number** has more than one binding; the light's panel lists them in the order
  they are asked.
- **Options** per device: your name for it, what bound lights show while the game is closed (the
  device's own colours, the default, or all off), and **Also follow replays and the test
  generator** (off: only the game lights it).
- **Lights are per channel.** Each channel's `profile.toml` keeps its own lights, so LIVE and PTU
  can differ. The screen shows the app's channel ("Lights for LIVE"); the devices follow the
  channel the game streams. **Copy lights from another channel** copies a channel's whole set
  here, replacing what this channel has.
- **Share a layout.** **Export layout...** writes one device's bindings to a file you pick (no
  serial number, no name); **Import layout...** reads one, says what it would do ("12 lights,
  replaces the 3 you have on this device") and what it leaves out, and changes nothing until you
  confirm. A file for another model is refused.
- **When the game closes,** or Live telemetry stops, or you turn Devices off, or the app quits,
  every device gets its own colours back.
- **States:** "Not connected. Its lights are kept for next time." (with **Forget this device**),
  "Another program is using this device." and "The device stopped answering." (both with **Try
  again**), and on Linux "Linux does not let this app open the device yet" with the rule to save
  by hand ([Linux](linux.md#virpil-leds-device-access)). The app never changes system files for
  you. Lights set up in a newer version are shown and cannot be changed.
- **Going back to 1.x** keeps the lights in `profile.toml` but shows none.

### Virpil LEDs

The first device plugin. It finds Virpil devices by their vendor id on their control
interface (never the joystick interface), reads which model each is, and would set LED colours
while the game runs and give them back when it stops. It does not change the device's stored
colours, axes, buttons or firmware: VPC Software keeps doing those. A one-time note on the
Devices screen says this the first time a Virpil device shows up. Until device support is
measured in, nothing is sent to the device at all (see above). An untested model will offer
**Try this device** once that works: it lights the first light, asks "Did a light change?", and
gives it back.

## Joysticks (experimental)

The game keeps your binds per joystick slot (js1, js2, and so on), not per stick. After a replug, a
driver change or another start order, a stick can land in another slot. Its binds are then on the
wrong stick. **Devices > Joysticks** shows which stick is in which slot, how many binds each slot
has, and whether that is the order you saved as good. Below that, **Flight controls** shows what
moves your ship.

- **Turn it on:** Settings > Add-ons > Plugins > **Joystick slots** (off by default; saved as
  `[experimental] joystick_slots` in `config.toml`). It does not need Live telemetry.
- **Save the order:** when your binds feel right in the game, click **Save the current order as
  good**. Each channel has its own. The order stays in the app's data folder, never in the game's.
- **It only reads.** Joystick slots never changes your binds (`actionmaps.xml`), never sends a
  console command and never presses a key. Putting a copy of your binds back is
  [Settings backup](#settings-backup)'s, a plugin of its own that asks first.

The page reads two files of the game: `Game.log`, which names the sticks at every start, and
`user/client/0/Profiles/default/actionmaps.xml`, where the game saves the binds. It reads them
when you open it, when you come back to the window, and when the game starts. **Check again** reads
them at once. A stick plugged in or out while the game runs is not in `Game.log`, so the page
cannot see it.

| The page says | What to do |
|---|---|
| Your sticks are where you saved them | Nothing. |
| No saved order yet | Save the order when your binds feel right. |
| A saved stick is missing | Quit the game, plug it in, restart the launcher, start the game. |
| A stick is there more than once | Quit the game, restart the launcher, start the game. If that does not help, restart the PC. |
| Not in your saved order | Unplug the stick, or save the order again when your binds feel right. |
| Your sticks are in other slots than you saved | Restarting the launcher with the sticks plugged in the usual way is often enough. Else use the console lines, if the page shows them. |
| Your sticks are in other slots, and their binds are there with them | Save this order as good if your binds feel right. |
| Your sticks are where you saved them, but their binds are not | An earlier swap was saved. Put your backup of `actionmaps.xml` back with the game closed. |
| Not enough data to compare | The page says which file is missing or out of date. |

**The console lines.** When sticks have only traded slots, the page shows the fewest lines that put
the binds back on the right sticks, such as `pp_resortdevices joystick 1 2`, with a **Copy** button.
Open the console in the game (the key above Tab), type each line once from top to bottom, and press
Enter after each. Each line makes the binds of two slots trade places; the sticks keep their slots.
**The game saves this change.** Make a copy of `actionmaps.xml` first (**Back up now** of
[Settings backup](#settings-backup) does it). Then look at the page
again, and save the order only when your binds feel right.

The page shows no lines, and says why, when:

- a stick is missing, new or there more than once;
- two sticks have the same name and product id, so nobody can tell which is which;
- the game is closed, because the next start can give the sticks other slots;
- the game has not saved its controls since it started (change a setting under Options and save it);
- `Game.log` and `actionmaps.xml` name different sticks for a slot;
- the binds changed so much since you saved the order, or were so few, that the app cannot tell
  where they are now.

**With the game closed** and [Settings backup](#settings-backup) on, the page can offer a copy of
your keybinds instead: only one that has your saved order, with the binds in their slots, and that
is older than the last start of the game. It names the likely cause too, because the next start can
mix the slots up again. The whole `actionmaps.xml` goes back, so binds you changed since that copy
are lost; you see that and confirm it first. When there is no such copy, the page says so.

**Flight controls.** A table of what moves your ship: pitch, yaw, roll, strafe left and right, strafe
up and down, and throttle (forward and back). For each it shows:

- the slot and the axis, button or hat; a move can have more than one;
- **Inverted**, for an axis: whether the game turns it around;
- **Full input at**, only when your controls file sets it (the game calls it saturation): at 85% the axis gives
  everything it has from 85% of its travel on;
- **From**: **Set by you**, or **Game default** for what you never changed. The defaults are those of
  Alpha 5.0.0; a later patch can change them.

The same control can be in the table twice. A default you never cleared still works when you put another move on its
control, so that control then does both.

**Not on a stick** means no joystick does that move; a key, the mouse or a gamepad may, and the table
does not list those. The table shows what the game last saved, not how far a stick is pushed now, and it only
covers flying a ship. You change the controls in the game. It is not there when the controls file is missing or
cannot be read. The way of reading them is from Stay On Target by AdobeWan AVS (MIT).

## Navigation (experimental)

A plugin, off by default (**Settings > Add-ons > Plugins > Navigation**). Its page is in the **Game** group and
opens on Nyx I.

- **Day and night:** regions, guild halls, caves and other places, those in light first, with the time
  left, the next sunset or sunrise and the next day as a bar. Pick another planet or moon, or another
  kind of place, or search.
- **A place from a website:** see below. It gets a card with its light.
- **Where you are:** type `/showlocation` in the game's chat and paste the line into the search box right
  away (the ground turns, so a minute late is up to 45 km off on Nyx I). With a place open, the page
  gives the distance along the ground and the bearing.
- **The way there:** press **Go** on a place, then type `/showlocation` in the game. The page shows where
  to turn, how far it is, when you arrive, your speed and the difference in height.

### The way to a place

1. Press **Go** on a place or a link's card. **End guidance** stops it.
2. In the game, type `/showlocation`. Paste the line into the search box, or turn on **Read /showlocation
   from the clipboard** in Settings > Add-ons > Plugins > Navigation and the app picks it up by itself while the
   game runs. Any other text you copy is dropped at once.
3. Fly. With **Live telemetry** on, the app works out your position from your heading and speed until the
   next line, and marks those figures with **≈**. Sideways flight is not seen, so the estimate gets worse
   with distance: type `/showlocation` again when it asks, and near the end. Without Live telemetry you
   get the compass bearing and the distance from the last line only, and for one minute: the app cannot
   tell whether you moved since, so after that it asks for `/showlocation` again (with Live telemetry
   too, when no reading comes for a minute).
4. A quantum jump, a respawn or another server ends the position: type `/showlocation` again.
5. Near the place guidance stops by itself, as **End guidance** does, and the page says **Arrived at**
   the place: within 2 km in a straight line (height included) by default. Pick another distance, or
   **Off**, under **Stop guiding when this close** in Settings > Add-ons > Plugins > Navigation; a change
   counts at once. It stops only on a real position (a line you read, or the estimate from it while it
   is good, never one the app asks you to renew), and only after you were farther away once: a place
   you pick while already that close is guided as any other (direction and distance) until you have
   been farther away, and coming back that close then ends it. Within 500 m in a straight line the
   app says "You are there"; the page still shows the distance. With **Off** you are guided
   all the way in, "You are there" within 500 m, and guidance goes on until you end it.

**If it leads you to the side of the place:** the app's clock of how far the planet has turned can be some
km off. Stand at the place, type `/showlocation`, then press **I am here** (without Live telemetry, within
a minute). That corrects this planet or moon on this PC until you remove the correction.
The button stays after the app says you arrived, until you pick another place or end the guidance.

On Linux the pickup needs `wl-clipboard` (Wayland) or `xclip` or `xsel` (X11, and GNOME). The page says so
when none is there. The turn and the accuracy have **not been checked in the game yet**.

### The way on your cockpit or phone

The ready-made screen **Navigation** and the Designer parts **Heading strip** and **Planet radar** show the
same on a cockpit screen or a paired device. They tell where you are, so they read *Position is hidden*
until you allow it in Settings > Add-ons > Plugins > Navigation: **Show my position on this PC's cockpit** and
**Show my position on paired devices**, each on its own. A stream overlay never shows them; the game
overlay does with its own switch ([below](#the-way-over-the-game)).

### The way over the game

The game overlay ([Game overlay](#game-overlay-experimental)) can show the way on top of the game, so you
need not leave it while you fly.

1. **Get a fix.** In the game's chat, type `/showlocation`. With **Read /showlocation from the clipboard**
   on, the app picks it up by itself; otherwise paste it on the Navigation page. Type it again after a
   jump, a respawn or a server change, and when a part asks for it.
2. **Pick a destination** on the Navigation page (press **Go** on a place), or open a place link from the
   Lab. You do this once in the app: the destination stays while Navigation is on, through jumps and lost
   fixes. It is not kept when you close the app.
3. **Allow it over the game:** Settings > Add-ons > Plugins > Navigation, **Show my position over the game**. It is
   off until you turn it on, and it is separate from the cockpit's and the phones' switches. Until then
   the Navigation parts show nothing over the game; a **Preview** shows them with the place of the switch.
   Over the game a part also stays away while it has nothing to guide by: **Way to a place** and the
   **Heading strip** until you pick a destination (with one and no fix yet they show "No fix yet: type it
   in the game's chat"), the **Planet radar** until you have a fix. Such a part then has no title and no
   frame, unless you gave its panel a title of your own. The editor, Build on screen, the Preview, the
   cockpit and paired devices always show the parts.
4. **Add the parts.** In the overlay editor or in **Build on screen**, open the **Navigation** group of
   the Parts list, or start from the ready-made overlay **Navigation**. Both are listed only while the
   Navigation plugin is on:
   - **Heading strip**: a compass scale with your destination on it, which way to turn, how far, how long
     and how much higher or lower.
   - **Way to a place**: the same in words only, small enough for a corner.
   - **Planet radar**: your destination and the places around you, with range rings, your heading up.
   - **Light at a place**: whether it is light or night at your destination and for how long ("Light,
     36 min left", "Night, 1 h 12 min until sunrise"), with a bar of the next hours. It needs no
     `/showlocation`, only a destination, and stays away over the game until you pick one.

What they say: *Type /showlocation* while there is no fix yet; *Type /showlocation again* when the last one
is too old to follow; the way while you fly (figures marked **≈** are worked out from your speed and
heading since the last fix); *You are there* within 500 m; *Position is hidden* while the switch is off.

**Who can see it:** you, on your screen. A screen capture of that monitor (OBS's display capture, for
one) shows it too; a game capture does not. A stream overlay in OBS never shows these parts, and your
position never goes to the relay, the bridge, the MCP server or another plugin. On paired phones and the
cockpit it shows only with their own switches.

Times are worked out from the game's data for a level horizon. Hills and height shift them, and **no
sunrise or sunset has been timed in the game yet**. The game's data feed has no position, so the app knows
only the `/showlocation` line, and does not save or send it ([privacy](privacy.md)).

### A place from a website

StarOrg Lab, or any other site, can open a place in the app with a link. If the browser does not open
the app, copy the link and paste it into the Navigation page's search box.

```text
starorg-codex://nav/go?v=1&body=<id>&loc=<x>,<y>,<z>[&n=<name>][&ch=live|ptu][&sel=<Lab id>]
```

- `body` is the game's code (`Nyx1`, `Stanton1b`). `loc` is metres from the body's centre in the frame
  that turns with it, as three plain numbers. `n` is the name to show, at most 80 characters.
- Example: `starorg-codex://nav/go?v=1&body=Nyx1&loc=-861870,164967,488168&n=Western%20Expanse`
- Strict: no other parts, each at most once, at most 2048 characters. The link only opens the page on
  that place. While the plugin is off the page says so. A website cannot tell whether the link worked.

## Trade log (experimental)

A plugin, off by default (**Settings > Add-ons > Plugins > Trade log**; saved as `[experimental] trade_log`
in `config.toml`). Its page is in the **My stuff** group. It lists what you bought and sold at commodity
terminals, read from `Game.log`, and works with Live telemetry off.

**What the numbers are:** they come from the requests in your game log. The game does not log that a trade
went through, only that one was refused. So a result is an **estimated trading result**. Auto-loading fees,
fuel, repairs and fines are in no number.

- **At the top:** the estimated trading result of the last session with a trade and of all sessions, what your
  held stock cost, and the sales with no known purchase. A session is one run of the game.
- **Trades:** newest first, with time, commodity, amount, aUEC, price per SCU, and the place or, when the log
  names none, the shop. Both are the log's own names. A refused trade says why and is in no sum. Filter by
  session, commodity, bought or sold. With a session picked, the first number at the top is of that session.
- **How a sale is matched:** first to what you bought of that commodity in the same session, at its average
  cost, then to older stock. Older stock counts until 30 days after its newest purchase. Whatever a sale
  has beyond that is a **sale with no known purchase** (mined, salvaged, looted, bought before the list
  began, or bought more than 30 days before the sale) and is not in the result. Loose items are never matched.
- **Held stock:** what you bought and were not seen selling. Lost cargo stays in it.
- **Read older game logs** reads the logs the game keeps in `logbackups` of the channel being read, only when
  you press it. Each is read once; one that could not be read is tried again at the next press. At most the
  first 128 MB of a log is read.
- **Clear** deletes the trades of every channel for good. Older logs do not bring back a trade made before it.
  If the file was damaged, the copy kept as `trades.json.bad` is deleted too.
- **Unknown commodity (1a2b3c4d):** the app has no name for it yet. Names come from the game data the app has
  already read for that channel.

With several channels the app reads the one whose game is running, else your default channel; it notices a
change within about 10 seconds. The list shows one channel at a time. It keeps the newest 5000 trades (2 MB
at most). What is stored: [privacy](privacy.md#trade-log-experimental-off-by-default).

## Links that open a screen

A `starorg-codex://open/...` link opens the app on a screen with its search filled in. The
local MCP server adds such a link to its answers ([mcp: app links](mcp.md)), so an assistant
can hand you one: `starorg-codex://open/blueprints?q=P8-AR%20Rifle`,
`starorg-codex://open/mining?q=Quantainium`, `starorg-codex://open/loot?q=Compboard`. The app
starts if it is not running, or comes to the front (also out of the tray).

```text
starorg-codex://open/<screen>[?q=<search, URL-encoded>]
```

| Screen | Opens | The search goes to |
|---|---|---|
| `blueprints` | Blueprints | the blueprint search (your filters stay as they are) |
| `mining` | Mining | the search; the kind filter is cleared, and **By place** is picked when the search names a place and no resource |
| `commodities` | Commodities | the search; the group filter is cleared |
| `loot` | Loot | the **Items** view's search; the group filter is cleared |
| `wikelo` | Wikelo | the trade search |
| `shops` | Shops | the **Items** search |
| `missions` | Missions & stats | its **Missions** tab (the page has no search box; the search is not used) |
| `navigation` | Navigation | the search, or a place link in it |

- **It only navigates.** A link never applies, launches the game, saves a setting or turns
  anything on, so the app asks nothing. With unsaved changes on the open screen, the usual
  "unsaved changes" dialog comes first.
- A screen that needs a set-up channel (Blueprints) shows "Set up" as from the sidebar;
  Missions & stats while Live telemetry is off shows Home.
- **Strict:** only the screens above; only `q`, at most once; `q` at most 200 characters after
  trimming, with no control or invisible characters (bidi overrides, zero-width); the link at
  most 2048 characters. No port, user name or `#` part. Scheme, `open` and the screen name may
  be in any case. No `q` opens the screen and leaves its search as it was.
- Activity gets one line per link: the screen it opened (never the search text), or for a
  refused link its length and the reason.
- It works in every build, also the Microsoft Store version.
  Registration is the same as for the app's other links ([Linux](linux.md#the-app-link-starorg-codex),
  [Windows](windows.md)): the installers and the Store package register it; an AppImage, a
  portable or a self-built copy registers itself when it starts, unless an installed copy
  handles the link already.

## Backups and restore

Before the first write into a channel, and whenever the game file was replaced by someone else,
the file there is backed up. **Backups** is one timeline per channel, newest first, grouped by
day: each apply, restore, removal and **Back up now**, with the backup made at that moment
attached. The card on top says where the channel stands, with **Undo last apply** (hover it to
see which backup it goes back to) and **Remove StarOrg changes**. **Restore** on an entry puts
its backup back (a backup made for another game build asks first), **Delete** removes it, and
the file from before StarOrg Codex is marked **Always kept**. Filter by **Everything / Backups /
Applies**; **Runs that changed nothing** adds launch checks and skipped runs. On the side: what
is kept, **Copy folder location**, and the channels with their backup counts. Entries come from
the backups on disk and from this session's activity log, so after a restart older entries show
only through their backups. **Remove changes** (Home) or `starorg-codex remove --all` puts the
game back to stock. Uninstalling the app does not do
that for you: run Remove first ([uninstall](uninstall.md)).

Kept per channel: the 5 newest backups, the newest one made under each of the last 3 game
builds, and the file from before StarOrg Codex; older ones are deleted after an apply. Each is
stored gzip-compressed (`global.ini.gz`, about a fifth of the 11 MB file); backups made by
older versions (plain `global.ini`) restore the same way.

## Settings backup

The plugin **Settings backup** (Settings > Add-ons > Plugins, experimental, off by default) keeps copies of what
you set up in the game, per channel, and puts them back: keybinds (`actionmaps.xml`), game settings,
exported control mappings, characters, ship power presets, `game.cfg` and `USER.cfg`. Everything else
the game keeps in its `user` folder is copied too. Never copied: your launcher sign-in, combat
recordings, performance captures and files over 16 MB. Turning it on takes the first copy.

- **When:** as the game starts, after it has closed, when the app starts (if the newest copy is more
  than a day old), with **Back up now**, and always before a restore. The first three have a switch
  under **Options**. The copies at game start and exit need Live telemetry to be streaming (its page,
  the bridge or another plugin that keeps it running): that is how the app sees the game.
- **Unchanged files make no new copy;** the newest copy's time moves to now.
- **Where to see them:** **Backups > Game settings**, newest first, each with its time, why it was
  taken, the game build and what changed since the copy before. Channels that share one `user` folder
  show one list for it. A copy taken before a restore is listed with the channel it was for and holds
  the shared folder too, so it says which channels putting it back changes.
- **Put a copy back:** close the game (it saves its settings when it closes). **Put this copy back**
  takes every file, **Choose files...** some of them, **Put into another channel...** takes, for
  example, your LIVE keybinds to PTU. A window shows which files are replaced and what you lose, and
  asks for a tick. Your files as they are now are copied first, and **Undo** in the message afterwards
  brings that copy up. Files the copy does not have stay as they are. A `USER.cfg` put back on a
  channel you set up stays exactly as it was in the copy; when it has no `g_language = english`
  line, the message (and Activity) says the enhanced text loads only after the next apply, which
  writes the line again.
- **Refused, with nothing changed:** while the game runs, when a file of the copy is damaged, when a
  link leads out of the game's folder (a `user/` folder that is itself a link, for example to
  another drive, is fine), when the first copy could not be made, or when the files changed
  while you were looking.
- **Also copy to a folder** (off by default): every new copy goes into a folder you pick as well, under
  this PC's name. The copies hold the names of your controllers, and a synced folder takes them to that
  service. A folder that is missing is skipped, with one line in Activity. A folder in the game or in
  one of the app's own folders (its data, settings or caches, which the app tidies by itself) is
  refused.
- **Kept:** the newest 20 per channel, the newest of each of the last 14 days, and for 30 days every
  copy taken before a restore. **Delete** removes one. Turning the plugin off keeps them all.

They are in `~/.local/share/starorg-codex/backups/settings/` (Windows: `%APPDATA%\StarOrg
Tools\Codex\data\backups\settings\`), plain files with a `copy.json` that lists them.

## Storage

Settings > Storage and help shows how much the app keeps and where:

| Area | Where (Linux; Windows: `%LOCALAPPDATA%\StarOrg Tools\Codex\cache\`) | Bound |
|---|---|---|
| Game data cache | `~/.cache/starorg-codex/<install>/<CHANNEL>/` | one entry per channel, gzip (LIVE about 3.8 MB) |
| WHERE TO GET datasets | `~/.cache/starorg-codex/mcp/<CHANNEL>/` | the last 2 builds per channel |
| UEX market data | `~/.cache/starorg-codex/mcp/uex/` | 3 files, replaced on download |
| Asset exports (Developer tools) | `~/.cache/starorg-codex/assets/` or your folder | 1 GB, least recently used first |
| Temporary extraction folders | `~/.cache/starorg-codex/work/` | removed after each read; leftovers older than an hour at the next start |
| Live telemetry schemas (experimental) | `~/.cache/starorg-codex/telemetry/` | the last 3 game builds, a few hundred KB each |
| Live telemetry recordings (experimental, Record sessions) | `~/.local/share/starorg-codex/telemetry/recordings/` (Windows: `%APPDATA%\StarOrg Tools\Codex\data\telemetry\recordings\`) | 20 files, 256 MB in all; not in the cache folder or its cap |
| Live telemetry session history (experimental, Shard history) | `~/.local/share/starorg-codex/telemetry/sessions/` (Windows: `%APPDATA%\StarOrg Tools\Codex\data\telemetry\sessions\`) | one file, 2000 rows and 2 MB; not in the cache folder or its cap; **Clear shard history** |
| Live telemetry mission history (experimental, Missions) | `~/.local/share/starorg-codex/telemetry/missions/` (Windows: `%APPDATA%\StarOrg Tools\Codex\data\telemetry\missions\`) | one file, 2000 rows and 1 MB; not in the cache folder or its cap; **Clear mission history** |
| Trade log (experimental, its plugin) | `~/.local/share/starorg-codex/telemetry/trades/` (Windows: `%APPDATA%\StarOrg Tools\Codex\data\telemetry\trades\`) | one file, 5000 trades and 2 MB; not in the cache folder or its cap; **Clear** on the Trade log page |
| Backups | `~/.local/share/starorg-codex/channels/<install>/<CHANNEL>/backups/`, and `~/.local/share/starorg-codex/backups/settings/` for [Settings backup](#settings-backup) | see [Backups](#backups-and-restore) |

**The cache folder's cap** (1 GB by default; `[storage] cache_max_mb` in `config.toml`):
after the app or the CLI writes to it (game data read, a dataset extracted, an asset export)
and at start, the least recently used goes first until it fits: asset exports, then folders
of older builds, then another channel's WHERE TO GET datasets. A channel's current game data,
anything used in the last 5 minutes, UEX files and backups are never removed by the cap, so it
can stay over when everything left is in use. Whatever goes is rebuilt when it is needed
again (a re-read of `Data.p4k`).

**Old game data caches** (WHERE TO GET datasets, `<cache>/mcp/<CHANNEL>/<build>-<id>/`) go by
themselves when the app or the CLI next reads game data, for the channels of the install it
reads: per channel the current build and the previous one stay (Developer tools' Diff compares
them); older builds go once unused for a day; another copy of the current build (a `Data.p4k`
from before a launcher Verify, or another install) goes once nobody used it for 7 days. The
folders of a channel that is no longer installed (an old PTU wave, a hotfix channel) never go by
themselves, since a reader of one install cannot tell them from another install's channel.
**Clean up old game data caches**, which knows every install, lists all of these folders with
their sizes and, after you confirm, removes the ones listed without waiting (what was used in
the last hour stays, and a folder that became old after the list was shown stays until the next
clean-up); Activity says what went. A folder another program is reading right now always stays,
and the UEX files, asset exports, live telemetry files and backups are never part of it. With no
game install found nothing is listed.

### Running two versions side by side

Two copies of the app (say the installed release, which the launch hooks run, and a test
build) share one cache folder by default. Each dataset there is stamped with the code that
wrote it and each copy only uses its own; copies whose code for a dataset is the same share
it. Since the version after 1.12.0 each copy keeps its own files beside the other's (and its own
WHERE TO GET lines), so after each has read game data once both stay ready; another copy's
files go once that copy has not used them for 7 days (its launch hooks count as use). An
update takes over the data the previous version read when the code that reads it is the same,
so it is not read again. A copy of 1.12.0 or earlier still keeps
one file per dataset: two such copies keep reading game data again for each other ("Game data
of LIVE needs reading again for this version", Activity says which dataset and why, and
"made by other code" when one removes the other's). **Read game data** in the copy you are
using fixes it for that copy. To keep them apart entirely, start the second copy with its own
cache folder:

```sh
STARORG_CACHE_DIR="$HOME/.cache/starorg-codex-test" ./starorg-codex-app   # Linux
```

```powershell
$env:STARORG_CACHE_DIR = "$env:LOCALAPPDATA\StarOrg Tools\Codex\cache-test"; & ".\starorg-codex-app.exe"   # Windows
```

Use a new, empty folder only for this: the app removes old things in its cache folder without
asking, so it takes a folder only when it is new or empty (it then writes a
`.starorg-codex-cache` file into it) or already holds that file. The path must be absolute (a
leading `~` is not expanded, so in a `.desktop` file or a shortcut write the full path). A
relative value, a drive or filesystem root, your home folder, a folder that holds the app's own
folders or sits in them, or a folder with other files in it is ignored: the default cache folder
is used, and Activity (at start), the diagnostics, Settings > Storage and help and the CLI say
the variable was ignored and why. Only the cache moves: settings, profiles, patches and backups
stay shared, and the window's own web storage stays where it was. The app, the CLI and the
launch hooks all follow the variable when it is set in their environment, so set it only for the
copy that should keep its own cache. Settings > Storage and help shows the folder and says it
was set this way, and so do the diagnostics.

The sizes (here and in Settings > Advanced > Asset cache) are measured once and kept while
the app runs. They are measured again after the app changes those folders (a read, apply,
import, restore, download or asset export; an asset preview; Clear, Browse, Reset or Move of
the asset cache; a backup made or deleted) and when you press **Measure again**. What another
program writes there (the MCP server, a launch hook, the CLI) shows within 5 minutes, or at
once with **Measure again**.

## CPU and time

The game usually runs while StarOrg Codex works, so nothing it does runs at full priority:

| Work | Priority (Linux nice; Windows workers) | Threads at most | Time |
|---|---|---|---|
| You started it: Apply, Read game data, Developer tools, `apply` or `build` in a terminal | below normal (nice 10; `BELOW_NORMAL`) | all cores but two, at most 8 | until done |
| Nobody waits for it: the launch hooks, their post-exit background job, WHERE TO GET datasets an MCP client asks for (app or `starorg-codex mcp`) | lowest (nice 19, which also puts disk reads at the lowest level; `IDLE`) | a quarter of the cores, at most 4 | hooks: their `--timeout`; the background job stops when the game starts ([linux: launch hooks](linux.md#launch-hooks)) |

The extraction workers (`extract-worker`, `mcp-extract-worker`, the Developer tools workers) get
the same priority and thread cap as the job that started them; the app's own window does not
slow down. `STARORG_THREADS=<n>` sets the thread cap for both rows (at least 1), and
`STARORG_PRIORITY=background` makes a CLI run from a script or timer (for example
`apply --all --if-stale`) a background one. On Windows the app and the CLI keep their own
priority class (only their workers are lowered); the thread cap applies everywhere.

## Reading game data

**Read game data** (Enhancements' preview, Shops, Commodities, Loot) reads the datasets the
screens and Where to get need into the dataset cache, `<cache>/mcp/<CHANNEL>/<build>-<id>/`,
once per game build. Each dataset is extracted from `Data.p4k` on this computer in a short-lived
worker, and stamped with the code that wrote it. After an app update only the datasets whose
extraction code changed are read again; the rest stay. The cache keeps the current build and
the previous one per channel (for Developer tools' Diff), and removes older builds and copies
written by other app versions once they go unused by itself; channels no longer installed go with **Clean up old game
data caches**. Activity says what it removed ([Storage](#storage)). When a screen says "Game
data of LIVE needs reading again for this version", the data is cached but another version of
StarOrg Codex read it (see [Running two versions side by side](#running-two-versions-side-by-side));
**Read game data** reads it for this one.

To save that work, while Settings > Game > *Download prebuilt game data from
voidput/sc-gamedata-dumps when it matches your game build* is on (the default), the app first
checks whether the public dumps repo has the **exact** build you have installed. If it does,
the datasets the app can use are downloaded instead of extracted, each checked by checksum and
shape; anything else (no such build yet, a check that fails, a dataset this app reads
differently, no network) is extracted from `Data.p4k` as before, so reading always works
offline. The game text is always read from `Data.p4k`; Where to get lines built from
downloaded datasets are the same build's data and can be applied. Turn the switch off and
datasets downloaded before are read from `Data.p4k` again. Activity shows per step what was
downloaded and what was read locally, for example `LIVE: Where to get data: downloaded
game-loot, game-item-sources (prebuilt 4.10.201.48085 r3-9a387f3b599e); read from Data.p4k:
game-item-tags`. Downloaded data is always used at once: once per app start, the app checks in
the background (one small request) whether the dumps repo published your build again (a fix,
`r4`), and if so the next read of those datasets downloads them again. Offline, or while that
download fails, the copies it has are used. Which
datasets can come from there: [mcp: prebuilt datasets](mcp.md#prebuilt-datasets). What is
sent: [privacy](privacy.md#network).

## Settings worth knowing

Settings has seven categories on the left, one shown at a time: **Game** (install, channels,
**Show older channels**, launch hooks, game data), **LAN view** (a phone or tablet), **Look and window**, **Online and
privacy** (every download switch, StarOrg Tools, and a count of what is on), **Add-ons**
([Plugins](#plugins), [content packs](content-packs.md)), **Storage and
help** (storage, diagnostics) and **Advanced** (the command line; Developer mode is now the
[Developer tools](#developer-tools) plugin, under Add-ons). The list is a
tree: the arrow beside a category shows its sections, and a section takes you to it on that
category's page; the section in view is marked. Under Add-ons, **Plugins** is a branch of its own:
each plugin is under the one it needs, with a mark for on, off or needs attention, and opens its
own page. Which
categories are open is kept for the next start. With the keyboard: Up and Down move, Right
opens a category or steps into it, Left closes it or steps back up, Home and End, Enter opens.
**Find a setting** ("/" jumps to it) searches them all and takes you to the row. Each switch has
one sentence; the rest sits behind **Details**. Paths, ids and raw codes show with **Show internal
names** on; developer-only settings show only while [Developer tools](#developer-tools) is on (a card
says how many it hides). Changes save as you make them.

- **Look and window > Appearance:** dark (default) or light theme, accent colour, **Ship maker**
  ([below](#ship-maker-theme)), palette, [Interface size](#interface-size-and-narrow-windows),
  **Reduce effects** and **Show internal names** (off): ids, class names, file paths and raw codes
  beside the readable names, such as a backup's id, a patch's id, an item's class name or the
  folder the app reads. Display only. A settings file from before 2.1 starts with it as Developer
  mode was, since Developer mode showed them then (`show_internal_names` under `appearance` in
  `app.json`).
- **Window and tray:** four switches, all off by default. *Start StarOrg Codex when the PC starts*
  shows what your system has now, also when its entry starts another copy of the app or was switched
  off in the system; where the entry is: [Linux](linux.md#start-with-the-pc),
  [Windows](windows.md#start-with-the-pc). *Close to tray* (closing hides the
  window instead of quitting), *Minimize to tray* and *Start minimized* (the app starts without
  showing its window: *In the tray*, or *On the taskbar*). While one of the last three needs it, the app has an icon in the system tray: click it to
  show or hide the window (on Linux any click opens its menu), or use its menu: *Show StarOrg
  Codex*, *Game overlay* or *Quit*. While the game overlay is on, the app also has the icon, even
  with these switches off; closing the window still quits then. *Game overlay* shows and
  hides the overlay over the game, like the command on its page; it is ticked while the overlay
  is not hidden by you, greyed as *Game overlay (waiting for the game)* while the game is not
  running, and as *Game overlay (off in the app)* when its switch is off: the tray never turns
  it on. It is greyed with the reason too while a click could show nothing: no overlay chosen, Live
  telemetry off, a missing library, a desktop that cannot show it, or an overlay that failed. Starting the app with `--minimized` (for example from a shortcut of your own)
  starts it that way once, whatever the switch says. Stored as `[window]` in `config.toml`
  (`close_to_tray`, `minimize_to_tray`, `start_minimized`, `start_to_taskbar`). Linux needs
  `libayatana-appindicator3` (or `libappindicator3`) and a panel that shows tray icons; on
  GNOME that is the AppIndicator extension. Without them Settings says "No system tray found
  on this desktop", close quits, minimize uses the taskbar and *Start minimized* starts
  minimized to the taskbar, so the window is never out of reach. On Wayland a desktop may not
  report minimizing, and then *Minimize to tray* leaves the window in the taskbar.
- **Online and privacy:** every switch is off by default: *Check for updates* ([updates](updates.md)),
  *Connect StarOrg Tools*, *Download UEX market prices*. With them and *Game > Download
  prebuilt game data* off the app makes no network request. In the Microsoft Store version
  *Check for updates* never asks GitHub: it asks the Microsoft Store, through Windows, whether an
  update is waiting, and then shows "An update is waiting in the Microsoft Store." with **Open
  Microsoft Store**; the Store installs it ([updates](updates.md#microsoft-store-build)).
- **Game > Download prebuilt game data from voidput/sc-gamedata-dumps when it matches your
  game build** (on by default): see [Reading game data](#reading-game-data).
- **Download UEX market prices:** **Fetch now** downloads where items are sold and what
  commodity kiosks pay (UEX Corp, player-reported) from `api.uexcorp.space` into the UEX folder
  (`<cache>/mcp/uex`: `uex-item-prices.json`, `uex-commodity-prices.json`, `uex-terminals.json`),
  for the Buy and Sell lines of Where to get, the Shops and Commodities screens, the Explorer Sources card and
  the MCP shop tools. All three are public, so a token is optional; to use yours, sign in at
  uexcorp.space -> My Apps, paste the token and press Save. It is kept in the system keyring
  (or a private file when there is none),
  never shown again and sent only to `api.uexcorp.space`. **Remove** deletes it. Apply again
  after a fetch.
- **Launch hooks** (Linux): install, update or remove the LUG Helper hook blocks. The block
  calls the `starorg-codex` found on `PATH` by its absolute path ([linux: launch
  hooks](linux.md#launch-hooks)). A block from before version 0.3 shows as *Old block*: press
  **Remove hooks**, then install them again.
- **Add-ons > Plugins > Developer tools** (off; Developer mode before 2.1): adds the Dev group
  ([below](#developer-tools)). Its page has the **Memory limit**, which caps each Developer tools
  and MCP worker (default 5 GB or half the RAM, minimum 1.5 GB; a worker stops at 90% of it; the
  Local MCP server's page shows it too), the **Asset cache**: where
  decoded sounds, exported models and previews go (1 GB, Clear, or a folder you choose), and two
  options: **Model exports** and **Sound exports**.
- **Storage:** what the app keeps on this PC, per area, and the cache folder's cap
  ([below](#storage)); with Developer tools on, **Clear asset cache** (refused while an export runs).
- **Add-ons > Plugins > Local MCP server** (experimental, off): read-only game data tools for
  Claude Code or Claude Desktop ([mcp](mcp.md)): where to get an item, crafting recipes, Wikelo's
  trades, contracts, what a patch changed. Its page holds the switch and, while it runs,
  the address, token, **How to connect** and the memory limit of its workers. **Let an assistant
  draft cockpit designs** (off) is there with the server off too, see
  [Drafts from your assistant](#drafts-from-your-assistant).
- **Add-ons > Plugins > Live telemetry** (experimental, off): your vitals, ship and shields while
  you play, from the game's own local service, for 5.0 builds ([below](#live-telemetry));
  Record sessions, Read Game.log events, People, Shard history and Notifications are more
  choices there, each off.
- **Diagnostics** (Activity): a report with user names and home paths replaced, for bug reports.

### What is new in 2.0

After an update from 1.x, Home shows **What is new in 2.0** once: five lines, each with a link to
the place. **Close** puts it away for good. A new install never shows it.

### Plugins

**Settings > Add-ons > Plugins** lists what runs inside the app as plugins: **Live
telemetry**, the **Telemetry bridge**, the **Local MCP server**, **Virpil LEDs** (device
lights, [Devices](#devices-experimental); "Not in this version" in a build without device
support), **Joystick slots**
([Joysticks](#joysticks-experimental)), **Navigation**, **Settings backup**
([Settings backup](#settings-backup)), **Trade log**
([below](#trade-log-experimental)), **Developer tools**
([below](#developer-tools)) and **Dumper's Repo** ([upload](#upload-to-dumpers-repo)). All of them are part of the app ("Built-in"); nothing is downloaded.
The list has two groups: **StarOrg**, the app's own (they use the game's files, this PC or
StarOrg's own services), and **Other services and makers**, the ones that work with a service or
hardware StarOrg does not run (Dumper's Repo, Virpil LEDs). Each group says how many of its
plugins are on. The switches are saved in the same place as
before (`config.toml`: `[experimental] telemetry`, `[bridge] enabled`; `app.json`: Developer
mode and Dumper's Repo's `network.dumpers`; the MCP server's switch is never saved: it is off at every start). Turning on the MCP
server or Developer tools first notes the memory their workers use.

**Options.** A plugin can have a few switches of its own under its main one, shown as
**Options** on its page while it is on, such as Developer tools' **Model exports**. They are
kept in `config.toml` under `[plugins."<plugin id>"]` and never start or stop the plugin.

**Cockpit content.** In a build that can install plugins, one may bring themes, widgets, screens and
overlay templates. While it is on they are in the designer's lists under **Plugin: <name>**. An
overlay is used as a copy of your own; a screen can also be opened as it is. Off or uninstalled, a design that uses its widget keeps the
place and says what is missing ([private plugins](private-plugins.md)).

A plugin that is **off** is its switch and one line. Everything else of it is gone from the app, or
is one line such as "Telemetry bridge is off." with a link to that switch. Turn it **on** and its
page shows its state and its own settings, as closed parts with a line each that says what is set;
only a part that needs something is open. **What it may do** lists what it needs, what uses it, its
id and version. A plugin that needs another sits under it; while that one is off it is dimmed and
says "Needs Live telemetry" with a link, and keeps its own switch as you set it.

A row is in one of five states:

- **Off**: its switch is off.
- **On**: it runs (with a line such as "Streaming" or "Listening on port 8765"). Live telemetry
  can be on while the game is closed; it reads "Idle: nothing is using the stream" until
  something needs it.
- **Waiting**: its switch is on but it cannot run yet, with the reason: "Waiting for Live
  telemetry: pick a channel.", "Waiting for Live telemetry, which is off.", or its own reason
  ("Port 8765 is in use.") with a link to where you fix it.
- **Stopped**: it stopped after an error, with the error and **Try again**. It never restarts
  by itself.
- **Not in this version**: the plugin is not part of this build; its switch cannot be used.

**Telemetry relay.** Not in this list since 2.3, and nothing of it runs
([what happens to your settings](#share-with-a-relay)). In 2.0 to 2.2 its switch puts the relay into the app and never starts sharing. Off (the
default, also after an update from 1.x), nothing of the relay runs, shows or reads your keyring. On,
its page shows the relay panel ([above](#share-with-a-relay)): the relay and room, the sign-in,
what is sent, and **Start sharing** / **Stop sharing**. Starting asks first, naming the relay, the data and who can read it.
Turning the plugin off while it shares asks too, stops at once and keeps the address, room, sign-in
and choices. Another address stops sharing until you start it again. If sharing was on in 1.x, the
page and Team relay ask "Start it again?" once. **Sign out** stops sharing; signing in again
does not start it.

**Pausing.** Turning off a plugin others need asks first ("Turn off Live telemetry? This also
pauses: Telemetry bridge."). Paused plugins keep their switches and start again by themselves
when the plugin they need is back on. Turning Live telemetry off removes its line from
`USER.cfg`, as its own switch always did. Turning Live telemetry on from the list opens its
setup, because it needs a game channel. Turning on a plugin whose provider is off saves its
switch and offers that setup.

**Plugins from a file** (not in the Microsoft Store version). A plugin that you or somebody else made
and signed. StarOrg has not checked it and cannot stop it: only install one from somebody you trust.
[Plugins from a file](private-plugins.md) shows how to install one, and how to make your own.

- **Install from a file** opens your system's file dialog for a `.starorg` or `.zip` file, then a
  review: who signed it, each thing it asks for, and what it may read of the game's log, which you
  pick. Your system asks before anything is installed. Two such plugins fit. A new one is off until
  you switch it on.
- The first plugin of a maker is marked **New maker**, with the fingerprint of their key to compare
  with the one the maker gives you. Your yes puts them on **Makers you trust**; a no stores nothing.
- **Makers you trust** has room for four. **Add a maker by hand** takes the text of a `.pub` file, for a
  plugin file that does not bring it.
- They are called Private plugin 1 and 2, with the maker's name from your list. No text of the plugin's own is
  shown but its id and, in quotes, the names of its links and buttons.
- Each has a page, also while it is off: its state and what to do about it, **Connect** and
  **Disconnect** when it signs in somewhere, its options, what it may read of the log, what it has
  saved and the most its database may take, what it was allowed, **Update from a file** and
  **Uninstall**. Uninstall asks whether to keep or delete what it saved; what was kept is listed
  under **Data of removed plugins**.
- **Sharing**, an option that is off at first, tells the plugin whether you want it to send
  anything. What holds a plugin back is its own switch and what you allowed.
- **Links**: a website or another program can open a link for a plugin
  (`starorg-codex://plugin/<plugin id>/<link>`). The app comes forward and asks you, with the plugin,
  what it calls the link, and every value in it. The buttons stand below the last value: scroll down
  to them when there are many. The plugin gets nothing before you say yes. **Always
  allow this link** is offered only for a link that shows the plugin's page and nothing else; **Ask
  me again** under **Links** on that page takes it back. For a plugin that is off, or that you do not
  have, nothing is done.
- **Links** on the plugin's page also has the plugin's buttons, each with the address or the screen
  it opens. Only your press opens one.
- **Remove** at a maker also uninstalls their plugins.
- They need your system's password store (GNOME Keyring, KWallet, Windows Credential Manager). While
  it is locked they wait, and nothing else does. Closed its question? **Try again** asks it once more.
- **The list of installed plugins does not read** stops every such plugin; **Remove all sandboxed
  plugins** beside it is the way out.

**Show activity** lists what plugins did in this run of the app (started, stopped, a refused
request, a key press), by plugin id with counts. It is kept in memory only, and the diagnostics
report adds the states and counts.

## Interface size and narrow windows

**Settings > Look and window > Interface size** makes the whole window larger or smaller: 80%,
90%, 100% (default), 110%, 125%, 150%, 175% or 200%. It changes at once, no restart, and is
remembered (`ui_scale` under `appearance` in `app.json`; an older file without it means 100%).
From anywhere: **Ctrl+=** larger, **Ctrl+-** smaller, **Ctrl+0** back to 100%,
or type "interface" in the command palette (Ctrl+K). It zooms the app's own web view, so
everything scales together; a larger size leaves less room, and the narrow layouts below take
over sooner.

The window can be as small as 520 x 480, for a portrait monitor or a column beside the game:

- **Narrow window** (under 768 px at the current size): the sidebar becomes a row of icons
  (each says its name on hover and to screen readers; Sharing opens the pages under it as a
  menu). The expand button opens it over the page
  until you pick a screen, press Escape or click beside it; your sidebar width for wide windows
  stays as you set it. The header drops the page description and wraps its buttons; the footer
  keeps the link icons and the build.
- **Live telemetry on a tall window** (portrait): the cockpit stacks into one column with larger
  numbers, and the waiting screen uses more of the height.
- **Live telemetry on a very wide page** (1500 px of content and up, at the current size): the
  flight and pilot columns get more room, the four ship gauges sit in one row, and Actions takes
  the wider half of its row.
- Some Developer tools screens (Datasets, Diff, Explorer, Files) are side-by-side panes made for
  a wide window; give them a wider window or a smaller interface size.

## Developer tools

For players who want to look things up in the game data. Read only on the game. A built-in
plugin, off by default: **Settings -> Add-ons -> Plugins -> Developer tools** (Developer mode
before 2.1; the switch is the same and stays as you had it). Turning it on first shows the memory
its workers can use. While it is off, Explorer, Datasets, Diff and Files are gone from the
sidebar, and so are the developer-only settings.

Two options on its page, off by default: **Model exports** (Export model… in the Explorer, Export
.glb in the Model tab) and **Sound exports** (Export sounds… in the Explorer's Sounds and audio
trigger panels). Their buttons show only while the option is on; playing sounds and viewing
models need neither. Turning on Model exports shows the memory an export can use. If you had
Developer mode on before 2.1, both start on.

- **Explorer:** the item finder (sections such as Ships & vehicles, Ship weapons, Armor & clothing;
  search with prefixes like `type:cooler maker:alpha`, typo-tolerant; quick filters such as
  *Player-usable*, *Has model*, *Has sounds*; grouping and compare), the record's data with
  readable references, its sounds (play or export) and **Export model** (GLB; with the
  **Print shell** preset optionally an STL and, experimental, a 3MF for slicers such as
  PrusaSlicer, Bambu Studio and Cura, in real size in metres and Z-up). **Save as…** asks where
  the GLB goes; the STL and 3MF are written next to it with the same name. The 3MF is
  experimental: the mesh is the game's, not made for printing, so it may need repair in the
  slicer.
  With an STL or 3MF on, **3D print (experimental)** offers print processing of those files
  (the GLB stays as exported). All are off by default and experimental, and the result may
  still need repair in the slicer; the model always sits on the bed (lowest point at z 0,
  centred on x/y). Notes after the export say what each step did.
  - **Size**: longest side in mm or 1:N; a model larger than the bed (remembered) is turned
    90 degrees when that fits, else **shrink to the bed** or a note.
  - **Leave out tiny parts**: loose parts whose bounding-box diagonal is under the size.
  - **Solid** (0.1, 0.2 or 0.4 mm voxels; needs a size): rebuilds the model as one closed,
    watertight solid. Then optionally **thicken** thin parts, **hollow** (wall and drain hole),
    **split to fit the bed** (one STL per part, side by side, with 2 mm alignment pin holes)
    and **peg holes** (across the split cuts, plus a stand hole underneath).
  - **Multicolor**: hull, glass and engine as separate coloured parts of one 3MF object (from
    the node names, so a canopy frame may come out as glass); pick a filament per part.
  - **Simplify** to about N triangles; a solid is millions of triangles without it.
  - **No weapons**: guns, gimbals, missiles, mining lasers and tractor beams left out (changes
    the GLB too).
  CLI: the same flags on `dev export-model --preset print`, and `dev print-glb` for a GLB you
  already have.
  Trial, command line only: `dev deckmap <ship> --out <folder> --svg` cuts a ship's inside
  into decks by floor height and writes a JSON (decks, their outlines, doors, beds, seats,
  terminals and other markers, component places) and one picture per deck, with the time
  taken and the memory used. A big ship needs several GB: close the game first. See the
  [ship deck map](plans/specs/ship-deck-map.md) spec.
  A **Full** export can wear any paint the ship has (**Paint**, listed with their in-game names;
  default: the one fitted) and can include **Layer materials (experimental)**, the textures of
  each material's layers (bigger files; some surfaces may look wrong).
  The record's **Data** tab has two views, and the one you pick is remembered. **Readable**
  (the default) shows the fields in sections with plain names ("Max health" for `maxHealth`):
  numbers with their unit, Yes/No, references as links to the record they name, `@keys` as
  their text (click to open it in Strings). DataCore's wrappers (`_RecordValue_`, `_Type_`)
  are left out; a section's type is the grey text beside its title. Empty values (none, blank,
  no text) are hidden until **Show empty**, right-click copies a field's raw value, and
  **Show IDs** puts the raw key and value beside each field. **Raw** is the JSON tree as
  stored, for exact keys and values.
  Ships, weapons and missiles also get a **Combat** card at the top of the Data tab (in both
  views), once the build's game data has been read: a ship's total weapon DPS and its stock
  guns (size, count, mount or turret, DPS each and in total) and missiles (rack, damage), with
  a total row; a weapon's DPS, alpha, fire rate, range, projectile speed, ammo, power, heat
  and EM/IR, plus its fire modes; a missile's damage, lock range and lock time. Names link to
  their record. Click the title to fold the card away; it stays folded until you open it again.
  Items, commodities and ores also get a **Sources** card, closed until you open it. For an
  item it first lists the shops that sell it, cheapest first, with the location, the price and
  the day the price was last confirmed (flagged when older than 30 days). Shop stock is in no
  game file, so these are UEX (player-reported) prices: turn on Settings > Online and privacy >
  *Download UEX market prices* and press **Fetch now**, or put `uex-item-prices.json` and
  `uex-terminals.json` in the folder the card names (`<cache>/mcp/uex`). Without them the card
  says so. For a commodity or resource (or a cargo box holding one, or a rock whose ore UEX
  lists) a **Sell** section follows: the 3 commodity kiosks that pay most, with the location,
  the price per SCU, the day it was last confirmed and the day the prices were fetched, from
  `uex-commodity-prices.json` in the same folder. It then lists
  the loot containers that can hold the item, one row per area: the place, the container, what
  it is for (Weapons, Armour...), its size and rarity, and rough odds per box. It also lists
  the loot tables that roll the item but that no container uses (enemies, bosses). For an
  ore it lists where the ore is mined:
  - the bodies and belts whose spawn tables roll a rock that holds it, with the mining kind
    (ship, vehicle or hand), the tier and a spawn weight (a rock that lists the ore in two
    parts of its composition counts once per spawn group, as the record gives it);
  - the spots in caves, asteroid bases and events that place such a rock;
  - the quality it comes in: the range it rolls in and where most rolls land, places with
    their own curve (Pyro System), and the values the game actually shows. A roll snaps to
    one of a few shown values (Aphorite rolled anywhere in 201–399 shows as 348), each with
    an estimated share. The share is an estimate: the game files give the curve's numbers but
    not how the game samples it.

  Some ores, such as Sadaryx, are in no body's spawn table. They come only from those spots:
  for Sadaryx, the Rock Cracker in Nyx. The first time you open the card for a build, the app
  reads the loot and mining data from Data.p4k, which takes a minute or two and about 1.3 GB
  of memory. That data is cached and shared with the MCP server. The odds assume an even pick
  inside a loot pool, which the game data does not state.

  Every record has a **Referenced by** card, closed until you open it: the records that name this
  one, 50 at a time, each with the field that does. Click one to open it; Alt+Left goes back. The
  first one per session reads every record of the build, so it takes a moment.
- **Datasets:** the game data as tables, with group trees; also any folder of JSON files.
- **Diff:** compare two builds, two dataset folders, or an old LIVE build against a new one;
  or compare a channel's current build with the previous one the app read (kept in the cache).
  The result is one tree, dataset › table › group › changed record, each with +added,
  −removed and ~changed counts; unchanged tables fold into one line per dataset. Pick a record
  to see its field changes on the right (a drawer on a narrow window). Search finds tables and
  records by name or id ("/" jumps to it), the chips keep added, removed or changed, and
  **Summary** shows the per-table counts as a table. The arrow keys walk the tree; F6 moves
  between the panes. Channels hidden as older than LIVE are not offered as A or B.
  That previous build is listed as "<CHANNEL> <version> (cached)" right after the channel's
  build, newest first, and Diff starts with it as **A** and the current build as **B**; only
  the datasets both have are compared, so after a game update use WHERE TO GET once on the
  new build first. It holds the WHERE TO GET datasets that were extracted for it (the last 2 builds per channel are
  kept, see [Storage](#storage)); it is read only and never extracted into, and a build whose
  cache was cut short shows on Datasets with the reason. To compare LIVE builds: turn on Settings > Online and privacy > **Download published LIVE builds for
  Diff**, open **Diff**, and pick the older build as **A** and the newer one as **B**: the
  published builds not downloaded yet are at the end of both lists ("LIVE <version> ·
  published, download"), and picking one downloads it first (about 20-25 MB each, from
  github.com/voidput/sc-gamedata-dumps, checked by checksum; a download drops the comparison
  on screen). Then press **Compare**. **Download** next to a build under **Published LIVE
  builds** on **Datasets** does the same. Downloaded builds are listed as "LIVE <version>" and
  stay usable with the switch off; the trash button on Datasets deletes one. The list from
  GitHub is kept for 15 minutes, so opening Datasets or Diff again or switching channel asks
  GitHub nothing; the refresh button next to **Published LIVE builds** asks again now. Applying never uses them: it always reads
  `Data.p4k` on this computer.
  When the two sides read a dataset in two different ways (a newer data format that fixes how
  some values are read), records that differ only by that fix count as unchanged, and a line
  under **Compare** says how many there are and why ("N records differ only by a data
  correction ..."). Records with a real change besides are still listed, with the real change
  only. None of today's builds need this; it is ready for the ship boost fix.
- **Files:** browse `Data.p4k`, preview textures and text, extract files. Long folders and
  searches scroll smoothly (only the rows in view are drawn); so does the Diff tree.

Explorer and Files read `Data.p4k` in a separate process that uses about 0.5-1 GB of memory
while open. Opening either screen does not start it: press **Open game data**. After that,
coming back to the screen (for the same channel, until the app closes) opens it again by itself,
and so does a hand-off such as Ctrl+K **Find record…** or **Open owning record**. Closing the
asset browser by hand (the power button on Files) makes Files ask again next time.

Exports are for your own use; the game's assets belong to Cloud Imperium. CLI: `starorg-codex dev`.

## Command line quick reference

The `starorg-codex` CLI shares settings, backups and caches with the app. `--help` on any
command lists its options; `--json` gives one JSON object for scripts.

| Command | Does |
|---|---|
| `channels` | List installs and channels with branch, game version and change number |
| `setup --channel LIVE --preset recommended --yes` | Set up a channel with a starting profile; `--yes` is the consent to write (without it, setup only says what it would do, exit 6) |
| `apply --channel LIVE` / `apply --all --if-stale` | Build and apply; `--dry-run` writes nothing |
| `status` | Applied, Stale, Changed by another tool, or Not applied, per channel |
| `remove --all` | Back to stock |
| `backups --channel LIVE` / `restore --channel LIVE --backup <id>` | List and restore backups |
| `patches --channel LIVE` | Patches and their outcome |
| `patches repos [add\|remove\|enable\|disable\|accept]` / `patches check <dir> [--strings <file>]` | Patch repositories ([Patches](#patch-repositories)); `check` validates a repository folder, and with `--strings` tries every patch against the game's text |
| `blueprints scan\|characters\|list\|use\|import\|reimport\|rescan\|reset` | Owned blueprints per character |
| `fleet import\|list\|match\|clear` | Fleet for ship order and names |
| `hook install\|uninstall\|status` | LUG Helper launch hooks (Linux) |
| `sync` | StarOrg Tools environment and what to sync (the CLI itself never connects) |
| `doctor` | Installs, paths, casing, other tools' traces; changes nothing |
| `dev` | Records, type exports, game files, models and sounds |
| `mcp` | Experimental local MCP server on stdin/stdout; `--http` serves it on 127.0.0.1 until stopped, `--setup-prompt` prints a prompt that has Claude Code connect itself, `--online` answers without a game install from the published dumps and adds UEX and wiki tools ([mcp](mcp.md#standalone-mode---online)) |
| `build`, `gamedata`, `version` | Write the output or the game data to a file; version details |

## Troubleshooting

| Symptom | Where to look |
|---|---|
| No install found, Wine prefix, `PATH`, AppImage, blank window, hooks | [linux: troubleshooting](linux.md#troubleshooting) |
| SmartScreen, elevated, `icacls`, file locks, WebView2 | [windows: troubleshooting](windows.md#troubleshooting) |
| In-game text unchanged | The game reads the file only at start: restart it. `USER.cfg` must have `g_language = english` |
| No `[Owned]` markers, or a character twice | Blueprints > Character for [Owned] tags and Fix owned blueprints; then apply |
| Update check says it can't see releases | [updates](updates.md) |
| Developer tools or MCP refuses a dataset (memory) | Settings > Add-ons > Plugins > Developer tools > Memory limit ([mcp: memory limit](mcp.md#memory-limit)) |
| Alert sounds stop now and then, or the first one after start is silent | Sound starts again on its own when a window gets focus, is shown again, or the headset changes; a click or key in the app also starts it. With the display window playing, the main window takes over while the display's sound has not started. Still silent: check Mute, Critical alerts only and the volumes, then Test a rule |

Still stuck: the [Discord server](https://discord.gg/GCkYhbFYNq) or an
[issue](https://github.com/voidput/starorg-codex/issues), with the diagnostics report attached.
