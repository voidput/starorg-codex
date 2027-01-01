---
title: "Designer: your own panels, looks and screens for Live telemetry"
tags: [docs]
updated: 2027-01-01
---

# Designer: your own panels, looks and screens for Live telemetry

The Designer makes the displays you put on a second screen: **panels** (elements bound to live
values), **looks** (how they are drawn) and **screen designs** (pages of panels for one screen:
a second monitor either way up, a wide touch strip, a tablet, a phone). **Cockpit view** shows a
design live in the main window; **Cockpits** opens it in a display window of its own or on a phone.

Written from the code: `app/src/components/screens/DesignerScreen.svelte`,
`CockpitViewScreen.svelte`, `app/src/components/designer/` and the pure modules in
`app/src/lib/designer/` (`editor.ts`, `ruleEdit.ts`, `history.ts`, `designs.ts`, `share.ts`,
`lookEdit.ts`, `catalog.ts`, `viewer.ts`). The design is in
[the panel designer spec](plans/specs/v2-panel-designer.md).

## Where it is

Sidebar, group Overlays & screens (shown while Live telemetry is on): the **Designer** first and
**Cockpits** last. The
Live telemetry page's Now tab has a **Your own cockpits** card with both, and your designs one
press away.

Values and words are drawn larger on a larger screen, so a page reads from where you sit: as the
look says up to a tablet, about one and a half times that on a second monitor or a wide strip. In a
small place words shrink to 11 px before they are cut, and a number keeps its name as long as it can.

Everything you make is saved in `cockpit-layouts.json` beside the app's settings (`app.json`),
read and written by the app only. Panels hold signal names and action names, nothing about you.
Items made by a newer version are kept in the file untouched (the Designer says how many). A
file that cannot be read is named in the Designer; the first save keeps it beside `app.json` as
`cockpit-layouts.damaged-<time>.json` and starts a new one, keeping earlier copies.

## Panels

