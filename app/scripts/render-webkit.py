#!/usr/bin/env python3
"""The panels, designs and stream overlay in WebKitGTK, the engine the app draws with on Linux.

The Chromium scripts (render-builtins.cjs, render-motion.cjs) see only Chromium (Windows' WebView2).
This one loads their very stage pages (scripts/render/index.html and motion.html, served by the
project's own Vite, their plans and sample values) in a WebKit2 WebView inside a Gtk.OffscreenWindow:
no window is shown, no focus taken. Pictures come from webview.get_snapshot, checks run in the page.

    python3 scripts/render-webkit.py --out <folder> [--panels ship-wheel,...] [--designs dashboard,...]
        [--looks clean,starorg] [--frames wide,strip,phone-up] [--samples auto] [--cells default]
        [--hit] [--features] [--motion jump,levels,wheel,overlay,...] [--strict]

--panels/--designs/--looks/--frames/--samples/--cells as render-builtins.cjs (one PNG per sheet,
findings.txt); --hit: the wheel's keys hit-tested (elementFromPoint against lib/designer/wheel.ts
wheelHit over the whole box, and a real click through the WebView's input); --features: which CSS
the engine knows (CSS.supports and computed values in the page); --motion: render-motion's jump trip
and the rest of its scenarios (its SCENARIOS and analyse(), read from that file) played in WebKit:
frames measured in the page, snapshots at its windows, its pointer steps as real GTK input.
Run from app/ with the system python3 (PyGObject, WebKit2 4.1, pycairo); `node` must be on PATH.
Exits 1 with --strict when there is a finding.
"""
import argparse
import json
import os
import shutil
import signal
import subprocess
import sys
import tempfile
import time

# CSS px = picture px, as the Chromium scripts' deviceScaleFactor 1 (a HiDPI desktop would double it).
os.environ['GDK_SCALE'] = '1'
os.environ['GDK_DPI_SCALE'] = '1'

import cairo
import gi

gi.require_version('Gtk', '3.0')
gi.require_version('Gdk', '3.0')
gi.require_version('WebKit2', '4.1')
from gi.repository import Gdk, GLib, Gtk, WebKit2  # noqa: E402

APP = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

# ---- Vite, as the Chromium scripts start it (their config, a throwaway cache).
VITE = r"""
import { createServer } from 'vite';
import { join } from 'node:path';
const [app, cache] = process.argv.slice(1);
const s = await createServer({ root: app, configFile: join(app, 'vite.config.ts'), cacheDir: cache, logLevel: 'error', server: { port: 0, strictPort: false, host: '127.0.0.1', hmr: false, watch: null } });
await s.listen();
console.log('PORT ' + s.httpServer.address().port);
process.on('SIGTERM', async () => { await s.close(); process.exit(0); });
"""


def vite(profile):
    p = subprocess.Popen(['node', '--input-type=module', '-e', VITE, APP, os.path.join(profile, 'vite')], cwd=APP, stdout=subprocess.PIPE, text=True)
    line = p.stdout.readline()
    if not line.startswith('PORT '):
        p.kill()
        raise SystemExit('vite did not start')
    return p, int(line.split()[1])


