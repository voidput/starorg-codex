---
title: "Designer studio: pictures, 3D models, scripts and shared designs"
tags: [docs, plans, specs]
status: draft
updated: 2026-12-28
---

# Designer studio: pictures, 3D models, scripts and shared designs

Owner ask (2026-12-28): "make it so people can make the uis fully in the app, even copy from
other people, upload scripts/assets, 3D models, even potentially allow for people to use 3D
assets from the game, no redistributing them, loads from game files".

Owner's decisions (2026-12-28):

| Question | Decision |
|---|---|
| Finding other people's designs | By code in the designer first; an in-app gallery (market) later |
| Scripts | Sandboxed only; mainly JavaScript that draws (UI scripts) |
| Game 3D assets | Ships and vehicles first |
| How to start | This spec first, then a tracking issue. No code before it is read |

Tracking: [#202](https://github.com/voidput/starorg-codex/issues/202).

Builds on [the panel designer](v2-panel-designer.md) (panels, looks, sharing by file and code),
[content packs](v2-content-packs.md) (the container), [the plugin sandbox](plugin-sandbox.md)
(the rules for code somebody else wrote) and [the cockpit ship model](cockpit-ship-model.md)
(a ship drawn from the player's own game files). Nothing here is built yet.

## 1. Objective and scope

A player can build a whole cockpit, MFD or overlay inside the app with their own pictures, their
own 3D models, a ship from their own game install and small scripts that draw, and can take a
design somebody else made and change it.

In scope

1. **Assets**: pictures and 3D models a user adds to a design, stored with it, shared with it.
2. **Picture element** and **3D model element** in the panel format.
3. **Game model source**: a 3D model element that shows a ship or vehicle read from the
   player's own game files. A design carries the ship's name, never its geometry.
4. **Script element**: a rectangle a sandboxed JavaScript draws into, fed the signals the panel
   lists.
5. **Copying**: "Duplicate and edit" on every design, built-in or imported; assets and scripts
   travel in the shared file and code.
6. **Gallery** (later phase): a list of published designs inside the app.

Not in scope

- A script that reads files, reaches the network, presses a game action, reads `identity.*`
  values or talks to another element. Logic that needs any of that is a plugin
  ([plugin sandbox](plugin-sandbox.md)), not a design.
- Game assets other than ships and vehicles (items, weapons, armour, props): later, own spec.
- Materials and textures of game models. The loader gives geometry only today
  ([model print](model-print.md)); that stays.
- Accounts, uploads to a server of ours, ratings, payments. The gallery is a public git repo.
- Fonts, video, audio in designs (sounds stay with [alert sounds](alert-sounds.md)).

## 2. What exists today (checked in the code, 2026-12-28)

| Piece | Where | State |
|---|---|---|
| Panel and design editor, looks, rules, stacks | `app/src/lib/designer/`, `app/src/components/designer/` | shipped |
| Share by file (`.codexlayout.json`) and by code (`SCL1.`), import preview, size caps | `app/src/lib/designer/share.ts` | shipped |
| A ship in 3D from the player's game files, geometry only, three.js loaded on demand | `app/src/lib/shipmodel.ts`, `modelscene.ts`, `ShipModelView.svelte` | shipped, needs Developer mode |
| Packs: a folder or `.codexpack` with a manifest | [content packs](v2-content-packs.md) | spec, draft |
| Sandbox for third-party code (WebAssembly, wasmi) | [plugin sandbox](plugin-sandbox.md) | spec, active, not built |

What is missing: any element that shows a file the user brought; any way to carry such a file
in a shared design; any script; a list of other people's designs.

A rule this spec changes on purpose: content packs section 2 says a pack never holds images,
code or markup. Section 3 and 6 below replace that line for the kinds named here, with their
own checks. Every other pack rule stays.

## 3. Assets

### 3.1 What a design may carry

| Kind | Formats | Cap per file | Checked by |
|---|---|---|---|
| Picture | PNG, JPEG, WebP, AVIF (still) | 2 MB, 4096 px a side | decoded in Rust and re-encoded to PNG or WebP; the original bytes are never kept |
| Vector picture | SVG | 256 KB | rebuilt by allowlist (shapes, paths, gradients, text); no script, no `foreignObject`, no external reference, no event attribute |
| 3D model | glTF binary (`.glb`) | 8 MB, 200 000 triangles | parsed in Rust; buffers bounds-checked; embedded textures go through the picture check; no external URI, no extension outside an allowlist |
| Script | one JavaScript file | 256 KB | section 6 |

A design carries at most 16 MB of assets and 64 files. The numbers are starting values; phase 1
measures what a phone on the LAN view and an OBS source take, and fixes them.

Never an asset: fonts, video, audio, HTML, CSS files, WebAssembly, archives, anything fetched
from a URL. An element never names a URL.

### 3.2 Identity and storage

- An asset is named by the SHA-256 of its checked bytes (after re-encoding). The same picture in
  two designs is stored once.
- Store: `assets/<first two hex>/<hash>.<ext>` under the app's data folder, owned by Rust,
  beside the cockpit layouts file. An asset no design names is removed after 30 days.
- The layouts file gains `assets: Record<hash, { kind, bytes, w?, h?, tris?, name }>`: the
  list, never the bytes.
- The webview gets an asset through the app's own protocol (`asset://design/<hash>`), which
  serves only hashes the open document names, with a fixed content type and `nosniff`. The LAN
  view, the OBS page and the game overlay get it from the routes that already serve them, under
  the same slot or pairing check as the page itself.

### 3.3 In a shared file and code

- File: the `.codexlayout.json` envelope gains `assets: [{ hash, kind, name, data }]` with
  `data` as base64. The file cap rises from 256 KB to 24 MB **only** when `assets` is present;
  a file without assets keeps today's cap.
- Code (`SCL1.`): too small for assets. A design with assets exports as a file; the code button
  says so and offers the file. A design that uses only game models and no user asset still
  fits a code, because it carries names.
- Pack: the same files in `assets/` of the pack folder, listed in `pack.json`.
- Import: every asset goes through 3.1 again, whatever the file claims. The hash is computed
  from the checked bytes; a mismatch with the claimed hash is not an error, the computed one
  wins. The preview lists each asset with its size and a thumbnail drawn from the checked copy.

## 4. Elements

Two new element kinds in the panel format ([designer](v2-panel-designer.md) section 3). Both
take `at`, `show` and `size` like every element.

```ts
interface PictureEl extends Base {
  kind: 'picture';
  /** A user asset by hash. */
  asset: string;
  fit: 'contain' | 'cover';
  /** Taken from the look when set: a one-colour picture in the accent or a tone. */
  tint?: 'accent' | 'text' | 'muted' | 'tone';
  /** Which signal's tone tints it (`tint: 'tone'`). */
  signal?: string;
  opacity?: number; // 0.1 to 1
}

interface ModelEl extends Base {
  kind: 'model';
  source:
    | { from: 'asset'; asset: string }           // a user's .glb
    | { from: 'game'; ship: 'current' | string }; // section 5
  view: { yaw: number; pitch: number; zoom: number };
  spin?: 'off' | 'slow';
  /** Drawn in the look's colours: lines or a flat shade. */
  style: 'wire' | 'shade';
  /** A signal whose tone colours the whole model (hull state, for one). */
  signal?: string;
}
```

Rules

- A picture never animates and is never clickable. A button keeps its own icon set; a picture
  as a button face is a later step with its own label rule (a face must not lie about its
  action).
- A model draws on change only; `spin: 'slow'` is one turn in 40 s and stands still without
  motion (look, reduced motion, performance mode), over the game and on a stream, like the jump
  picture.
- One WebGL context per page, shared by its model elements; at most three models on a page.
  The LAN view on a phone and the OBS page draw a still image of the model (rendered once by
  the app, cached by hash, view and look) instead of a live scene. **Not verified**: that one
  shared context is enough on WebKitGTK and WebView2; phase 2 measures it.
- three.js stays a chunk loaded only when a page has a model, as the ship card does today.
- Contrast: a picture under text is the author's risk; the import preview says "text over a
  picture" for such panels, it does not refuse.

## 5. Game models

The line that must hold: **the app never ships, uploads, embeds or shares geometry from the
game.** A design holds a name. Each player's app reads their own install.

- `source: { from: 'game', ship: 'current' }` shows the ship the player is in
  (`shipModelWhat`, as the ship card does). `ship: 'MANU_Model_Variant'` shows a named one.
- The name must look like a class (letters, digits, underscores, at most 96 characters). It is
  looked up in the player's own game files by the asset worker. No record, no install, or
  Developer mode off: the element says so in one line and draws nothing else.
- The export of a model runs once in its own process under the memory limit and lands in the
  asset cache, as today. A design never triggers an export by itself while the game runs: it
  shows what is cached, else a **Load model** button. (The game is running when a cockpit is
  in use; a first export competes with it for memory.)
- The cache is the player's own, never an asset of the design: it is not in `assets`, not in a
  shared file, not in a pack, not served to another device except as the still image of 4
  (pixels of a view, the same thing a screenshot is). The LAN view and OBS page get that still
  only for a paired device or a slot the player set up.
- Export, share and pack code refuse a `ModelEl` whose asset hash names a file from the model
  cache. A test proves it: a design with a game model, exported every way, holds no geometry.
- Geometry only, in the look's colours. No textures, no materials, no logos lifted from the
  files.
- Developer mode today gates models. This spec asks to move the read-only ship model out from
  under Developer mode once phase 3 has run on a real install; until then the element says
  where to turn it on.

Open, for the owner before phase 3: whether showing a still of a game model on the OBS page is
wanted at all. It is the player's own stream of their own game, but it is the one place game
geometry leaves the PC as pixels through this feature.

## 6. Scripts

A script is JavaScript that draws into one rectangle of a panel. It is the only code in a
design, and every design from somebody else may hold one, so it gets nothing by default.

### 6.1 Where it runs

In an `<iframe>` with `sandbox="allow-scripts"` (no `allow-same-origin`: an opaque origin, no
storage, no cookies, no parent DOM), loaded from a `srcdoc` the app builds, with a Content
Security Policy of `default-src 'none'; script-src 'unsafe-inline'; img-src data: blob:;
style-src 'unsafe-inline'`. No network of any kind: no fetch, no image from a URL, no
WebSocket, no navigation, no form, no popup.

Why a frame and not the WebAssembly sandbox: the owner wants scripts that draw, and drawing
needs a canvas or DOM, which the plugin sandbox has none of. A frame gives a real drawing
surface on every surface the app has (window, LAN view, OBS page, game overlay). Logic without
drawing belongs in a plugin.

**Not verified, and phase 4 starts with it as a spike**: that WebKitGTK (Linux), WebView2
(Windows), the OBS browser source and mobile browsers on the LAN view all enforce the sandbox
and the policy as written; that a frame cannot reach Tauri's IPC (the frame must not get the
`__TAURI__` bridge: remote-domain IPC stays off and the capability file names no frame
origin); what a busy loop in a frame does to the page that holds it. If any of the three fails
on a platform, scripts are off on that platform and the element shows its fallback.

### 6.2 What it is given

- Messages from the page, at the feed's rate at most: the values of the signals the element
  lists in `reads`, after the same filter every other surface has (no `identity.*`, nothing
  the surface would not show). Its own size, the look's colours and type, whether motion is
  allowed.
- Its assets (pictures by hash) as `blob:` URLs the page hands in.
- Nothing else. It cannot press an action, change a setting, read another element, learn the
  design's name or the player's.

### 6.3 What it may send back

One message kind: `ready`. A script cannot ask the app to do anything. A design that needs a
key keeps a normal button element beside the script; the button is the app's own, with its
label and its action shown in the import preview as today.

### 6.4 Limits

- Size 256 KB; one file; no imports.
- A frame that has not answered `ready` in 2 s, or that holds the main thread (measured by a
  heartbeat the page sends and the frame's stub answers), is removed and the element shows its
  fallback with "This script stopped". **Not verified**: whether a frame's busy loop can be
  detected and killed without freezing the page on each webview; the spike decides between a
  same-process frame and a frame per script in a worker-rendered `OffscreenCanvas`.
- At most two script elements on a page, none on the game overlay in performance mode.
- Motion rules are the app's: the page tells the script when nothing may move, and over the
  game and on a stream it stops sending frames to a script that keeps animating.

### 6.5 In the format and the preview

```ts
interface ScriptEl extends Base {
  kind: 'script';
  /** The script, as an asset by hash. */
  asset: string;
  /** The only signals it is sent. */
  reads: string[];
  /** Pictures it may draw, by hash. */
  uses?: string[];
  /** Shown when scripts are off, refused, or stopped. */
  fallback: string;
}
```

- Scripts are **off by default** for an imported design. The import preview lists each script
  with its size, the signals it reads, and "Scripts from other people run in a closed box: no
  files, no network, no game actions". The player turns scripts on per design. A design the
  player wrote in the app runs its own scripts.
- Editing or importing a newer version of a design with a changed script switches that design's
  scripts off again until the player looks.
- A setting switches all scripts off. The LAN view and OBS page follow it.
- The editor has a plain text box for the script with the message shapes documented beside it,
  a sample, and the console output of the frame. No bundler, no packages.

## 7. Copying and the gallery

### 7.1 Now (phase 1)

- **Duplicate and edit** on every design, panel and look: built-in, imported or one's own.
  The copy gets a new id and a name no item has; built-ins are never changed.
- **Paste a code** in the designer's first screen, beside New: the same import preview as today.
- A copied design remembers nothing of where it came from except an optional `credit` line the
  author wrote (plain text, 80 characters, shown in the preview and the design's details).

### 7.2 Later: gallery

- A public git repo of designs (as the patches repo is for patches): one folder per design
  with the file, a preview picture the app rendered, a `LICENSE`, the author's handle.
- The app lists it from the repo's index file over HTTPS, only when the player opens the
  gallery (a request the privacy text names). Pictures are fetched through Rust with size and
  type checks, never by the webview.
- Getting a design is a download of its file, then the normal import preview. The gallery
  cannot skip a check.
- Publishing is a pull request. A check in that repo runs the app's own validators and refuses
  a design with a script that is not readable source, an asset over a cap, or anything of
  section 5 broken (a game model as a file).
- A stop list (as the plugin sandbox has) lets a published design be withdrawn; the app stops
  offering it and tells who installed it.
- "Market": no payments in this spec. If that is ever wanted it is its own decision, with the
  game's fan-content terms read first.

## 8. Phases

Each phase ships by itself and leaves the app whole.

| Phase | What | Gate before the next |
|---|---|---|
| 1 | Asset store, picture element, pictures in the shared file and pack, Duplicate and edit, paste a code on the first screen | Caps measured on a phone and in OBS; import fuzzing of the picture and SVG checks clean |
| 2 | User 3D models (`.glb`), model element with `from: 'asset'`, the still image for LAN and OBS | One WebGL context measured on WebKitGTK and WebView2; memory with three models on a page |
| 3 | Game model source (`from: 'game'`), ships and vehicles | The no-geometry-leaves test; a run on a real install for a few ships and ground vehicles; the owner's answer on OBS stills |
| 4 | Script element | The sandbox spike on every webview; a hostile-script test set (network, storage, parent access, IPC, busy loop, huge allocation) all stopped |
| 5 | Gallery | The repo, its checks and the stop list exist; privacy text updated |

Phases 1 to 3 are data only and need no sandbox. Phase 4 is the risky one and can slip without
holding the rest.

## 9. Security and privacy

- Every asset and every script is untrusted input, checked on import, on pack install and again
  when read from disk (a file changed by hand is checked like a new one).
- Decoders are the risk for pictures and models: they run in Rust, with size caps before
  decoding, in the asset worker process where one exists. The webview only ever sees
  re-encoded bytes.
- A design, with or without a script, never changes a gate: game actions, LAN view, bridge,
  relay, overlay, any plugin grant.
- Buttons stay the app's own elements. No picture, model or script can be pressed.
- Nothing in a design makes a request. The gallery is the only network use here and happens
  only when opened.
- The diagnostics report lists asset counts and sizes and whether scripts are on; no content.
- The threat model ([v2-threat-model.md](v2-threat-model.md)) gains entries for: a hostile
  picture or model file, a script escaping its frame, a design built to look like a system
  prompt, game geometry leaving the PC through a shared file.

## 10. Tests and gates

- Format: every new element parses, round-trips, and is refused when malformed (node tests
  beside `designershare.test.ts`).
- Assets: caps, re-encoding, SVG allowlist, glTF bounds (Rust tests with bad files).
- Sharing: a file with assets imports to the same hashes; a code refuses assets and says why.
- Game models: exporting a design with a game model by file, code and pack holds no geometry.
- Scripts: the hostile set of phase 4, on each webview in CI where one runs, by hand where
  none does (named in the phase's checklist).
- Renders: the render harness draws pictures and stills in every frame and look; motion
  harness proves a model and a script stand still where nothing may move.
- Phone fit, bundle budget: three.js and the script frame stay out of the first chunk.

## 11. Not verified

- Sandbox and policy enforcement in each webview, and Tauri IPC being unreachable from a frame
  (6.1).
- Detecting and stopping a busy script (6.4).
- One shared WebGL context for several models (4).
- The caps of 3.1 on a phone and in OBS.
- That re-encoding AVIF is available in the Rust image stack the app already ships.
- The legal reading of game geometry shown as pixels on a stream (5): the owner's call, not a
  technical one.

## 12. Decisions still open

1. OBS stills of game models: yes or no (section 5).
2. Moving the read-only ship model out of Developer mode (section 5).
3. Whether a picture may ever be a button's face (section 4).
4. Where the gallery repo lives and who reviews its pull requests (section 7.2).