The Panels tab lists your panels, those of your content packs and the built-in ones, each drawn small,
in groups that fold, with a search, an order and filters ([Finding a panel](#finding-a-panel)). It
starts by where they come from: yours first, then each pack's, then the built-in ones by what they are
for (on foot, flight, ship systems, combat, quantum, missions, controls, status). Built-in panels are read-only: open one to
look at it, or **Duplicate** it and change the copy. Yours can be edited, duplicated, shared and
deleted (a toast offers **Undo**).

### Finding a panel

The Panels tab and the **Panels** column of the screen design editor have the same controls; the
column of the overlay editor has the search, the groups and the order.

- **Search panels** finds a panel by its name or its group. Every word you type must match, in any
  case, without accents. Esc or the cross clears it.
- **Group by**: *What it shows* sorts every panel, yours and your packs' too, into the built-in groups
  (Flight, On foot, Combat, ...); *Where from* puts yours, each pack's and the built-in ones apart;
  *No groups* is one list. Click a group's name to fold it.
- **Sort by**, within each group: *Name* ("Panel 2" before "Panel 10"), *Size* (the largest on a page
  first) or *As listed*. There is no "newest": the app keeps no date for a panel.
- **Filters**: **Yours**, **Built-in**, **Packs** (when you have some; plugins' panels too) and, in the
  editor, **Not on this page**. In the column they are behind the button at the end of the row. A line
  says how many panels are left ("12 of 170 panels"), and **Show all** brings the others back.
- In the editor, **2×** on a row means the page has that panel twice.

What you pick and fold is remembered on this PC, for each place by itself. It is for finding only: no
panel, design or shared file has any of it.

*What it shows* is worked out from what a panel draws: its values, its keys and its elements, in
stacks and in every arrangement. When two thirds of it belong to one subject, the panel is in that
group; otherwise it is under **Mixed**, and under **Other** when nothing says what it is about (only
words, or a plugin's values). A panel's name plays no part. Panels shown only in ground vehicles are under
Ground vehicle, those shown only while mining or salvaging under Mining. A built-in panel stays in its
own group; your copy of one from Dashboard rows or New instruments goes where its content belongs.

### The panel editor

The panel editor has three columns:

- **Catalogue** (left). *Signals*: every value the game sends that a panel may show, by family,
  with its type and the value it reads now. *Elements*: the 43 kinds in seven groups, each with a
  drawn sample: values, instruments, navigation, controls, and words and logic (see below). Click one to add it at the first free place, or drag it onto the canvas. A signal
  becomes the element that suits it (a level a bar, a state a lamp, a heading a tape); an
  element is added without a signal and asks for one.
- **Canvas** (centre): the panel at its real size on the screen you pick, scaled to fit, over
  its 24 by 24 grid. Drag an element to move it, drag a side or corner to
  resize: its neighbours make room, and it stops where they have no more to give; a move onto another
  element snaps back. The bar under the canvas makes it taller or lower (double-click: fit the window),
  **Wide canvas** gives it the whole width; both are kept, for the screen and overlay editors too. With the keyboard: Tab to an element, arrows move it one cell, Shift and
  arrows resize, Delete removes it, Escape lets go. Ctrl+Z and Ctrl+Shift+Z (or Ctrl+Y) undo and
  redo, 50 steps. Under the canvas: what drives the drawing (sample data for a chosen activity,
  or live data; the look; the screen; touch, pointer or view only), the element list (select and
  reorder without dragging), the issues, and a preview in the chosen look or in every look.
- **Inspector** (right): for the selected element its signal (picked from a searchable list of
  the signals it can draw), "Draw as", label, unit, format, tones, its own fields, **Text size** (the
  look's, large or very large: for the value a panel is about), **Show when**
  (conditions on signals, "all of" or "any of", 4 levels and 16 conditions at most) and its
  place as numbers. A lamp or a readout of a state can say each state in your own words. With nothing selected: the panel's name, title, sizes on a page, the
  activities it is shown in and, ticked, the seats it is for (Pilot, Gunner, Crew): a panel for
  the pilot's seat says "Pilot seat only" to a gunner or a passenger instead of its keys and
  numbers. While the game does not say the seat, or on a replay, it shows.
  The ready-made screens have a page for each seat that needs one (Passenger, Gunner, Aboard),
  picked by the page logic from the seat; `seatdesigns.test.ts` keeps every page they show a seat
  to at most one "seat only" panel.

**Where it shows** lists this window, the cockpit display, a phone or tablet and the stream
overlay, and why a surface leaves the panel (or part of it) out.

**Arrangements.** Above the canvas: Default and one per screen shape (strip, wide, desk, tall,
column). A shape is *automatic* (it draws the default arrangement) until you **Customise** it;
**Reset to automatic** removes its own.

**Buttons** press nothing while you design. A button's action is picked from the game's own list
(or the actions the app knows while the game is not answering); dangerous actions are marked and
take a second click to choose, and they always ask before they press, naming the real action.
A label that says something other than the action is shown with both.

**Save** waits while an issue would drop an element (an element with no signal, a button with no
action, an empty lamp row). If another window saved the same panel since you opened it, you are
asked whether to write yours over it or keep theirs.

### Instruments

- **Rings and bars**: two to six levels in one element, as rings inside each other, rings side by
  side or upright bars. Where the cell is too small it lists name, value and a small bar instead.
- **Dial**: a round scale with a needle, limits, coloured parts (from the tones) and an optional
  second mark for a peak.
- **Steps**: up to eight phases, the one you are in lit; "fill the ones before it" for phases that
  follow each other.
- **Progress**: how much of a goal is done, as a ring or a thick bar, with the time left. The goal is
  the signal's own range, a number, or another signal (3 of 4 objectives).
- **Chart**: one to three signals of one unit over the last 30 seconds to an hour, with limits.
- **Banner**: one large message, the first of up to six whose rule holds, and quiet words when none does.
- **Clock**: this PC's time, UTC, or how long the session has run.
- **Ship diagram**: the ship seen from above with its shield faces, its hull as the fill and up to six
  warnings.

- **Logbook**: one list from your own log. *Steps of the followed contract* (done, now, in progress, open,
  failed or withdrawn, each with a sign and a word), *Open contracts*, *Cooldowns*, *Earlier sessions* or *Totals*.
  Ready-made panels: **Contract steps**, **Open contracts**, **Cooldowns by contract**, **Earlier sessions**
  and **Totals**, under Missions. A list grows with its panel, a long name takes two lines before it is cut,
  and the cooldowns say on top when the next one is ready: "about" for an estimate, "within" for the latest time.

The logbook needs "Read Game.log events" with "Missions" or "Shard history", and says which one is off.
What it cannot know it does not guess: the game names a step only once it comes up and never says which
is next, so "1 of 3 done" is shown only with the game's own total from the live link, and otherwise "1 done so
far". A time left exists for the followed contract only. An earlier session shows a dash for its contracts when
they were not counted (before the oldest contract kept, before a Clear, or with Missions off), and Totals gives a
counter its own date when it began on another day. Deaths and ships lost are counted for the
running session only. No list shows money. It names contracts, so it is drawn in this PC's windows only: a
paired device leaves such a panel out (the others take its room), a stream and the game overlay leave out
the part, and a window with **Place and destination** off shows "Contract 1" and "Step 2" in place of the names.

Distances show metres below 10 km, then km, Mm and Gm with three figures. An empty gauge keeps its
start mark and its scale marks, so 0 % does not look like nothing.

### Controls

**One press sends one action.** There are no sequences, macros, timers or repeats, and nothing presses
by itself: a rule only changes what a control shows and which single action a press would send. Every
press goes through **Allow game actions**, the wait between presses and, for a dangerous action, the
question.

Start from a template at the top of *Controls* and change its words, action and rules:

- **Two-way button**: one key for a switch instead of two. Pick the switch by name: Gear, Lights, Doors, Door
  locks, Shields, Weapons, Thrusters, VTOL, G-safe, Coupling, Gimbals, ESP or Light amp. Its words, icons and both
  actions are filled in. See [Two-way buttons](#two-way-buttons).
- **On / off switch**: one action turns it on, one off; its rule says when it is on.
- **Button with states**: up to eight states, each with a rule, a word, an icon, a tone, how it looks
  (lit, quiet, on its way) and, if you like, its own action. The first state whose rule holds is
  shown. With none, the button shows its label and sends its own action. Where the action follows the state, a
  state that is *on its way* without an action of its own takes no press.
- **Mode switch**: two to eight choices, the one in force lit.
- **Page button**: goes to the next, the previous or a named page of the design, or back to following
  what you do. It can also open the overview of all pages, or go **Back to the page above**. It sends
  nothing to the game, so it also works on a view-only screen.

#### Two-way buttons

The large word is the state now, and a press does the opposite. Where there is room a small line says what the
press does: *Press: up*. While the gear is moving the key says **MOVING** and takes no press.

**Doors, door locks and VTOL** are different: the game does not report them reliably, so the key cannot know.
It shows what StarOrg Codex itself last sent, and says so: **Last sent: open**, with a dotted edge and never lit.

- **Nothing sent yet**: both choices are there, a key each (**Open doors** and **Close doors**).
- It is remembered only once the game has accepted the press, and every screen and paired device shows the same.
- It is forgotten when you leave the seat, change ship or seat, when the connection to the game is lost or stops, and when
  StarOrg Codex closes. Then both choices are back.
- A door used by hand or with the keyboard is not seen: the key still shows what was last sent. If it is wrong,
  press it once: asking doors to do what they already did changes nothing, and the next press is the one you want.
- The game's own *open / close* toggle is never sent by these keys. If you send it from elsewhere in StarOrg Codex, or if the game's
  answer to a press is lost, the key forgets and shows both choices.

**The risky half stays a hold**: opening and unlocking doors, and switching off shields, weapons or G-safe, take 0.6
seconds (*Hold: open*). Thrusters off asks first on the PC and is never sent from a device. So a wrong state
cannot turn a tap into the risky half.

In the editor the doors, door locks and VTOL buttons are a **stack**: one case with the two-way key, and *else* with the two keys.
Change the words in both.

#### Wheel menu

A wheel whose slices do one thing each: a **game action**, a **page** of the design, **all pages**,
**back**, or a **group** that opens a further ring. Add it from *Controls*, or take one of the two
ready-made ones: **Pages wheel** (the pages of whatever design it is on, those under a page as a group) and
**Actions wheel** (everyday actions for ship, modes, on foot and emotes; none that asks or has to be held).

- **Limits**: 12 slices in a ring, two rings below the first, 64 slices in all.
- **Pressing**: tap or click a slice. A group says *Opens 5* and has an arrow at its rim; opening one, or a
  page, sends nothing to the game. The centre says what the slice under the finger does, and goes one ring
  back. Arrow keys go round, Enter presses, Escape or Backspace goes back.
- **Slide** (a tick box, on for a new one): press the centre, slide to a slice, let go. Letting go in the
  centre or outside the wheel does nothing. Escape, a second finger or a page that turns gives the slide up. A slice that has to be held is never pressed by a slide, and a
  dangerous one asks as always.
- It goes back to its first ring after 8 seconds without a press (not while it asks you something, nor under someone in it by
  keys or a screen reader), and when
  the page changes.
- **Room**: every slice stays 44 px or more by touch. Where they would be smaller the wheel shows fewer and a
  **More** slice; the editor says so. Where the place is far from square the slices stand in rows.
- **In the editor** the inspector shows one ring at a time: add, remove and move slices, put one into a group
  or take it out, pick what a press does. *Try it* opens the groups and sends nothing.
- On a screen that only shows, and on a phone without permission to press, groups and pages work and actions do not.
  Pages turn on that device only. The stream and the overlay over the game leave the wheel menu out.
- An older version of the app shows a placeholder for it and keeps it when it saves. The plain **Wheel** (one
  ring of actions) is unchanged.

#### Indicators that press

A lamp, a lamp of a grid, a readout, bar, gauge, tape, compass, dial, rings and bars, shield, ship diagram,
timer, steps or progress can also be a button. Choose it and set **Press**: a **Tap action**, a **Hold
action**, or both, and if you like a rule for when it can be pressed. It still shows its reading, and its
colour is only ever what it reads.

- **What you see**: a thin edge and a mark at the lower right: a filled corner for a tap, a ring for a hold,
  a ring with "!" for a dangerous action. A dashed edge means it cannot be pressed now; one dashed mark, that
  this one action cannot be sent.
- **Tap and hold**: a hold takes 0.6 seconds and is sent when you let go. Let go earlier, slide off or
  press Escape and nothing is sent. A finger that swipes to another page sends nothing either; once a hold is
  ready the page no longer turns. With only a hold action a tap sends nothing and says what to hold for.
- **Dangerous actions** can only be the tap action. They are then held for 1 second and sent when you let
  go, and leave no hold action beside them.
- **Shields, weapons and G-safe off, doors open and unlocked** are held, not tapped, as on a button. Beside a
  hold action a tap leaves that half out: use the "on" action as the tap and the "off" action as the hold.
- **Keyboard**: Tab to it, Enter or Space for the tap, held down for the hold. A screen reader says the
  reading, then what a press does.
- A view-only screen, a stream, the overlay over the game and a draft show the indicator alone. A paired
  device needs its own permission to press, as for buttons.
- For touch make it at least 44 px each way; the editor says when it is smaller. An older version of the app
  shows the indicator without its press.

**Alert sounds** has three keys, **On**, **Critical only** and **Off**, for how this PC's alerts sound; the
one in force is lit. On and Critical only also choose In app + sound under
[Notifications](#notifications), so you hear what you picked; with Off the alerts still show. It
sends nothing to the game. A paired device draws it but cannot change it, and a stream overlay leaves
it out. There is a ready-made panel of it too, under Controls.

**Contract on the map** opens the place of the contract you track on StarOrg Lab's map, in this PC's
browser: one key per place (up to three), or **Open system map** when only its system is known. Without
one it says why: *No contract*, *Place not known* or *LIVE and PTU only*. It never shows the place's name,
and sends nothing to the game. A paired device draws it as
*On the PC*, and a stream overlay leaves it out. The ready-made panel **Current contract**, under
Missions, has it beside the steps done and the time left.

**Heading strip** and **Planet radar** come from the plugin [Navigation](user-guide.md#the-way-to-a-place): which
way to turn to your destination, how far, how long and the height, and the places around you with your
heading up (north up while it is not known). Figures worked out since your last `/showlocation` have a
**≈**. They tell where you are, so they and every other `nav.*` value read *Position is hidden* until you
allow this PC's cockpit, or paired devices, in Settings > Add-ons > Plugins > Navigation. A stream overlay leaves
the parts out and never gets the values.

**App switch** turns one part of the app on or off, and says which it is: Live telemetry, alert sounds,
the game overlay, the stream overlay, page follow, and the plugins Telemetry bridge,
Joystick slots, Navigation, Trade log, Settings backup and Dumper's Repo. Nothing goes to the game.
- Its name and its state come from the app. A press shows as on its way until the app has answered; if
  it was refused the key goes back to what holds and says why.
- Turning off is direct. Turning on always asks in the app's main window first for whatever sends or serves
  your data: the stream overlay, Telemetry bridge and Dumper's Repo. Another plugin asks too, unless it
  already ran since you started the app.
- On is your choice, not a promise that it works. *On, waiting*, *On, not connected* and *On, failed* have an outline
  in place of the full light; you can still turn it off. The app says what is wrong.
- A design or pack from somebody else lists the parts it turns on and off before you import it.
- **Page follow** is for that one window: off, its pages stay where they are until you turn it on again.
- No rule and no alert can press one. A phone or tablet says *Set on the PC*; a stream and the overlay over the
  game leave it out. A part your version does not have says *Not in this version*.

**Less and more** is a minus and a plus round a value. **Can be pressed when** on any of them takes a
rule and a short reason ("Only in a ship") that a dimmed key shows.

A control shows what the game reports, never a guess: after a press it says it was sent, then the
state changes when the game says so, or the key says "No change". The action is fixed when your finger
goes down. If it changed in the 0.3 seconds before that, nothing is sent and the key says "It
changed: press again".

A lit key is filled with the look's accent; a quiet one is dark; one on its way has a striped edge;
one that cannot know what it would press without data is
hatched and says so. A key that does one thing whatever the state is stays a normal key with a small
"State unknown". The word on it always says the state too. A key whose label
is not what it presses says the real action under it.

## Looks

A look styles your screen designs only, never the app's own screens. Built-in looks: HUD, Dark
and Light (the stream overlay's), and Phosphor (one green hue, grid, corner marks), Operations
(near-black blue, cyan, orange for what matters), Bulkhead (cut corners, a double orange edge with
glow) and Conduit (slate and teal: a narrow band that turns into a side rail of blocks, pill buttons); and
the ship makers' (Drake so far), in the colour and line of that maker's own HUD. They are read-only; Duplicate one to make your own.

**Themes** are built-in looks made to dress a whole cockpit. Most have several accents: panels take
turns in them by their place, keys by what they do (flying, weapons, power, sensors, the body).

| Theme | What it is |
|---|---|
| Clean | charcoal and one blue, soft corners, no bands or glow; every ready-made screen starts in it |
| Pennant | blue, yellow, white and sea green, with a striped rail and tall narrow type |
| Reef | teal, coral, sand and blue, round panels and pill keys |
| Hazard Yard | yellow, white and slate, filled title bars and a striped rail |
| Neon Dusk | cyan, magenta, lime and violet, cut corners, grid and glow |
| Quarry | moss, terracotta and bone, titles on tabs |
| Floe | ice blue, orange and white, wide header bands |
| Forge | orange, steel and brass, brackets |
| OLED Black | true black (those pixels are off), dimmed white only, thin outlines, nothing glows or moves |
| OLED Colour | the same black with outlines in blue, violet and pink |
| Night Watch | dim and calm, for a dark room |
| Chart Room | the light one: navy, teal and plum on paper |
| Beacon | the highest contrast and the largest type |

A **theme picker** changes the whole cockpit without a copy: see [Cockpits](user-guide.md#the-sidebar). Which look a
page is drawn in, first match first: the theme you picked for that place, the page's own look, the
look of the ship you fly (if the design follows it), the design's look. A picked look that is gone
is skipped. **Duplicate** takes the picked theme into the copy.

**Several accents** in the look editor gives a look of yours two to five of them: whether they
change by panel or also by instrument, whether keys at rest are tinted, and whether each figure has
a coloured block. The OK, caution and warning colours stay the look's own, and every accent has to
differ from them. A level in caution or warning also carries a "!", so it never reads as one more
accent.

The look editor has every token on the left (colour, shape, type, effects, frame, variants per
element kind) and a live sample page on the right with the contrast figures. Text on the surface,
muted text, headings and text on the accent need 4.5:1; tones 3:1 when values are 24 px or more;
the ok, caution and warning tones must look different from each other; a see-through surface over
a see-through background keeps 60 % unless you turn that floor off. A failure is shown beside the
tokens that cause it, and **Save** waits until none is left. Effects are off under the system's
reduced motion setting. Each accent needs 3:1 on the surface.

### Instruments

The form of a look's scales is a choice of its own, `instrument` among its variants: gauges, dials,
shield faces, rings of levels, bars, the compass and the tapes of a look all share it.

| Instruments | Form |
|---|---|
| Needle | a pointer over a fine rim |
| Blade | slanted cuts, stacked shield plates |
| Hairline | one thin line and a bead |
| Tick | fine marks, close together |
| Scope | rows of dots |
| Petal | rounded seeds |
| Slab | a few big blocks |
| Orbit | two rails and a bead between them |
| Claw | a wedge that grows |
| Wire | outlines only |

Every built-in look names one. A look saved before 2.3 has none and keeps
the forms it had (`classic`); a tall, narrow tape stands up in every look.
A screen design and an overlay can have their own under **Instruments**: it goes over whatever theme
is on, whose colours, type and frames stay. So one design works in every theme, and one theme with
every form of instrument.

What is well is quiet: healthy shields are a calm grey, a switch that is on is tinted with a lit
edge, and lamps without a fault step back. Colour starts at caution; a lamp in danger is a solid tile.

## Screens

A screen design is a named set of pages (24 at most, with 24 places for panels on each) for one screen. Each has the
shape it is made for, a look (and a look per page if you like) and a "made for" note (touch,
pointer or view only) that only tells someone importing it what you had in mind: every screen
keeps its own input kind.

The design editor puts panels (built-in, yours and your packs') on a page of 24 columns and 12 rows:
click one in the **Panels** column, or drag it onto the page. The column groups them by what they show,
and has a search, an order and filters ([Finding a panel](#finding-a-panel)). Like
panels, each screen shape has its own arrangement, automatic (reflowed from the nearest one)
until you customise it; a panel may be left out of a shape and put back. Drag a panel's side or corner
to size it: the panels in its way give up size first and then move along, so a full page can be
rearranged; it stops at the panel's own least and largest size. **On each screen**
previews the page on a second monitor both ways up, a wide strip both ways, a tablet and a phone.
**Copy for another screen** makes a variant for a screen of another shape. You can keep 16 designs.

### Pages in groups

With many pages, put some under another one: select the page, then **Belongs under**. Such a page
leaves the main row of tabs and shows once you are in its group: there the tabs are the pages of the
group, with a key back to the page above. Groups are one level deep. Swiping, Page Up / Page Down and
the next and previous page buttons stay within the row you are in. Page logic can still pick a page
of a group.

**Always one press away** is for pages like missions or stats: their tabs come last in the row,
whatever you are doing, and in a group too. Opened, such a page stays until you go back or press
**Follow again**. Behind it the design goes on following you, so Back leads to the page for what you
do now. A screen set to view only has no keys to leave it: there, with page logic on, such a page (opened by
a page button on a panel) goes when what you do changes, and is not opened again after a restart.

The key with four squares at the end of the row, or a page button set to **All pages**, opens the
**overview**: every page by group, as large tiles, the one you are on with a thick edge and the word
Here. Escape or Back closes it, and Escape does nothing else while it is open; on a phone its own Back
closes it too. Tabs that do not fit the row are
not squeezed: the key says how many more there are, and the overview has them.

### Tabs in one place

One place on a page can hold up to six panels, with a strip of tabs to pick between them. Select the
panel on the page, press **Add a tab** and click another panel in the list. The place takes the sizes
all its panels can take, so a panel that shares no size with them is refused. The strip is 44 px high
on a touch screen: give the place room for it. Each window remembers the open tab until it closes.
A tab that is not open and shows a caution or a warning gets a **!**; it never opens by itself, and a
panel that is not for your seat or what you do now gets none.
Overlays have no tabs.

**An older version of the app deletes these parts.** Versions before 2.3 show the first panel of such a
place, all pages in one row, and ten pages at most. Saving or deleting any one design in such a version
writes all your designs again without what it does not know: pages 11 to 24, what a page belongs under,
Always one press away, and the tabs are then gone from every design, for good. Before you go back to an older
version, **Share** the designs that use them and keep the files. This version keeps what a later one
added: a panel, look, design or overlay you do not change here is written back exactly as it was.

**Page logic** picks the page from what you do: rows of "When ... show ..." (the first that holds
wins), a page for otherwise, and a wait before switching so the page does not flicker. A new
design starts with the same contexts as Follow (quantum travel, mining, salvage, ground vehicle,
ship, on foot), all showing the first page: point a row at another page to use it. On a screen,
picking a page yourself pauses following until what you do changes; **Follow again** goes back
to it after the usual wait.

### Ready-made screens

Best first:

- **Full dashboard**: everything on one screen, for a second monitor or a touch strip. Its page follows you:
  ship, combat, gunner, quantum, mining, salvage, ground vehicle, on foot. A thin line on top names the worst
  warning.
- **Flight**: speed, heading, height, G and boost large, with gear, fuel, hull and assists beside them.
- **Combat**: threats, shields and hull, guns, decoys and the keys of a fight.
- **Pilot essentials**: only the must-haves, large: missile warning, shields and hull, decoys and
  noise left, heading. No keys, and no speed, G or landed (the game's advanced HUD shows them).
- **Controls pad**: large keys by group, a page for landing and doors, and one for on foot.
- **Pocket**: the dashboard for a phone, with page keys under your thumb.
- **Everywhere**: one cockpit for all you do. Its main page follows you: flying, a turret, on foot, a ground
  vehicle, mining or salvage, a passenger seat. Each has its own pages under it, and Missions, Stats,
  Timers and Session are one press away from every page; one you open stays until you go **Back**. On the
  Pilot and Turret pages the indicators are buttons: tap Gear, Lights, Flight or ESP to switch it, tap Shields or
  Weapons for on and hold for off, tap Mode for SCM and hold for NAV. No other ready-made screen has
  indicators that press. The game does not tell a passenger from a crew station: both show the Passenger
  page. A mining or salvage turret shows the tool's keys. It has 23 pages; a screen design holds 24 at most, so your copy has room for one more.
- **Quantum travel**: the phases, the arrival and the checks before a jump.
- **Navigation**: the way to a place on a planet and what is around you. Needs the plugin and its switch.
- **Landing**: height over the ground, vertical speed, gear and speed.
- **Ship systems**: what is left, the warning lights, every power switch, the last ten minutes.
- **On foot**: your body, the air, the law and the everyday keys.
- **Mining controls**: height, speed and the mining keys. The game sends no laser or rock data, so none is shown.
- **Missions**: the steps of your contract, the open ones and the cooldowns by name, the session in counts, and
  a second page with earlier sessions and totals. On a paired device: counts and times, no names, and the
  rest shares the room of the lists.
- **Gunner**: every gun by name with its state, as large as the panel allows, how many are ready, your vitals and a gunner's keys. The threats area shows the
  ship's shields and hull until something threatens it. The game sends no gun heat and no ammunition.
- **Ground vehicle**: speed, hull, fuel, the air and the warnings.
- **Session and server**: connection, frame rate, alerts, clocks and the law.

**Ready-made** designs are listed under yours, drawn with made-up values on the screen shape you pick
(strip, wide, desk, tall, column). **Open** shows one in Cockpit view as it is; **Duplicate** makes
your own copy to change. All start in the **Clean** theme; pick another under **Theme**, for one
place, or give your copy its own look. Every ready-made design is laid out by hand for all five shapes.

**Follow the ship's maker** (beside a design's look) draws the design in the look of the ship you fly
when its maker has one, and in the design's own look otherwise. It keeps the last ship's look while
you are on foot. A page with a look of its own keeps it.

### The header row

One panel can stand above every page of every cockpit: the **header row**. A panel of app switches and clocks takes no
row: it is small icons at the end of the page tabs. Lit is on, an outline is off, dashed cannot be switched now; a press
shows the name and state for a moment, and pointing at one does too. A panel with anything else is a row under the tabs.
 None is set at first. Choose it in
**Cockpits > Display settings > What it shows > Header row**, or beside *On each screen* in the screen editor,
whose previews show it.
- **On all displays** is the one everybody gets, paired devices too. **On display 1** (2, 3...) can have the same, its own
  or none.
- The ready-made one, *Header row: app switches*, has telemetry, alert sounds, game overlay, page follow and the
  time. Any panel that may be one row high can be a header: make your own, or duplicate that one.
- On a narrow screen the parts listed last are left out, so every key stays large enough for a finger. A window with
  *Place and destination* off leaves out the place, if you added it.
- A phone or tablet leaves out app switches and the place, and shows the rest. With nothing left, or only a clock
  (it has one already), it has no header: the ready-made one never shows there.
- Codex before 2.3 does not know the header row. If you go back to an older version and save a cockpit there, your
  choice is lost: choose it again after the update. The panel itself stays.
- A switch that cannot be used now is dimmed. Press it to read why.
- The window's own bar (move, window mode, Close) always stays above it. If you delete the panel, there is no header.

## Notifications

The fourth tab chooses what warns you: **Off**, **In app** or **In app + sound**, the sound of each
severity, the callout voice, volumes and your own sound files, and every alert with its switch,
threshold, cooldown and sound. Type in **Find an alert** to narrow the list. These are the settings under
Settings > Add-ons > Live telemetry > **Alerts and sounds**: a change in one place shows in the other. They count
for every cockpit, not for one design. **Change sounds for** picks whose sounds you change: **Both**, **My sounds**
(this PC) or **Stream** (your stream overlays). What each does: [user guide](user-guide.md#live-telemetry).

## Cockpit view

**Open** in the Designer, or **Open on… > This window** on a card of Cockpits, leads here; **Back to
Cockpits** goes back. **Duplicate to change it** copies the one shown. Pick a design; it shows live (the stream starts while the page is open, as on Live telemetry).
The shape of the area picks the arrangement; turning a device or resizing changes it at once and
saves nothing. **This window is**: Automatic (a coarse pointer is touch), Touch (44 px targets,
swipe between pages), Pointer (page tabs, Left / Right / Home / End, Page Up / Page Down) or View
only (buttons show their state and press nothing; no page tabs, though a design's own page buttons work). **Full window** covers the
app window; Escape leaves it.

**Open** puts it in a display window of its own, and **Open on…** on a display you pick, in place of
what that shows, or on a paired phone or tablet. How a display is used (touch, pointer, view only)
is **This display is** in Cockpits > Display settings. A display
always shows a cockpit: with none picked, or when settings cannot be stored, Full dashboard. The
choice is kept on this PC only.

## Sharing

**Share** on a panel, look or design gives a file (`<name>.codexlayout.json`) or a code for chat
(`SCL1.`, compressed, with a checksum). It holds the item only: no name of yours, no date, nothing
about your screens; a design carries the panels and the look of yours it uses. When an import could not take all
of it (over 96 panels or 8 looks that are not ready-made, or over 256 KB), the window says so and names
what would be missing.

**Import** reads a file (256 KB at most, checked before it is read) or a pasted code or text, and
shows what it holds before anything is saved: every button and every press of an indicator, and every state and choice of one, as what
it shows beside the action it really presses (relabelled ones marked), dangerous actions removed unless you tick to keep them
(a button still asks every time, an indicator has to be held for 1 second first), signals about who you are (shown as "Not shown here" on every
screen), anything that needs a newer version, and a look's contrast failures. An import is always
added as new, with a name none of yours has ("(imported)"); it never writes over anything and never
turns on Allow game actions or any other switch.

A draft of an assistant is read and shown the same way
([user guide](user-guide.md#drafts-from-your-assistant)); it can also replace the design it changes,
which keeps the version before it.

## Limits

- The designer is for the main window. The display window shows a design; it edits nothing.
  A paired phone or tablet (LAN view) shows the ready-made screens and yours while "Screens on
  this device" is on for it, but none from a pack. Pop-outs show no designs; the stream overlay shows single
  panels (**Use as overlay**) and overlay designs (the **Overlays** tab), not cockpit designs
  ([stream overlay](telemetry-overlay.md#overlay-designs-a-whole-overlay-as-one-source)).
- "Save as file" hands the file to the window's download; there is no native save dialog yet.
- Panels draw only the signals the game sends: no radar, no contacts, no targets.
- **The server you are on** (the panel **Server info**, and the values **Server region**, **Server shard number**, **Server
  region and shard**, **Server shard**, **Server region code**, **Full shard id**, **Game channel**, **Time on this server** and
  **Login queue estimate**) shows on your own screens on this PC only: the app's windows and the overlay over the
  game. A stream, a phone or tablet and everything else gets no value and reads "Not shown here"; no rule can ask
  for them, and a shared file holds the part, never your server. They need **Read Game.log events**; without it
  they read "Turn on Read Game.log events", but for the channel, and the shard when the game sends it.
- A part shows one value, with a label of yours beside it (*Shard 020*). For the region and the shard in one line there
  is **Server region and shard** (*US East · shard 020*).