class Page:
    """One WebView off screen: load, size, run JS (promises awaited), snapshot, real input."""

    def __init__(self, reduced):
        # WebKitGTK answers prefers-reduced-motion from GTK's animations setting.
        Gtk.Settings.get_default().set_property('gtk-enable-animations', not reduced)
        self.win = Gtk.OffscreenWindow()
        ctx = WebKit2.WebContext.new_ephemeral()
        self.view = WebKit2.WebView.new_with_context(ctx)
        s = self.view.get_settings()
        s.set_enable_write_console_messages_to_stdout(False)
        # Composited in software: off screen with the GPU (as the app's window draws) the page never answered here.
        s.set_hardware_acceleration_policy(WebKit2.HardwareAccelerationPolicy.NEVER)
        self.errors = []
        self.win.add(self.view)
        GLib.timeout_add(20, lambda: True)  # keeps the loop turning
        self.view.set_size_request(800, 600)
        self.win.show_all()
        self.resize(800, 600)

    def pump(self, until=None, timeout=60.0):
        end = time.monotonic() + timeout
        ctx = GLib.MainContext.default()
        while True:
            while ctx.pending():
                ctx.iteration(False)
            if until is None or until():
                return
            if time.monotonic() > end:
                raise TimeoutError('the page did not answer')
            ctx.iteration(True)

    def sleep(self, ms):
        end = time.monotonic() + ms / 1000
        self.pump(lambda: time.monotonic() >= end)

    def load(self, url):
        done = []
        h = self.view.connect('load-changed', lambda v, e: e == WebKit2.LoadEvent.FINISHED and done.append(1))
        self.view.load_uri(url)
        self.pump(lambda: done)
        self.view.disconnect(h)
        self.run("window.__errs = []; addEventListener('error', (e) => __errs.push(String(e.message))); addEventListener('unhandledrejection', (e) => __errs.push(String(e.reason))); return 1")
        for _ in range(600):
            if self.run('return window.ready === true'):
                return
            self.sleep(100)
        raise SystemExit(f'the stage did not start: {self.run("return __errs")}')

    def run(self, body, timeout=120.0):
        """`body` is a function body: `return` a value (a promise is awaited); JSON comes back."""
        box = []

        def got(view, res):
            try:
                v = view.call_async_javascript_function_finish(res)
                box.append(('ok', json.loads(v.to_json(0) or 'null') if not v.is_undefined() else None))
            except GLib.Error as e:
                box.append(('err', e.message))

        self.view.call_async_javascript_function(body, -1, None, None, None, None, got)
        self.pump(lambda: box, timeout)
        if box[0][0] == 'err':
            raise RuntimeError(box[0][1])
        return box[0][1]

    def resize(self, w, h):
        self.view.set_size_request(w, h)
        self.win.resize(w, h)
        self.pump(lambda: self.view.get_allocated_width() == w and self.view.get_allocated_height() == h, 10)

    def settle_size(self, w, h):
        self.resize(w, h)
        for _ in range(100):
            if self.run('return [innerWidth, innerHeight]') == [w, h]:
                return
            self.sleep(20)

    def snapshot(self, file, w, h, x=0, y=0):
        box = []
        self.view.get_snapshot(WebKit2.SnapshotRegion.VISIBLE, WebKit2.SnapshotOptions.NONE, None, lambda v, r: box.append(v.get_snapshot_finish(r)))
        self.pump(lambda: box, 60)
        src = box[0]
        out = cairo.ImageSurface(cairo.FORMAT_ARGB32, w, h)
        c = cairo.Context(out)
        # The web process may draw at the screen's pixel ratio whatever GTK says: scale back to CSS px.
        k = src.get_width() / max(1, self.view.get_allocated_width())
        c.scale(1 / k, 1 / k)
        c.set_source_surface(src, -x * k, -y * k)
        c.paint()
        if file:
            out.write_to_png(file)
        return out

    def pointer(self, kind, x, y):
        """One real pointer event (move, down, up) at (x, y) through GTK's input to the WebView."""
        ev = Gdk.Event.new({'move': Gdk.EventType.MOTION_NOTIFY, 'down': Gdk.EventType.BUTTON_PRESS, 'up': Gdk.EventType.BUTTON_RELEASE}[kind])
        ev.any.window = self.view.get_window()
        ev.set_device(Gdk.Display.get_default().get_default_seat().get_pointer())
        if kind == 'move':
            ev.motion.x, ev.motion.y = float(x), float(y)
            ev.motion.time = Gtk.get_current_event_time()
        else:
            ev.button.x, ev.button.y = float(x), float(y)
            ev.button.button = 1
            ev.button.time = Gtk.get_current_event_time()
            if kind == 'up':
                ev.button.state = Gdk.ModifierType.BUTTON1_MASK
        self.view.event(ev)

    def focus_in(self):
        """Tell the off-screen window it has the keyboard (GTK's own event: the desktop's focus is untouched), so :focus and :focus-visible match."""
        self.view.grab_focus()
        ev = Gdk.Event.new(Gdk.EventType.FOCUS_CHANGE)
        ev.focus_change.in_ = 1
        ev.any.window = self.win.get_window()
        ev.set_device(Gdk.Display.get_default().get_default_seat().get_keyboard())
        self.win.event(ev)
        self.sleep(50)

    def key(self, keyval):
        """A real key press and release (Gdk.KEY_*) through GTK's input to the WebView."""
        ok, keys = Gdk.Keymap.get_for_display(Gdk.Display.get_default()).get_entries_for_keyval(keyval)
        for t in (Gdk.EventType.KEY_PRESS, Gdk.EventType.KEY_RELEASE):
            ev = Gdk.Event.new(t)
            ev.any.window = self.view.get_window()
            ev.set_device(Gdk.Display.get_default().get_default_seat().get_keyboard())
            ev.key.keyval = keyval
            ev.key.hardware_keycode = keys[0].keycode if ok and keys else 0
            ev.key.time = Gtk.get_current_event_time()
            self.view.event(ev)
            self.sleep(30)

    def click(self, x, y):
        """A real press and release at (x, y) through GTK's input to the WebView (no focus taken)."""
        for kind in ('move', 'down', 'up'):
            self.pointer(kind, x, y)
            self.sleep(40)


# ---- Sheets: render-builtins' plan, drawn and inspected in WebKit.
def sheets(page, port, a, out, lines):
    page.load(f'http://127.0.0.1:{port}/scripts/render/index.html')
    lst = lambda v: [x.strip() for x in (v or '').split(',') if x.strip()]
    every = not a.panels and not a.designs
    job = {'panels': ['all'] if every else lst(a.panels), 'designs': ['all'] if every else lst(a.designs), 'looks': lst(a.looks), 'frames': lst(a.frames), 'samples': lst(a.samples), 'backdrops': [], 'input': None, 'overview': False, 'cells': a.cells}
    plan = page.run(f'return window.planSheets({json.dumps(job)})')
    for s in plan:
        page.settle_size(s['width'], 1200)
        r = page.run(f'return window.drawSheet({json.dumps(s)})')
        page.settle_size(s['width'], r['h'])
        page.run('await document.fonts.ready; for (let i = 0; i < 3; i++) await new Promise((r) => requestAnimationFrame(r)); return 1')
        f = os.path.join(out, f"{s['name']}.png")
        page.snapshot(f, r['w'], r['h'])
        print(f"{f}  {r['w']}x{r['h']}  {len(r['findings'])} findings", flush=True)
        for x in r['findings']:
            lines.append(f"{s['name']} | {x['tile']} | {x['panel']} | {x['what']} | {x['text']} | {x['detail']}")


# ---- The wheel: every key's hit area as the engine clips it, against the maths.
HIT = r"""
const { wheelHit } = await import('/src/lib/designer/wheel.ts');
const out = [];
for (const wheel of document.querySelectorAll('.cp-wheel')) {
  const slots = [...wheel.querySelectorAll('.cp-wheel-slot')];
  const n = slots.length;
  const ring = !!wheel.querySelector('.cp-wheel-back');
  const box = wheel.getBoundingClientRect();
  const keyAt = (x, y) => { const e = document.elementFromPoint(box.left + x, box.top + y); const s = e?.closest('.cp-wheel-slot'); return s && wheel.contains(s) ? Number(s.dataset.i) : null; };
  const res = { n, form: ring ? 'ring' : 'unrolled', w: box.width, h: box.height, touch: [], gaps: [], corners: [], hub: null, map: '', sweep: { points: 0, agree: 0, edge: 0, wrong: [] } };
  const [cx, cy] = [box.width / 2, box.height / 2];
  const r = Math.min(box.width, box.height) / 2 - 1;
  for (const s of slots) {
    const i = Number(s.dataset.i);
    const st = getComputedStyle(s);
    const sx = parseFloat(st.left), sy = parseFloat(st.top);
    const tx = sx + parseFloat(st.getPropertyValue('--tx')) + parseFloat(st.getPropertyValue('--tw')) / 2;
    const ty = sy + parseFloat(st.getPropertyValue('--ty')) + parseFloat(st.getPropertyValue('--th')) / 2;
    res.touch.push({ i, at: [Math.round(tx), Math.round(ty)], got: keyAt(tx, ty) });
    if (!ring) continue;
    const [w, h] = [parseFloat(st.width), parseFloat(st.height)];
    for (const [x, y] of [[sx + 1, sy + 1], [sx + w - 1, sy + 1], [sx + 1, sy + h - 1], [sx + w - 1, sy + h - 1]]) {
      const want = wheelHit(n, box.width, box.height, x, y);
      if (want === i) continue; // a corner that is on the key itself
      res.corners.push({ i, at: [Math.round(x), Math.round(y)], got: keyAt(x, y), want });
    }
  }
  if (ring) {
    const step = (2 * Math.PI) / n;
    for (let i = 0; i < n; i++) {
      const a = i * step + step / 2 - Math.PI / 2;
      for (const k of [0.62, 0.8, 0.95]) {
        const [x, y] = [cx + Math.cos(a) * r * k, cy + Math.sin(a) * r * k];
        res.gaps.push({ between: [i, (i + 1) % n], at: [Math.round(x), Math.round(y)], got: keyAt(x, y), want: wheelHit(n, box.width, box.height, x, y) });
      }
    }
    res.hub = { at: [Math.round(cx), Math.round(cy)], got: keyAt(cx, cy) };
  }
  // Every 2 px: the key the engine hits ('.' none), to set beside another engine's map.
  for (let y = 0.5; y < box.height; y += 2) {
    for (let x = 0.5; x < box.width; x += 2) {
      const got = keyAt(x, y);
      res.map += got === null ? '.' : got.toString(36);
      if (!ring) continue;
      const want = wheelHit(n, box.width, box.height, x, y);
      res.sweep.points++;
      // wheelHit is the sharp sector: the look's soft or cut corners take a little off it, never add.
      if (want === got) res.sweep.agree++;
      else if (got === null) res.sweep.edge++;
      // A pixel off the line is the edge's sampling, not a defect.
      else if ([[1.5, 0], [-1.5, 0], [0, 1.5], [0, -1.5]].some(([dx, dy]) => wheelHit(n, box.width, box.height, x + dx, y + dy) === got)) res.sweep.line = (res.sweep.line ?? 0) + 1;
      else res.sweep.wrong.push({ at: [x, y], got, want });
    }
    res.map += '\n';
  }
  out.push(res);
}
return out;
"""


def hit(page, port, out, lines):
    page.load(f'http://127.0.0.1:{port}/scripts/render/motion.html')
    rm = page.run("return matchMedia('(prefers-reduced-motion: reduce)').matches")
    report = [f'prefers-reduced-motion here: {rm}']
    maps = {}
    for panel in ('builtin-ship-wheel', 'builtin-emote-wheel'):
        for look in ('starorg', 'clean', 'starorg-instrument'):
            for inp, (w, h) in (('touch', (420, 420)), ('pointer', (300, 300))):
                spec = {'kind': 'panel', 'panel': panel, 'look': look, 'w': w, 'h': h, 'controls': True, 'input': inp}
                page.settle_size(w + 16, h + 16)
                page.run(f'return window.mountStage({json.dumps(spec)}, "ship", {{}}, {{}})')
                page.sleep(200)
                res = page.run(HIT)
                name = f"{panel.replace('builtin-', '')} {look} {inp} {w}x{h}"
                for r in res:
                    maps[name] = r['map']
                    if r['form'] == 'unrolled':
                        bad_touch = [t for t in r['touch'] if t['got'] != t['i']]
                        report.append(f"{name}: unrolled, {r['n']} keys; touch points {len(r['touch']) - len(bad_touch)}/{len(r['touch'])} on their key")
                        lines.extend(f'hit | {name} | {json.dumps(x)}' for x in bad_touch)
                        continue
                    bad_touch = [t for t in r['touch'] if t['got'] != t['i']]
                    bad_gap = [g for g in r['gaps'] if g['got'] is not None and g['got'] != g['want']]
                    bad_corner = [c for c in r['corners'] if c['got'] == c['i']]
                    sw = r['sweep']
                    report.append(f"{name}: {r['n']} keys; touch points {len(r['touch']) - len(bad_touch)}/{len(r['touch'])} on their key; gap points {len(r['gaps']) - len(bad_gap)}/{len(r['gaps'])} on no key; box corners off the shape {len(r['corners']) - len(bad_corner)}/{len(r['corners'])} not on that key; hub -> {r['hub']['got']}; sweep every 2 px, {sw['points']} points: {sw['agree']} as wheelHit, {sw['edge']} off the key in a soft or cut corner, {sw.get('line', 0)} on the line between key and gap, {len(sw['wrong'])} on a key where wheelHit has none or another")
                    for x in bad_touch + bad_gap + bad_corner:
                        lines.append(f'hit | {name} | {json.dumps(x)}')
                    if r['hub']['got'] is not None:
                        lines.append(f'hit | {name} | the hub is key {r["hub"]["got"]}')
                    for x in sw['wrong'][:12]:
                        lines.append(f'hit | {name} | sweep {json.dumps(x)}')
                if look == 'starorg' and inp == 'touch':
                    page.snapshot(os.path.join(out, f"hit-{panel.replace('builtin-', '')}-{look}.png"), w + 16, h + 16)
    # A real click through GTK's input: the hub then names the pressed key (ControlsElement wheelPress).
    spec = {'kind': 'panel', 'panel': 'builtin-ship-wheel', 'look': 'starorg', 'w': 420, 'h': 420, 'controls': True, 'input': 'pointer'}
    page.settle_size(436, 436)
    page.run(f'return window.mountStage({json.dumps(spec)}, "ship", {{}}, {{}})')
    page.sleep(200)
    page.run("window.__clicks = []; document.addEventListener('click', (e) => __clicks.push(e.target.closest('.cp-wheel-slot')?.dataset.i ?? null), true); return 1")
    for i in (0, 2, 5):
        x, y = page.run(f"const s = document.querySelector('.cp-wheel-slot[data-i=\"{i}\"]'); const st = getComputedStyle(s); const b = s.getBoundingClientRect(); return [b.left + parseFloat(st.getPropertyValue('--tx')) + parseFloat(st.getPropertyValue('--tw')) / 2, b.top + parseFloat(st.getPropertyValue('--ty')) + parseFloat(st.getPropertyValue('--th')) / 2]")
        page.click(x, y)
        page.sleep(250)
        hub = page.run("return document.querySelector('.cp-wheel-hub')?.textContent.trim()")
        report.append(f'real click on key {i} at ({x:.0f}, {y:.0f}): click handler saw {page.run("return __clicks.at(-1)")}, hub says "{hub}"')
    # And one in the gap and on the hub: no key.
    for what, js in (('hub', "const b = document.querySelector('.cp-wheel').getBoundingClientRect(); return [b.left + b.width / 2, b.top + b.height / 2]"), ('gap 0|1', "const b = document.querySelector('.cp-wheel').getBoundingClientRect(); const n = document.querySelectorAll('.cp-wheel-slot').length; const a = Math.PI / n - Math.PI / 2; const r = Math.min(b.width, b.height) / 2 * 0.8; return [b.left + b.width / 2 + Math.cos(a) * r, b.top + b.height / 2 + Math.sin(a) * r]")):
        x, y = page.run(js)
        page.run('__clicks.length = 0; return 1')
        page.click(x, y)
        page.sleep(150)
        report.append(f'real click on the {what} at ({x:.0f}, {y:.0f}): key clicked {page.run("return __clicks.filter((k) => k !== null)")}')
    page.snapshot(os.path.join(out, 'hit-click-after.png'), 436, 436)
    # Keys from the keyboard: Tab onto the wheel, arrows round it; the focused key's outline (`:has(:focus-visible)`).
    page.run("document.activeElement?.blur(); return 1")
    page.focus_in()
    ring = "const a = document.activeElement; const s = a?.closest('.cp-wheel-slot'); const m = s?.querySelector('.cp-wheel-mark path[data-corner]:not([style*=none])'); const p = s && [...s.querySelectorAll('.cp-wheel-mark path')].find((x) => getComputedStyle(x).display !== 'none'); return [s?.dataset.i ?? null, a?.matches(':focus-visible') ?? false, p ? getComputedStyle(p).stroke + ' ' + getComputedStyle(p).strokeWidth : null]"
    for k, name in ((Gdk.KEY_Tab, 'Tab'), (Gdk.KEY_Right, 'Right'), (Gdk.KEY_Right, 'Right'), (Gdk.KEY_Left, 'Left')):
        page.key(k)
        page.sleep(100)
        i, vis, stroke = page.run(ring)
        report.append(f'key {name}: focus on key {i}, :focus-visible {vis}, its outline {stroke}')
    page.snapshot(os.path.join(out, 'hit-focus.png'), 436, 436)
    with open(os.path.join(out, 'hit-maps.json'), 'w') as f:
        json.dump(maps, f)
    txt = '\n'.join(report)
    print(txt, flush=True)
    with open(os.path.join(out, 'hit.txt'), 'w') as f:
        f.write(txt + '\n')


# ---- What the engine knows of the CSS the panels use: parsed, and computed where it matters.
FEATURES = r"""
const sup = (p, v) => CSS.supports(p, v);
const probe = (css, prop, pseudo) => { const e = document.createElement('div'); e.style.cssText = css; document.body.append(e); const v = getComputedStyle(e, pseudo)[prop]; e.remove(); return v; };
const box = document.createElement('div');
box.innerHTML = `<div id="cq" style="container-type:size;width:200px;height:100px"><div id="cqi" style="width:50cqw;height:50cqh;font-size:10cqmin"></div></div><style>@container (min-width: 150px) { #cqi { color: rgb(1, 2, 3) } } #has:has(> i) { color: rgb(4, 5, 6) } .nest { & > b { color: rgb(7, 8, 9) } }</style><div id="has"><i></i></div><div class="nest"><b id="nb"></b></div>`;
document.body.append(box);
const cqi = getComputedStyle(document.getElementById('cqi'));
const r = {
  'clip-path: path()': sup('clip-path', "path('M0 0 L10 0 L0 10 Z')") && probe("clip-path: path('M0 0 L10 0 L0 10 Z')", 'clipPath'),
  'clip-path: var() holding path()': probe("--k: path('M0 0 L10 0 L0 10 Z'); clip-path: var(--k)", 'clipPath'),
  ':has()': CSS.supports('selector(:has(a))') && getComputedStyle(document.getElementById('has')).color,
  'container units (cqw/cqh/cqmin)': [cqi.width, cqi.height, cqi.fontSize].join(' '),
  '@container': cqi.color,
  'color-mix(in srgb)': probe('color: color-mix(in srgb, red 50%, blue)', 'color'),
  'color-mix(in oklab)': probe('color: color-mix(in oklab, red 50%, transparent)', 'color'),
  'color-mix with %-calc': probe('--g: 0.4; color: color-mix(in srgb, red min(42%, calc(var(--g) * 100%)), transparent)', 'color'),
  '@property / registerProperty': typeof CSS.registerProperty === 'function',
  'CSS nesting': getComputedStyle(document.getElementById('nb')).color,
  'inset': probe('position:absolute; inset: 1px 2px 3px 4px', 'left'),
  'aspect-ratio': probe('width: 40px; aspect-ratio: 1', 'height'),
  'text-wrap: balance': sup('text-wrap', 'balance'),
  'font-variant-numeric: tabular-nums': probe('font-variant-numeric: tabular-nums', 'fontVariantNumeric'),
  'steps() timing': sup('transition-timing-function', 'steps(3, end)'),
  'transition-behavior': sup('transition-behavior', 'allow-discrete'),
  'translate / scale properties': [sup('translate', '10px 5px'), sup('scale', '0.9')].join(' '),
  'round() in CSS': sup('top', 'round(50%, 1px)'),
  'backdrop-filter': sup('backdrop-filter', 'blur(4px)') || sup('-webkit-backdrop-filter', 'blur(4px)'),
  'mask / mask-image': [sup('mask', 'radial-gradient(#000, transparent)'), sup('mask-image', 'linear-gradient(#000, transparent)'), sup('-webkit-mask', 'radial-gradient(#000, transparent)')].join(' '),
  'scrollbar-gutter': sup('scrollbar-gutter', 'stable'),
  'overflow: clip': sup('overflow', 'clip'),
  'linear() easing': sup('transition-timing-function', 'linear(0, 1)'),
  ':focus-visible': CSS.supports('selector(:focus-visible)'),
  'content-visibility': sup('content-visibility', 'auto'),
  'repeating-conic-gradient': sup('background', 'repeating-conic-gradient(from 0deg at 10px 10px, red 0 3deg, blue 3deg 6deg)'),
  'paint-order': sup('paint-order', 'stroke'),
  'dvh': sup('height', '100dvh'),
  'oklch()': sup('color', 'oklch(0.7 0.1 200)'),
  'prefers-reduced-motion': matchMedia('(prefers-reduced-motion: reduce)').matches ? 'reduce' : 'no-preference',
  'hover: hover': matchMedia('(hover: hover)').matches,
  'pointer: fine': matchMedia('(pointer: fine)').matches,
  'getAnimations': typeof document.getAnimations,
  'userAgent': navigator.userAgent,
};
box.remove();
return r;
"""


# Every rule of the page's style sheets (app.css, designer, overlay) as this engine kept it: a selector
# it cannot parse drops the rule, a value it does not know drops the declaration. Set beside another
# engine's list (the same JS runs anywhere), what is missing is what this one ignores.
RULES = r"""
await import('/src/overlay.css');
const out = [];
const walk = (rules, at) => {
  for (const r of rules) {
    if (r.cssRules && !(r instanceof CSSStyleRule)) { walk(r.cssRules, `${at}${r.constructor.name.replace('CSS', '').replace('Rule', '')}(${r.conditionText ?? r.media?.mediaText ?? r.name ?? ''}) `); continue; }
    if (r instanceof CSSStyleRule) {
      const props = []; for (let i = 0; i < r.style.length; i++) props.push(r.style[i]);
      out.push(`${at}${r.selectorText} { ${props.sort().join(' ')} }`);
      if (r.cssRules?.length) walk(r.cssRules, `${at}${r.selectorText} > `);
    } else if (r instanceof CSSKeyframesRule) out.push(`${at}@keyframes ${r.name} (${r.cssRules.length})`);
    else if (r.constructor.name === 'CSSPropertyRule') out.push(`${at}@property ${r.name}`);
  }
};
for (const sh of document.styleSheets) { try { walk(sh.cssRules, ''); } catch (e) { out.push(`unreadable ${sh.href}`); } }
return out;
"""


def features(page, port, out):
    # The contact sheet's page: every designer style sheet is loaded with its components; the overlay's on top.
    page.load(f'http://127.0.0.1:{port}/scripts/render/index.html')
    with open(os.path.join(out, 'rules.json'), 'w') as f:
        json.dump(sorted(page.run(RULES)), f, indent=0)
    page.load(f'http://127.0.0.1:{port}/scripts/render/motion.html')
    r = page.run(FEATURES)
    txt = '\n'.join(f'{k}: {v}' for k, v in r.items())
    print(txt, flush=True)
    with open(os.path.join(out, 'features.txt'), 'w') as f:
        f.write(txt + '\n')


# ---- Motion: render-motion.cjs's own scenarios and checks, its timeline played in WebKit.
# Its SCENARIOS (values over time, windows worth seeing) and analyse() are read from that file
# by node, so both engines run the same trip and are judged by the same lines.
MOTION_JS = r"""
const fs = require('node:fs');
const [file, what, arg] = process.argv.slice(1);
const src = fs.readFileSync(file, 'utf8');
const body = src.slice(src.indexOf('// ---- Values'), src.indexOf('// ---- Contact sheets'));
const { SCENARIOS, analyse } = new Function(`${body}; return { SCENARIOS, analyse };`)();
if (what === 'scenarios') {
  const out = {};
  for (const [n, sc] of Object.entries(SCENARIOS)) { const { steps, until } = sc.make(); out[n] = { spec: sc.spec, sample: sc.sample, patch: sc.patch ?? {}, extra: { ...(sc.extra ?? {}), team: !!sc.team }, steps, until, windows: sc.windows ?? [] }; }
  console.log(JSON.stringify(out));
} else {
  const [name, mode] = arg.split(':');
  console.log(analyse(name, mode, JSON.parse(fs.readFileSync(0, 'utf8'))));
}
"""
MOTION_FILE = os.path.join(APP, 'scripts', 'render-motion.cjs')


def motion(page, port, names, out, lines):
    all_ = json.loads(subprocess.run(['node', '-e', MOTION_JS, MOTION_FILE, 'scenarios'], capture_output=True, text=True, check=True).stdout)
    for n in names:
        if n not in all_:
            raise SystemExit(f'no scenario "{n}" in render-motion.cjs: {", ".join(all_)}')
        sc = all_[n]
        page.load(f'http://127.0.0.1:{port}/scripts/render/motion.html')
        spec = sc['spec']
        page.settle_size(spec['w'] + 16, spec['h'] + 16)
        page.run(f"return window.mountStage({json.dumps(spec)}, {json.dumps(sc['sample'])}, {json.dumps(sc['patch'])}, {json.dumps(sc['extra'])})")
        # A real pointer from outside (GTK input to the WebView), at its step's time; the page plays the rest.
        where = lambda sel: page.run(f"const r = document.querySelector({json.dumps(sel)}).getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]") if sel else [spec['w'] + 12, spec['h'] + 12]
        mouse = []
        for st in sc['steps']:
            p = st.get('pointer')
            if p:
                kind = 'down' if p.get('down') else 'up' if p.get('up') else 'move'
                mouse.append((st['at'], kind, where(p['move'] if 'move' in p else p.get('down') or p.get('up'))))
        steps = [{k: v for k, v in st.items() if k != 'pointer'} for st in sc['steps']]
        page.run(f"window.__res = null; window.runTimeline({json.dumps(steps)}, {sc['until']}).then((r) => (window.__res = r)); return 1")
        t0 = time.monotonic()
        d = os.path.join(out, f'motion-{n}')
        os.makedirs(d, exist_ok=True)
        # Snapshots at the windows' times (at most 16 a window: a snapshot takes a frame or two).
        events = [(t, 'pointer', (k, xy)) for t, k, xy in mouse]
        for w, a, b, *e in sc['windows']:
            step = max(e[0] if e else 80, (b - a) // 15)
            events += [(t, 'shot', w) for t in range(a, b + 1, step)]
        for t, kind, x in sorted(events, key=lambda v: v[0]):
            page.pump(lambda: (time.monotonic() - t0) * 1000 >= t, sc['until'] / 1000 + 30)
            if kind == 'pointer':
                page.pointer(x[0], *x[1])
            else:
                late = round((time.monotonic() - t0) * 1000)
                page.snapshot(os.path.join(d, f'{x}-{t:05d}-at{late}.png'), spec['w'] + 16, spec['h'] + 16)
        page.pump(lambda: page.run('return !!window.__res'), sc['until'] / 1000 + 60)
        r = page.run('return window.__res')
        r['epoch'] = 0
        with open(os.path.join(d, 'frames.json'), 'w') as f:
            json.dump(r, f)
        rep = subprocess.run(['node', '-e', MOTION_JS, MOTION_FILE, 'analyse', f'{n}:on'], input=json.dumps(r), capture_output=True, text=True, check=True).stdout.rstrip()
        txt = f'== {n} (WebKit, motion on)\n{rep}'
        print(txt, flush=True)
        with open(os.path.join(d, 'report.txt'), 'w') as f:
            f.write(txt + '\n')
        lines.extend(f'motion {n} | {x}' for x in rep.splitlines() if x.startswith('FAIL'))


def main():
    p = argparse.ArgumentParser(description=__doc__.split('\n')[0])
    p.add_argument('--out', required=True)
    for o in ('panels', 'designs', 'looks', 'frames'):
        p.add_argument(f'--{o}', default='')
    p.add_argument('--samples', default='auto')
    p.add_argument('--cells', default='default')
    p.add_argument('--hit', action='store_true')
    p.add_argument('--features', action='store_true')
    p.add_argument('--motion', default='')
    p.add_argument('--reduced', default='yes', help='prefers-reduced-motion for the sheets (yes, as render-builtins)')
    p.add_argument('--strict', action='store_true')
    a = p.parse_args()
    out = os.path.abspath(a.out)
    os.makedirs(out, exist_ok=True)
    profile = tempfile.mkdtemp(prefix='render-webkit-')
    # Stopped from outside: still stop Vite and remove the cache (the finally below).
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(2))
    server = None
    lines = []
    try:
        server, port = vite(profile)
        if a.features:
            features(Page(reduced=False), port, out)
        if a.hit:
            hit(Page(reduced=True), port, out, lines)
        if a.panels or a.designs or not (a.hit or a.features or a.motion):
            sheets(Page(reduced=a.reduced == 'yes'), port, a, out, lines)
        if a.motion:
            motion(Page(reduced=False), port, [x for x in a.motion.split(',') if x], out, lines)
    finally:
        if server:
            server.send_signal(signal.SIGTERM)
            try:
                server.wait(10)
            except subprocess.TimeoutExpired:
                server.kill()
        shutil.rmtree(profile, ignore_errors=True)
    with open(os.path.join(out, 'findings.txt'), 'w') as f:
        f.write('\n'.join(lines) + ('\n' if lines else ''))
    print('\n'.join(lines) if lines else 'No findings.')
    sys.exit(1 if a.strict and lines else 0)


if __name__ == '__main__':
    main()
