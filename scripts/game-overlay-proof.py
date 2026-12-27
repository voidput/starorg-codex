#!/usr/bin/env python3
"""Shows that the game overlay's window works, in a KWin of its own that no one sees.

Starts `kwin_wayland --virtual` with its own runtime folder, session bus, HOME and settings, a
fullscreen window that plays the game and notes every click, key and focus change, and
`app/src-tauri/examples/game-overlay-proof.rs`, which drives the real window code. Input goes in
through KWin's fake input protocol, so it stays inside that KWin. Never touches the desktop it
is started from.

    cargo build -p starorg-codex-app --example game-overlay-proof
    python3 scripts/game-overlay-proof.py layer-shell --lib DIR --shot out.png
    python3 scripts/game-overlay-proof.py kwin-rule --shot out.png

`host` runs the whole of it instead (examples/game-overlay-host-proof.rs): the game starts and
stops, hide and show by a second launch, a page that is killed, another monitor, a preview. With
--lib by the layer shell, without by the KWin rule.

    cargo build -p starorg-codex-app --example game-overlay-host-proof --features mock-backend
    python3 scripts/game-overlay-proof.py host --lib DIR

`arrange` is Build on screen (it was Arrange on screen) with the same program: the pointer and the keys go to the overlay
and back to the game, by Esc, by --overlay, after a save, with a page that is killed, a page that
hangs and a host that hangs.

    python3 scripts/game-overlay-proof.py arrange --lib DIR

`arrange-page` is the same with the app's own built pages (app/dist), the main window's included:
its button starts it, a real pointer drags a part and presses Save, Save as a copy and Cancel on the
bar, and what the app saved is read back.

    (cd app && npm run build)
    python3 scripts/game-overlay-proof.py arrange-page --lib DIR

`front` is "Only while the game is in front" on Linux: KWin with XWayland, the stand-in game a native
Wayland window (app id starcitizen.exe), then an X window with Wine's class, read by KWin's script and
(the X one) by the X server; another window focused over it, a Wayland one and an X one: the overlay
goes, and comes back with the focus on the game. KWin's script is gone when the switch is off and
when the app quits. Also says what the X root
reports in each case (`_NET_ACTIVE_WINDOW`, `_NET_WM_PID`, `WM_CLASS`, read with xprop). With
--lib by the layer shell, without by the KWin rule.

    python3 scripts/game-overlay-proof.py front --lib DIR
    python3 scripts/game-overlay-proof.py front

`pictures` runs the app's own built pages in it (app/dist) with a design that holds the party
panel, clicks through a part, kills the overlay's page beside the open app window, and saves
PREFIX-settings-page.png and PREFIX-SIZE.png:

    (cd app && npm run build)
    python3 scripts/game-overlay-proof.py pictures --lib DIR --size 4096x1728 --scale 1.25 --shot PREFIX

A picture of the overlay is put together: what the window under it draws, and over it what the
overlay's window draws, at the place KWin gives it. It is no picture of the screen. It fails when a
part of the design is not in it, also without --shot. The picture of the settings page is WebKit's own
of that page: the game covers that window, so KWin asks it for no frame.

Without a graphics card in reach (/dev/dri hidden, the safe way beside a running desktop) KWin
composes without GL: its own screenshots crash it, and a window is asked for one picture and no
more: a page is drawn on only while its window is asked again and again (a first run without that
said "Showing" over a blank picture). Then `layer-shell` and `kwin-rule` skip what needs a picture of the screen and move the
window while it is hidden. `host` asks the window what it drew, with or without a card.

DIR holds libgtk-layer-shell.so.0 when the system has none. Needs KWin 6, python-dbus,
python-gobject (GTK 3) and Pillow. Rendering is on the CPU.
"""

import argparse
import json
import os
import re
import shutil
import signal
import socket
import struct
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
SIZE = (1640, 692)  # each nested screen in logical px, 21:9 (--size: its pixels)
SOCKET = "wayland-overlay-proof"
TITLE = "StarOrg Codex game overlay"
GAME = "stand-in for the game"
CARD = os.path.exists("/dev/dri")  # a graphics card in reach
failures = []


def check(what, ok, seen=""):
    print(f"{'PASS' if ok else 'FAIL'}  {what}{f'  [{seen}]' if seen != '' else ''}", flush=True)
    if not ok:
        failures.append(what)


# --- what a picture shows ------------------------------------------------------------------


def places(parts, monitor, window, scale=1, canvas=(1920, 1080)):
    """Where each part with a panel is in the window's picture, in its pixels: the design kept
    together in the middle of the monitor. Alerts come and go, so they are left out."""
    k = min(monitor[0] / canvas[0], monitor[1] / canvas[1])
    left, top = (monitor[0] - canvas[0] * k) / 2 - window[0], (monitor[1] - canvas[1] * k) / 2 - window[1]
    out = {}
    for p in parts:
        if "panel" in p:
            x, y = left + p["x"] * canvas[0] * k, top + p["y"] * canvas[1] * k
            box = (x, y, x + p["w"] * canvas[0] * k, y + p["h"] * canvas[1] * k)
            out[p["id"]] = tuple(round(n * scale) for n in box)
    return out


def not_drawn(picture, boxes):
    """The parts of which a picture (RGBA) shows nothing one could see: less than a hundredth of
    their place, or only a breath of it, as in a fade that never went on."""
    out = []
    for name, box in boxes.items():
        alpha = picture.crop(box).getchannel("A").histogram()
        if sum(alpha[96:]) < 0.01 * max(1, sum(alpha)):
            out.append(name)
    return out


# --- the window under the overlay ---------------------------------------------------------


def paint_game(cr, width, height):
    for i in range(12):
        cr.set_source_rgb(0.10 + i * 0.03, 0.22, 0.16)
        cr.rectangle(i * width / 12, 0, width / 12 + 1, height)
        cr.fill()
    cr.set_source_rgb(1, 1, 1)
    cr.set_font_size(30)
    cr.move_to(width / 2 - 260, height / 2)
    cr.show_text("fullscreen window under the overlay")


def game(x11=False, other=False, app_id=False):
    if x11 or other == "x11":
        os.environ["GDK_BACKEND"] = "x11"
    import gi

    gi.require_version("Gdk", "3.0")
    gi.require_version("Gtk", "3.0")
    from gi.repository import Gdk, GLib, Gtk

    if app_id:
        # A native Wayland window with the app id a Wayland Wine gives StarCitizen.exe.
        GLib.set_prgname("starcitizen.exe")

    w = Gtk.Window(title="another window" if other else GAME)
    if x11 and not other:
        # What Wine names a window of StarCitizen.exe.
        w.set_wmclass("starcitizen.exe", "starcitizen.exe")
    say = lambda *a: print(*a, flush=True)  # noqa: E731
    area = Gtk.DrawingArea()

    def draw(_, cr):
        paint_game(cr, area.get_allocated_width(), area.get_allocated_height())

    area.connect("draw", draw)
    w.add(area)
    area.add_events(Gdk.EventMask.BUTTON_PRESS_MASK | Gdk.EventMask.POINTER_MOTION_MASK)
    # `or True`: handled here, so GTK does not hand the same click to the window as well.
    area.connect("button-press-event", lambda _, e: say("click", round(e.x), round(e.y)) or True)
    w.connect("key-press-event", lambda _, e: say("key", e.hardware_keycode - 8))
    w.connect("focus-in-event", lambda *_: say("focus-in"))
    w.connect("focus-out-event", lambda *_: say("focus-out"))
    w.connect("destroy", Gtk.main_quit)
    if other:
        w.set_default_size(500, 400)
        w.move(100, 100)
    else:
        w.fullscreen()
    w.show_all()
    Gtk.main()


# --- the nested session -------------------------------------------------------------------


class FakeInput:
    """org_kde_kwin_fake_input over a bare Wayland socket."""

    def __init__(self, path):
        self.sock = socket.socket(socket.AF_UNIX)
        self.sock.connect(path)
        self.send(1, 1, struct.pack("<I", 2))  # wl_display.get_registry
        self.sync(3)
        found = None
        for obj, op, body in self.read_until(3):
            if obj == 2 and op == 0:
                name, length = struct.unpack_from("<II", body)
                if body[8 : 8 + length - 1] == b"org_kde_kwin_fake_input":
                    found = name
        if found is None:
            raise SystemExit("KWin does not offer fake input to this script")
        text = b"org_kde_kwin_fake_input\0"
        self.send(2, 0, struct.pack("<II", found, len(text)) + text + struct.pack("<II", 4, 4))
        why = b"test\0\0\0\0"
        self.send(4, 0, struct.pack("<I", 5) + why + struct.pack("<I", 5) + why)
        self.next = 5

    def send(self, obj, op, body=b""):
        self.sock.sendall(struct.pack("<II", obj, (len(body) + 8) << 16 | op) + body)

    def sync(self, new):
        self.send(1, 0, struct.pack("<I", new))

    def read_until(self, callback):
        out, buf = [], b""
        self.sock.settimeout(5)
        while True:
            buf += self.sock.recv(65536)
            while len(buf) >= 8:
                obj, word = struct.unpack_from("<II", buf)
                if len(buf) < word >> 16:
                    break
                body, buf = buf[8 : word >> 16], buf[word >> 16 :]
                if obj == 1 and word & 0xFFFF == 0:
                    raise SystemExit(f"Wayland error {body!r}")
                if obj == callback:
                    return out
                out.append((obj, word & 0xFFFF, body))

    def done(self):
        self.sync(self.next)
        self.read_until(self.next)
        self.next += 1
        time.sleep(0.25)

    def click(self, x, y):
        self.send(4, 9, struct.pack("<ii", int(x * 256), int(y * 256)))
        self.done()
        for state in (1, 0):
            self.send(4, 2, struct.pack("<II", 0x110, state))
            self.done()

    def drag(self, start, by):
        """From `start` in ten steps. Alt is not held: it snaps as for a player."""
        self.send(4, 9, struct.pack("<ii", int(start[0] * 256), int(start[1] * 256)))
        self.done()
        self.send(4, 2, struct.pack("<II", 0x110, 1))
        self.done()
        for n in range(1, 11):
            x, y = (a + d * n / 10 for a, d in zip(start, by))
            self.send(4, 9, struct.pack("<ii", int(x * 256), int(y * 256)))
            self.done()
        self.send(4, 2, struct.pack("<II", 0x110, 0))
        self.done()

    def key(self, code):
        for state in (1, 0):
            self.send(4, 10, struct.pack("<II", code, state))
            self.done()


class Kwin:
    """KWin's own view: a script that answers over the bus, as GameHail's kwinplace.py does."""

    def __init__(self):
        import dbus
        import dbus.mainloop.glib
        import dbus.service
        from gi.repository import GLib

        dbus.mainloop.glib.DBusGMainLoop(set_as_default=True)
        self.bus, self.loop = dbus.SessionBus(), GLib.MainContext.default()
        self.answer = None
        outer = self

        class Ear(dbus.service.Object):
            @dbus.service.method("tools.starorg.Proof", in_signature="s")
            def told(self, text):
                outer.answer = json.loads(text)

        self.ear = Ear(self.bus, "/proof")
        self.count = 0

    def ask(self, expression):
        import dbus

        self.count += 1
        name = f"proof{self.count}"
        file = Path(os.environ["XDG_RUNTIME_DIR"]) / f"{name}.js"
        file.write_text(
            f'callDBus({json.dumps(self.bus.get_unique_name())}, "/proof", "tools.starorg.Proof",'
            f' "told", JSON.stringify({expression}));'
        )
        scripting = dbus.Interface(
            # Without introspection: python-dbus trips over loadScript's two signatures.
            self.bus.get_object("org.kde.KWin", "/Scripting", introspect=False),
            "org.kde.kwin.Scripting",
        )
        number = scripting.loadScript(str(file), name)
        self.answer = None
        script = self.bus.get_object("org.kde.KWin", f"/Scripting/Script{number}")
        script.run(dbus_interface="org.kde.kwin.Script")
        end = time.time() + 5
        while self.answer is None and time.time() < end:
            self.loop.iteration(False)
            time.sleep(0.01)
        scripting.unloadScript(name)
        return self.answer

    def windows(self):
        return self.ask(
            "workspace.windowList().map(w => ({caption: w.caption, cls: String(w.resourceClass),"
            " layer: w.layer, stack: w.stackingOrder, active: w.active, fullScreen: w.fullScreen,"
            " wantsInput: w.wantsInput, skipTaskbar: w.skipTaskbar, skipSwitcher: w.skipSwitcher,"
            " output: w.output && w.output.name, onAllDesktops: w.onAllDesktops, pid: w.pid,"
            " layerShell: w.hasOwnProperty('layerShell') ? w.layerShell : undefined,"
            " normal: w.normalWindow, x: w.frameGeometry.x, y: w.frameGeometry.y,"
            " w: w.frameGeometry.width, h: w.frameGeometry.height}))"
        )

    def active(self):
        return self.ask("workspace.activeWindow ? workspace.activeWindow.caption : ''")

    def shot(self, path):
        if not CARD:
            print("SKIP  a picture of the screen: no graphics card in reach", flush=True)
            return None
        import dbus
        from PIL import Image

        r, w = os.pipe()
        chunks = []

        def pump():
            with os.fdopen(r, "rb") as f:
                chunks.append(f.read())

        t = threading.Thread(target=pump, daemon=True)
        t.start()
        meta = self.bus.get_object("org.kde.KWin", "/org/kde/KWin/ScreenShot2").CaptureWorkspace(
            {}, dbus.types.UnixFd(w), dbus_interface="org.kde.KWin.ScreenShot2"
        )
        os.close(w)
        t.join(10)
        # QImage::Format: 16 to 18 are RGBA bytes, 4 to 6 (32-bit words) are BGRA in memory.
        order = "RGBA" if int(meta["format"]) in (16, 17, 18) else "BGRA"
        image = Image.frombuffer(
            "RGBA", (int(meta["width"]), int(meta["height"])), chunks[0], "raw", order,
            int(meta["stride"]), 1,
        ).convert("RGB")  # fmt: skip
        if path:
            image.save(path)
        return image


class Process:
    """A program whose lines of output are kept."""

    def __init__(self, argv, env=None, log=None):
        self.p = subprocess.Popen(
            argv, env={**os.environ, **(env or {})}, text=True, bufsize=1,
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=log or subprocess.DEVNULL,
        )  # fmt: skip
        self.lines = []
        threading.Thread(target=self._read, daemon=True).start()

    def _read(self):
        for line in self.p.stdout:
            self.lines.append(line.strip())

    def tell(self, command, wait=20):
        at = len(self.lines)
        self.p.stdin.write(command + "\n")
        self.p.stdin.flush()
        end = time.time() + wait
        while time.time() < end:
            for line in self.lines[at:]:
                if line.startswith(("ok", "err")):
                    return line
            if self.p.poll() is not None:
                return f"dead, code {self.p.returncode}"
            time.sleep(0.02)
        return "no answer"

    def stop(self):
        if self.p.poll() is None:
            self.p.terminate()
            try:
                self.p.wait(5)
            except subprocess.TimeoutExpired:
                self.p.kill()


def children(pid):
    out = []
    for p in Path("/proc").iterdir():
        try:
            fields = (p / "stat").read_text().rsplit(")", 1)[1].split()
            if fields[0] != "Z" and int(fields[1]) == pid:
                out += [(int(p.name), (p / "comm").read_text().strip()), *children(int(p.name))]
        except (OSError, ValueError, IndexError):
            continue
    return out


def screen_two(*words):
    """The second monitor, as from the desktop's settings."""
    subprocess.run(["kscreen-doctor", *(f"output.Virtual-1.{w}" for w in words)], timeout=20,
                   env={**os.environ, "KSCREEN_BACKEND_INPROCESS": "1"},
                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)  # fmt: skip


def footprint(pid):
    rss = re.search(r"VmRSS:\s+(\d+)", Path(f"/proc/{pid}/status").read_text())
    pages = [p for p, name in children(pid) if name.startswith("WebKitWebProces")]
    return {
        "fds": len(os.listdir(f"/proc/{pid}/fd")),
        "threads": len(os.listdir(f"/proc/{pid}/task")),
        "pages": len(pages),
        "rss_mb": int(rss[1]) // 1024,
    }


def input_regions(log):
    """From WAYLAND_DEBUG: for every surface that was a window, whether it takes input."""
    text = Path(log).read_text(errors="replace")
    filled, regions, roles = set(), {}, []
    for line in text.splitlines():
        if m := re.search(r"create_region\(new id wl_region[#@](\d+)", line):
            filled.discard(m[1])
        elif m := re.search(r"wl_region[#@](\d+)\.add\(", line):
            filled.add(m[1])
        elif m := re.search(
            r"wl_surface[#@](\d+)\.set_input_region\((?:wl_region[#@](\d+)|nil)", line
        ):
            if m[1] in regions:
                roles[regions[m[1]]] = "all" if m[2] is None or m[2] in filled else "empty"
        elif m := re.search(
            r"(?:get_layer_surface|get_xdg_surface)\(new id \S+, wl_surface[#@](\d+)", line
        ):
            # Ids are used again, so a surface is known by its place in the list.
            regions[m[1]] = len(roles)
            roles.append("never set")
    return roles


def inner(args):
    runtime = Path(os.environ["XDG_RUNTIME_DIR"])
    kwin_log = open(runtime / "kwin.log", "w")
    locks = set(Path("/tmp").glob(".X*-lock"))
    kwin_p = subprocess.Popen(
        ["kwin_wayland", "--virtual", "--socket", SOCKET, "--width", str(args.pixels[0]), "--height", str(args.pixels[1]),
         "--output-count", "2", "--no-lockscreen",
         "--no-global-shortcuts", *(["--xwayland"] if args.route == "front" else [])],
        stdout=kwin_log, stderr=kwin_log,
    )  # fmt: skip
    started = [kwin_p]
    try:
        for _ in range(100):
            if (runtime / SOCKET).exists():
                break
            time.sleep(0.1)
        os.environ.update(WAYLAND_DISPLAY=SOCKET, GDK_BACKEND="wayland")
        os.environ.pop("DISPLAY", None)
        os.environ.pop("XAUTHORITY", None)
        time.sleep(2)
        if args.route == "front":
            # The nested XWayland: its display is the lock that is new, its cookie in our runtime folder.
            for _ in range(50):
                new = set(Path("/tmp").glob(".X*-lock")) - locks
                if new:
                    break
                time.sleep(0.2)
            new = sorted(new)
            if not new:
                raise SystemExit("KWin started no XWayland")
            os.environ["DISPLAY"] = ":" + new[0].name[2:-5]
            auth = sorted(runtime.glob("xauth_*"))
            if auth:
                os.environ["XAUTHORITY"] = str(auth[0])
            print(f"      nested X display {os.environ['DISPLAY']}", flush=True)
        if args.scale != 1:
            # KWin's own --scale only makes a virtual screen larger.
            subprocess.run(
                ["kscreen-doctor", f"output.Virtual-0.scale.{args.scale}",
                 f"output.Virtual-1.scale.{args.scale}",
                 f"output.Virtual-1.position.{SIZE[0]},0"],
                env={**os.environ, "KSCREEN_BACKEND_INPROCESS": "1"}, timeout=20,
                stdout=kwin_log, stderr=kwin_log,
            )  # fmt: skip
            time.sleep(1)
        {"host": prove_host, "front": prove_front, "arrange": prove_arrange, "arrange-page": prove_arrange_page, "pictures": prove_pictures}.get(args.route, prove)(args, runtime, started)
    finally:
        for p in reversed(started):
            p.stop() if isinstance(p, Process) else p.terminate()
        kwin_p.wait(10)
        if args.keep_logs:
            shutil.copytree(
                runtime, args.keep_logs, dirs_exist_ok=True,
                ignore=lambda d, names: [n for n in names if not n.endswith((".log", "rulesrc"))],
            )  # fmt: skip
    print(f"{len(failures)} failed" if failures else "all passed")
    raise SystemExit(bool(failures))


def prove(args, runtime, started):
    layer_shell = args.route == "layer-shell"
    kwin, fake = Kwin(), FakeInput(str(runtime / SOCKET))
    under = Process([sys.executable, __file__, "--game"])
    started.append(under)
    time.sleep(2)
    fake.click(800, 600)
    check("the stand-in for the game is focused and fullscreen", kwin.active() == GAME)

    env = {"WAYLAND_DEBUG": "client"}
    if args.lib and layer_shell:
        env["LD_LIBRARY_PATH"] = args.lib
    log = runtime / "overlay.log"
    app = Process([args.example], env, open(log, "w"))
    started.append(app)

    support = app.tell("support", 60)
    print("      " + support)
    if layer_shell:
        check("the layer shell is found", "LayerShell" in support and "reason: None" in support)
    else:
        check(
            "without the library KDE is offered the rule, not yet installed",
            "KwinRule" in support and "LibraryMissing" in support and "needs_rule: true" in support,
        )
        check("no window without the rule", app.tell("open").startswith("err the KWin rule"))
        rules = Path(os.environ["XDG_CONFIG_HOME"]) / "kwinrulesrc"
        # Not in KWin's own key order, so a rewrite of the file by KWin would show. (KWin drops a
        # rule that forces nothing on any reconfigure, so there is none here.)
        before = (
            "[General]\nOrder=mine\n\n[mine]\nwmclassmatch=1\nwmclass=mpv\n"
            "Description=Someone else's\naboverule=2\nabove=true\n"
        )
        rules.write_text(before)
        check("the rule goes in", app.tell(f"rule-on 0 0 {SIZE[0]} {SIZE[1]}") == "ok ok")
        time.sleep(2)
        kept = rules.read_text().replace(",starorg-codex-overlay", "")
        check("KWin and we leave the player's own rules alone", kept.startswith(before), kept)

    def overlay():
        return next((w for w in kwin.windows() or [] if mine(w)), None)

    def mine(w):
        return w["pid"] == app.p.pid

    under.lines.clear()
    opened = app.tell("open", 60)
    check("it opens hidden", opened.startswith("ok"), opened)
    time.sleep(1)
    check("hidden, there is no surface at all", overlay() is None)
    check("it shows", app.tell("show") == "ok ok")
    time.sleep(3)
    windows = kwin.windows()
    seen = next((w for w in windows if mine(w)), {})
    below = next(w for w in windows if w["caption"] == GAME)
    print("      KWin: " + json.dumps(seen))
    print("      KWin: " + json.dumps(below))
    if not seen:
        return check("KWin has the window", False)
    check("it covers the monitor", [seen.get(k) for k in "xywh"] == [0, 0, *SIZE])
    check("it is on a higher layer than the fullscreen window", seen["layer"] > below["layer"],
          f"{seen['layer']} over {below['layer']}")  # fmt: skip
    check("it is stacked over the fullscreen window", seen["stack"] > below["stack"])
    check("not in the taskbar and the switcher", seen["skipTaskbar"] and seen["skipSwitcher"])
    check("on every virtual desktop", seen["onAllDesktops"])
    check("the game kept the focus", kwin.active() == GAME and "focus-out" not in under.lines)

    image = kwin.shot(args.shot)
    # The page's pink corner and its box are over the game; the rest of the page is clear.
    if image:
        corner = image.getpixel((SIZE[0] - 20, SIZE[1] - 20))
        check("the page is drawn over the game", corner == (255, 48, 128), corner)
        clear = image.getpixel((SIZE[0] // 24, SIZE[1] - 60))
        check("the rest of it is clear", max(abs(a - b) for a, b in zip(clear, (26, 56, 41))) <= 2,
              clear)  # fmt: skip

    under.lines.clear()
    for at in ((60, 60), (1, 1), (SIZE[0] - 20, SIZE[1] - 20)):
        fake.click(*at)
    fake.key(30)
    clicks = [line for line in under.lines if line.startswith("click")]
    check("clicks on the overlay reach the game", len(clicks) == 3, clicks)
    check("keys reach the game", "key 30" in under.lines)
    check("clicking there moved no focus", kwin.active() == GAME and "focus-out" not in under.lines)

    if layer_shell:
        text = log.read_text(errors="replace")
        check("wire: a layer surface on the overlay layer",
              bool(re.search(r"get_layer_surface\(.*, 3, \"starorg-codex-overlay\"\)", text)))  # fmt: skip
        check("wire: no keyboard, exclusive zone -1",
              "set_keyboard_interactivity(0)" in text and "set_exclusive_zone(-1)" in text)  # fmt: skip
    regions = input_regions(log)
    check("wire: the input region is empty", regions == ["empty"], regions)

    # Without a graphics card this KWin asks no window for a second picture, so nothing changes
    # while shown. The host hides, places and shows; so does this then.
    if not CARD:
        app.tell("hide")
    app.tell("place 300 100 640 360")
    if not CARD:
        app.tell("show")
    time.sleep(1.5)
    now = overlay()
    check("it moves and shrinks" + " while shown" * CARD, [now[k] for k in "xywh"] == [300, 100, 640, 360],
          [now[k] for k in "xywh"])  # fmt: skip
    if args.shot:
        kwin.shot(str(Path(args.shot).with_suffix("")) + "-placed.png")
    under.lines.clear()
    fake.click(340, 140)
    check("clicks still go through there", under.lines[:1] == ["click 340 140"], under.lines)

    check("it hides", app.tell("hide") == "ok ok")
    time.sleep(1)
    check("hidden again, no surface is left", overlay() is None)
    app.tell("show")
    time.sleep(1.5)
    now = overlay() or {}
    check("shown again at the same place", [now.get(k) for k in "xywh"] == [300, 100, 640, 360])
    under.lines.clear()
    fake.click(340, 140)
    check("clicks still go through after that", under.lines[:1] == ["click 340 140"], under.lines)

    app.tell("place 50 40 640 360 1")
    time.sleep(1.5)
    now = overlay() or {}
    check("it moves to the second monitor while shown",
          [now.get(k) for k in "xywh"] == [SIZE[0] + 50, 40, 640, 360]
          and now["output"] == "Virtual-1", now.get("output"))  # fmt: skip
    app.tell("place 300 100 640 360 0")
    time.sleep(1.5)
    under.lines.clear()
    fake.click(340, 140)
    check("and back, with clicks going through", under.lines[:1] == ["click 340 140"], under.lines)

    prints = []
    for n in range(args.cycles):
        bad = [a for a in (app.tell("close"), app.tell("open"), app.tell("show"),
                           app.tell(f"text {n + 2}")) if not a.startswith("ok")]  # fmt: skip
        time.sleep(1.2)
        ours = [w for w in kwin.windows() if mine(w)]
        if bad or len(ours) != 1:
            check(f"round {n + 1}", False, (bad, len(ours)))
            break
        prints.append(footprint(app.p.pid))
    for n in (0, args.cycles // 2, args.cycles - 1):
        print(f"      after round {n + 1}: {prints[n]}")
    check(f"closed and opened {args.cycles} times", len(prints) == args.cycles)
    first, last = prints[1], prints[-1]
    check("no page, file or thread is left behind",
          last["pages"] <= first["pages"] and last["fds"] <= first["fds"] + 2
          and last["threads"] <= first["threads"] + 2)  # fmt: skip
    under.lines.clear()
    fake.click(60, 60)
    check("clicks still go through after the last one", under.lines[:1] == ["click 60 60"], under.lines)
    check("the game still has the focus", kwin.active() == GAME)

    regions = input_regions(log)
    check("wire: so it was for every surface it ever had",
          len(regions) > args.cycles and set(regions) == {"empty"},
          f"{len(regions)} surfaces, {set(regions)}")  # fmt: skip

    # A crash of the page's process: the app lives, says so once, and can open a new window.
    app.lines.clear()
    for pid, name in children(app.p.pid):
        if name.startswith("WebKitWebProces"):
            os.kill(pid, signal.SIGKILL)
    time.sleep(1.5)
    check("a killed page is told once and the app lives",
          app.p.poll() is None and app.lines.count("page-gone") == 1, app.lines)  # fmt: skip
    again = [app.tell("close"), app.tell("open"), app.tell("show")]
    check("a new window opens after it", all(a.startswith("ok") for a in again), again)
    time.sleep(1)

    app.tell("close")
    time.sleep(1)
    check("closed, KWin has no window of it", overlay() is None)
    if not layer_shell:
        check("the rule comes out", app.tell("rule-off") == "ok ok")
        check("the rules file is as it was", rules.read_text() == before,
              rules.read_text())
    app.p.stdin.write("quit\n")
    app.p.stdin.flush()
    try:
        code = app.p.wait(10)
    except subprocess.TimeoutExpired:
        code = "hangs"
    check("it ends by itself", code == 0, code)


def prove_host(args, runtime, started):
    kwin, fake = Kwin(), FakeInput(str(runtime / SOCKET))
    under = Process([sys.executable, __file__, "--game"])
    started.append(under)
    time.sleep(2)
    fake.click(800, 600)
    env = {"LD_LIBRARY_PATH": args.lib} if args.lib else {}
    app = Process([args.example], env, open(runtime / "overlay.log", "w"))
    started.append(app)

    def ask(command):
        got = app.tell(command, 60)
        return json.loads(got[3:]) if got.startswith("ok ") else {"refused": got}

    def pages():
        return [p for p, name in children(app.p.pid) if name.startswith("WebKitWebProces")]

    def overlay():
        return next((w for w in kwin.windows() or [] if w["pid"] == app.p.pid), None)

    def until(what, test, wait=12):
        """Waits for it; the seconds it took, or None."""
        start = time.time()
        while time.time() < start + wait:
            if test():
                took = round(time.time() - start, 1)
                check(what, True, f"{took} s")
                return took
            time.sleep(0.1)
        check(what, False, ask("status"))
        return None

    def is_on(state="shown"):
        return lambda: ask("status").get("state") == state and overlay()

    def why():
        return ask("status").get("reason")

    st = ask("status")
    check("off at first", (st["state"], st["reason"]) == ("off", "off"), st)
    check("off: no page process and no window", not pages() and not overlay())
    st = ask('set {"enabled": true, "design": "overlay-1"}')
    if not args.lib:
        check("without the library it says so and offers the rule",
              (st["reason"], st["rule_installed"]) == ("library-missing", False), st)  # fmt: skip
        ask("game on")
        time.sleep(4)
        check("no window and no rule by itself", not overlay() and not pages()
              and not (Path(os.environ["XDG_CONFIG_HOME"]) / "kwinrulesrc").exists())  # fmt: skip
        ask("game off")
        time.sleep(4)
        st = ask("rule on")
        check("the player's button adds it", st["rule_installed"] is True, st)
        time.sleep(1)
    check("on: it waits for the game", why() == "game-not-running", st)
    check("waiting: no page process", not pages())

    under.lines.clear()
    ask("game on")
    until("the game starts: it shows", is_on())
    time.sleep(1.5)
    seen = overlay()
    print("      KWin: " + json.dumps(seen))
    print("      status: " + json.dumps(ask("status")))
    if not seen:
        return check("KWin has the window", False)
    if args.shot:
        kwin.shot(args.shot)

    def drawn(x, y):
        """The colour the window draws at this point of the screen."""
        w = overlay()
        return w and ask(f"pixel {x - w['x']} {y - w['y']}")

    # 1920 x 1080 on 1640 x 692: 0.6407, so 1230 wide with 205 free at each side. The parts are at
    # 205 and at 205 + 861, 69 from the top; the stand-in page paints 60 px of each.
    spots = [drawn(x, 100) for x in (235, 1096)]
    check("its page got the design, the place, the values and the team, and not the settings",
          spots == [[250, 200, 150]] * 2, spots)  # fmt: skip
    clear = drawn(700, 100)
    check("between them it is clear", clear == [0, 0, 0], clear)
    if args.lib:
        check("the window is the box around the parts",
              [seen[k] for k in "xywh"] == [196, 61, 1248, 224], [seen[k] for k in "xywh"])  # fmt: skip
    fake.click(235, 100)
    check("a click on a part reaches the game", "click 235 100" in under.lines, under.lines)
    check("the game kept the focus", kwin.active() == GAME and "focus-out" not in under.lines)

    def second(word):
        p = subprocess.run([args.example, "--overlay", word], env={**os.environ, **env},
                           timeout=20, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)  # fmt: skip
        return p.returncode

    second("toggle")
    until("a second launch with --overlay toggle hides it", lambda: why() == "hidden")
    time.sleep(0.5)
    check("hidden, no surface is left", overlay() is None)
    second("toggle")
    until("and shows it again", is_on(), 4)

    # As the settings page does it: a choice from the app's own list.
    listed = ask("monitors")
    print("      monitors: " + json.dumps(listed))
    side = max(listed, key=lambda m: m["x"])
    choice = {"monitor_name": side["name"], "monitor_x": int(side["x"]), "monitor_y": int(side["y"])}
    ask("set " + json.dumps(choice))
    until("it moves to the other monitor", lambda: (overlay() or {}).get("output") == "Virtual-1")

    # Off and on before the list of monitors is read again (every 3 s): the surface went with it.
    screen_two("disable")
    screen_two("enable", f"position.{SIZE[0]},0")
    until("that monitor blinks: it is back there", lambda: is_on()()
          and (overlay() or {}).get("output") == "Virtual-1", 20)  # fmt: skip
    screen_two("disable")
    until("that monitor goes: the primary one, and the status says so",
          lambda: ask("status").get("monitor_missing")
          and (overlay() or {}).get("output") == "Virtual-0")  # fmt: skip
    ask('set {"monitor_name": null, "monitor_x": null, "monitor_y": null}')

    def kill_page():
        for pid in pages():
            os.kill(pid, signal.SIGKILL)
        time.sleep(0.5)

    for n in (1, 2):
        kill_page()
        check(f"page killed, time {n}: the app lives", app.p.poll() is None and not overlay())
        took = until("... and it opens again after a wait", is_on(), 20)
        check("... not at once", took and took > (1 if n == 1 else 8), took)
    kill_page()
    time.sleep(15)
    check("the third time it stays closed and says so", why() == "page-failed" and not pages())
    ask("retry")
    until("until the player asks", is_on())

    ask("game off")
    until("the game stops: window and page process are gone", lambda: not overlay() and not pages())
    ask('set {"enabled": false}')
    st = ask("preview")
    check("a preview needs no game and no switch", st.get("preview_left_s") == 20, st)
    until("it shows", is_on("preview"))
    time.sleep(1)
    spot = drawn(235, 100)
    check("with made-up values", spot == [250, 100, 150], spot)
    until("and goes by itself", lambda: ask("status")["state"] == "off" and not pages(), 25)
    if not args.lib:
        check("the rule comes out", ask("rule off")["rule_installed"] is False)
        ask("rule on")

    # Ended while it shows, as when the app closes over a running game.
    ask('set {"enabled": true}')
    ask("game on")
    until("on again", is_on())
    app.p.stdin.write("quit\n")
    app.p.stdin.flush()
    try:
        code = app.p.wait(10)
    except subprocess.TimeoutExpired:
        code = "hangs"
    check("it ends by itself", code == 0, code)


def x_root():
    """What the nested X root says of the window in front, as xprop reads it."""

    def prop(*a):
        r = subprocess.run(["xprop", *a], capture_output=True, text=True, timeout=5)
        return r.stdout.strip() or r.stderr.strip()

    active = prop("-root", "_NET_ACTIVE_WINDOW")
    m = re.search(r"window id # (0x[0-9a-f]+)", active)
    if not m or int(m.group(1), 16) == 0:
        return active, None
    return active, prop("-id", m.group(1), "_NET_WM_PID", "WM_CLASS")


def prove_front(args, runtime, started):
    kwin, fake = Kwin(), FakeInput(str(runtime / SOCKET))
    # The game as an X window (Proton) and as a native Wayland one (a Wayland Wine); read by KWin's
    # script (KDE Plasma, Wayland: the app's first choice) and, for the X window, by the X server.
    for shape, route in (("wayland", "kwin"), ("x11", "kwin"), ("x11", "x11")):
        print(f"      the game as a {shape} window, read by {route}", flush=True)
        under = Process([sys.executable, __file__, "--game", shape])
        started.append(under)
        time.sleep(3)
        prove_front_once(args, runtime, started, kwin, fake, shape, route)
        under.stop()
        time.sleep(1)


def prove_front_once(args, runtime, started, kwin, fake, shape, route):
    fake.click(800, 600)
    check(f"the {shape} stand-in for the game is focused", kwin.active() == GAME, kwin.active())
    root, window = x_root()
    print(f"      X root, the game in front: {root} | {window}")
    if shape == "x11":
        check("the X root names the game's window, with Wine's class", window and "starcitizen.exe" in window, window)
    else:
        check("the X root does not name a Wayland game", window is None or "starcitizen" not in window, window)

    env = {"STARORG_FRONT_ROUTE": route, **({"LD_LIBRARY_PATH": args.lib} if args.lib else {})}
    app = Process([args.example], env, open(runtime / f"overlay-{shape}-{route}.log", "w"))
    started.append(app)

    def ask(command):
        got = app.tell(command, 60)
        return json.loads(got[3:]) if got.startswith("ok ") else {"refused": got}

    def until(what, test, wait=12):
        start = time.time()
        while time.time() < start + wait:
            if test():
                check(what, True, f"{round(time.time() - start, 2)} s")
                return True
            time.sleep(0.05)
        check(what, False, ask("status"))
        return False

    def state():
        st = ask("status")
        return st.get("state"), st.get("reason")

    def focus(caption):
        kwin.ask(f"(() => {{ const w = workspace.windowList().find(w => w.caption == {json.dumps(caption)});"
                 " if (w) workspace.activeWindow = w; return !!w; }})()")  # fmt: skip

    def script_loaded():
        import dbus

        scripting = dbus.Interface(
            kwin.bus.get_object("org.kde.KWin", "/Scripting", introspect=False), "org.kde.kwin.Scripting"
        )
        return bool(scripting.isScriptLoaded("starorg-codex-front"))

    ask('set {"enabled": true, "design": "overlay-1"}')
    if not args.lib:
        ask("rule on")
        time.sleep(1)
    check("this desktop can tell", ask("status").get("can_front") is True, ask("status"))
    ask("game on")
    until("the game in front: it shows", lambda: state() == ("shown", None), 20)
    check(f"KWin's script is loaded only on the {route} route", script_loaded() == (route == "kwin"), script_loaded())
    for kind in ("wayland", "x11"):
        other = Process([sys.executable, __file__, "--other", kind])
        started.append(other)
        time.sleep(2)
        focus("another window")
        check(f"a {kind} window has the focus", kwin.active() == "another window", kwin.active())
        root, window = x_root()
        print(f"      X root, a {kind} window in front: {root} | {window}")
        until(f"another {kind} window over the game: it goes", lambda: state() == ("waiting", "game-not-in-front"), 3)
        focus(GAME)
        check("the game has the focus again", kwin.active() == GAME, kwin.active())
        until("the game back in front: it comes back", lambda: state() == ("shown", None), 3)
        other.stop()
    # Focus through another window for a moment: no flicker.
    other = Process([sys.executable, __file__, "--other", "wayland"])
    started.append(other)
    time.sleep(2)
    focus(GAME)
    until("the game in front again", lambda: state() == ("shown", None), 3)
    focus("another window")
    time.sleep(0.1)
    focus(GAME)
    seen = set()
    end = time.time() + 1
    while time.time() < end:
        seen.add(state())
        time.sleep(0.03)
    check("a window that took the focus for a moment hid nothing", seen == {("shown", None)}, seen)
    other.stop()
    ask('set {"front_only": false}')
    other = Process([sys.executable, __file__, "--other", "wayland"])
    started.append(other)
    time.sleep(2)
    focus("another window")
    time.sleep(1.5)
    check("the switch off: it stays over other windows", state() == ("shown", None), state())
    check("the switch off: KWin's script is gone", not script_loaded(), script_loaded())
    other.stop()
    ask("quit")
    time.sleep(1)
    check("the app gone: no script of it left in KWin", not script_loaded(), script_loaded())
    left = sorted(runtime.glob("starorg-codex-front-*.js"))
    check("the app gone: no script file left", not left, left)


def prove_arrange(args, runtime, started):
    kwin, fake = Kwin(), FakeInput(str(runtime / SOCKET))
    under = Process([sys.executable, __file__, "--game"])
    started.append(under)
    time.sleep(2)
    fake.click(800, 600)
    env = {"WAYLAND_DEBUG": "client", **({"LD_LIBRARY_PATH": args.lib} if args.lib else {})}
    log = runtime / "overlay.log"
    app = Process([args.example], env, open(log, "w"))
    started.append(app)

    def ask(command):
        got = app.tell(command, 60)
        return json.loads(got[3:]) if got.startswith("ok ") else {"refused": got}

    def page(script):
        return ask(f"eval game-overlay {script}")

    def overlay():
        return next((w for w in kwin.windows() or [] if w["pid"] == app.p.pid), None)

    def told():
        """What the main window was told, in order."""
        return [json.loads(line[5:]) for line in app.lines if line.startswith("main ")]

    def until(what, test, wait=12):
        start = time.time()
        while time.time() < start + wait:
            if test():
                return check(what, True, f"{round(time.time() - start, 1)} s")
            time.sleep(0.1)
        return check(what, False, ask("status"))

    def phase():
        return (ask("status").get("arrange") or {}).get("phase")

    def reaches_the_game(what, at=(900, 330)):
        """A click and a key, and who has the focus: first as it is, before the click moves it."""
        focus = kwin.active()
        under.lines.clear()
        fake.key(30)
        fake.click(*at)
        check(f"{what}: click, key and focus are the game's",
              under.lines == ["key 30", f"click {at[0]} {at[1]}"] and focus == GAME, (focus, under.lines))  # fmt: skip

    def begin(what=""):
        st = ask("arrange")
        check(f"arranging starts{what}", st.get("state") == "arrange", st.get("refused", ""))
        until("... and is on once the page beats", lambda: phase() == "on" and overlay())
        time.sleep(1)

    def is_shown():
        return ask("status").get("state") == "shown" and overlay()

    def ended(why, draft):
        until(f"it ends: {why}", lambda: phase() is None and told()
              and told()[-1]["kind"] == "ended" and told()[-1]["data"]["why"] == why)  # fmt: skip
        check("... kept" if draft else "... not kept", told()[-1]["data"]["draft"] == draft, told()[-1])

    ask('set {"enabled": true, "design": "overlay-1"}')
    if not args.lib:
        check("the player's button adds the rule", ask("rule on").get("rule_installed") is True)
    ask("game on")
    until("the overlay shows", is_shown)
    time.sleep(1)
    reaches_the_game("before", (235, 100))
    for cmd in ("game_overlay_arrange_beat", "game_overlay_arrange_save", "game_overlay_arrange_end",
                "game_overlay_arrange", "game_overlay_arrange_stop"):  # fmt: skip
        page(f"P.call('{cmd}', {{ session: 1, active: true, draft: null, slot: 'overlay-1', kit: {{}}, resume: false, why: 'esc' }}), 1")
    time.sleep(1)
    said = page("P.said")
    check("the overlay's page can start and call nothing of it",
          len(said) == 5 and all("window" in v for v in said.values()), said)  # fmt: skip

    under.lines.clear()
    begin()
    seen = overlay()
    print("      KWin: " + json.dumps(seen))
    check("it covers the monitor", [seen[k] for k in "xywh"] == [0, 0, *SIZE], [seen[k] for k in "xywh"])
    start = page("({ keys: P.on.keys, monitor: P.on.monitor, rects: P.on.rects })")
    print("      told: " + json.dumps(start))
    check("keys can come", start["keys"] is True)
    # Nothing asks for it: KWin gives a new window that may have keys the focus. So Esc works at once.
    print(f"      focus before the first click: the {'game' if kwin.active() == GAME else 'overlay'}")
    under.lines.clear()
    fake.click(900, 330)
    fake.key(30)
    got = page("({ clicks: P.clicks, keys: P.keys })")
    check("a click and a key go to the overlay", got == {"clicks": [[900, 330]], "keys": ["a"]}, got)
    check("... and not to the game", not [n for n in under.lines if n.startswith(("click", "key"))], under.lines)
    time.sleep(1.5)
    fake.key(1)
    ended("esc", True)
    until("the overlay is back as it was", is_shown)
    if args.lib:
        check("... as small as before", [overlay()[k] for k in "xywh"] == [196, 61, 1248, 224], overlay())
    reaches_the_game("after Esc")
    check("the arrangement is offered again", ask("status")["arrange_draft"] == "overlay-1")
    said = page("(P.said = {}, P.call('game_overlay_arrange_beat', { session: 1, active: true, draft: null }), 1)")
    time.sleep(0.5)
    said = page("P.said")
    check("its commands are shut again", "window" in said.get("game_overlay_arrange_beat", ""), said)

    begin(" again")
    fake.click(900, 330)
    time.sleep(1.5)  # what changed goes out with the next beat
    subprocess.run([args.example, "--overlay", "toggle"], env={**os.environ, **env}, timeout=20,
                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)  # fmt: skip
    ended("flag", True)
    reaches_the_game("after --overlay toggle")
    subprocess.run([args.example, "--overlay", "show"], env={**os.environ, **env}, timeout=20,
                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)  # fmt: skip
    until("shown again", is_shown)

    begin(" to save")
    fake.click(900, 330)
    page("(P.call('game_overlay_arrange_save', { session: P.on.session, design: { w: 1 }, copy: false, force: false }), 1)")
    until("the main window is asked to save", lambda: told()[-1]["kind"] == "save")
    ask("saved " + json.dumps({"session": told()[-1]["data"]["session"], "outcome": {"ok": True, "slot": "overlay-1"}}))
    ended("saved", False)
    until("it shows again", is_shown)
    reaches_the_game("after Save")

    def rule_has_keys():
        file = Path(os.environ["XDG_CONFIG_HOME"]) / "kwinrulesrc"
        return "acceptfocus=true" in (file.read_text() if file.exists() else "")

    ask('set {"scale": 0.8}')
    begin(", saved and left before the answer")
    fake.click(900, 330)
    page("(P.call('game_overlay_arrange_save', { session: P.on.session, design: { w: 1 }, copy: false, force: false }), 1)")
    until("the main window is asked again", lambda: told()[-1]["kind"] == "save")
    late = told()[-1]["data"]["session"]
    fake.key(1)
    ended("esc", True)
    st = ask("saved " + json.dumps({"session": late, "outcome": {"ok": True, "slot": "overlay-1"}}))
    check("the late answer counts", st.get("arrange_draft") is None and st.get("prefs", {}).get("scale") == 1, st)
    until("it shows after that", is_shown)

    begin(", then the switch goes off")
    fake.click(900, 330)
    check("the KWin rule lets keys in meanwhile" if not args.lib else "no KWin rule", rule_has_keys() == (not args.lib))
    ask('set {"enabled": false}')
    ended("switch-off", True)
    check("the rule is shut although nothing shows", not rule_has_keys() and not overlay())
    reaches_the_game("after the switch")
    ask('set {"enabled": true}')
    until("shown when it is on again", is_shown)
    reaches_the_game("after that")

    one, two = (json.dumps({"monitor_name": m["name"], "monitor_x": int(m["x"]), "monitor_y": int(m["y"])})
                for m in sorted(ask("monitors"), key=lambda m: m["x"]))  # fmt: skip
    ask("set " + two)
    until("it goes to the other monitor", lambda: (overlay() or {}).get("output") == "Virtual-1")
    begin(" there, and that monitor goes")
    fake.click(SIZE[0] + 900, 330)
    time.sleep(1.5)
    screen_two("disable")
    until("it ends", lambda: phase() is None and told()[-1]["kind"] == "ended")
    check("... for the monitor, kept", told()[-1]["data"]["why"] in ("monitor-gone", "window-gone") and told()[-1]["data"]["draft"], told()[-1])
    until("it shows on the one left", lambda: is_shown() and overlay()["output"] == "Virtual-0", 25)
    until("the game has the focus again", lambda: kwin.active() == GAME)
    reaches_the_game("after a lost monitor")
    time.sleep(3.5)
    reaches_the_game("and later")
    screen_two("enable", f"position.{SIZE[0]},0")
    # By its name: KWin made the other one the main monitor as it came back.
    ask("set " + one)
    time.sleep(1)
    until("shown on the first monitor", lambda: is_shown() and overlay()["output"] == "Virtual-0", 25)

    begin(", then its page is killed")
    fake.click(900, 330)
    time.sleep(1.5)
    for pid, name in children(app.p.pid):
        if name.startswith("WebKitWebProces"):
            os.kill(pid, signal.SIGKILL)
    ended("page-ended", True)
    reaches_the_game("after a killed page")
    check("the app lives", app.p.poll() is None)
    until("and the overlay comes back", is_shown, 20)

    begin(", then its page hangs")
    fake.click(900, 330)
    time.sleep(1.5)
    page("(setTimeout(() => { for (;;); }, 100), 1)")
    ended("page-quiet", True)
    reaches_the_game("after a page that hangs")
    until("and the overlay comes back after it", is_shown, 25)
    ask("retry")

    begin(", then the host hangs")
    fake.click(900, 330)
    ask("stall 14")
    # It stands still at its next look at the game (3 s at most); the guard waits 5 s.
    time.sleep(9.5)
    reaches_the_game("while the host hangs")
    ended("error", True)
    until("and the overlay comes back when it goes on", is_shown, 25)

    begin(", then the app ends")
    fake.click(900, 330)
    app.p.stdin.write("quit\n")
    app.p.stdin.flush()
    try:
        code = app.p.wait(10)
    except subprocess.TimeoutExpired:
        code = "hangs"
    check("it ends by itself", code == 0, code)
    time.sleep(0.5)
    reaches_the_game("after the app ended")
    if args.lib:
        modes = re.findall(r"set_keyboard_interactivity\((\d)\)", log.read_text(errors="replace"))
        check("wire: keys on demand, and none otherwise", set(modes) == {"0", "2"}, sorted(set(modes)))


def proof_design():
    """The party at the left, the ship below it and along the bottom, alerts at the upper right."""
    def part(name, panel, x, y, w, h):
        at = {"x": x / 1920, "y": y / 1080, "w": w / 1920, "h": h / 1080}
        return {"id": name, **({"panel": panel} if panel else {"alerts": True}), **at, "effect": "fade"}

    parts = [
        part("party", "builtin-party", 32, 32, 480, 400),
        part("target", "builtin-called-target", 760, 32, 400, 110),
        part("alerts", None, 1408, 32, 480, 300),
        part("shields", "builtin-shields", 32, 728, 270, 320),
        part("speed", "builtin-speed", 640, 848, 290, 200),
        part("reserves", "builtin-reserve-bars", 946, 848, 336, 200),
        part("guns", "builtin-guns", 1388, 848, 500, 200),
    ]
    return {"kind": "overlay", "name": "Party and ship", "w": 1920, "h": 1080,
            "pages": [{"id": "page-1", "name": "Page 1", "parts": parts}]}  # fmt: skip


def prove_pictures(args, runtime, started):
    import cairo
    from PIL import Image

    kwin, fake = Kwin(), FakeInput(str(runtime / SOCKET))
    under = Process([sys.executable, __file__, "--game"])
    started.append(under)
    time.sleep(2)
    fake.click(SIZE[0] // 2, SIZE[1] // 2)
    design = runtime / "design.json"
    design.write_text(json.dumps(proof_design()))
    env = {"PROOF_DIST": str(REPO / "app/dist"), "PROOF_DESIGN": str(design)}
    if args.lib:
        env["LD_LIBRARY_PATH"] = args.lib  # else the system's own
    app = Process([args.example], env, open(runtime / "overlay.log", "w"))
    started.append(app)

    def ask(command):
        got = app.tell(command, 60)
        return json.loads(got[3:]) if got.startswith("ok ") else {"refused": got}

    def pages():
        return {p for p, name in children(app.p.pid) if name.startswith("WebKitWebProces")}

    def windows():
        return kwin.windows() or []

    def overlay():
        return next((w for w in windows() if w["pid"] == app.p.pid and w["caption"] != "StarOrg Codex"), None)

    raw = runtime / "shot.raw"

    def picture(command):
        got = ask(command)
        if "refused" in got:
            check(f"a picture: {command.split()[1]}", False, got)
            return Image.new("RGBA", (1, 1))
        size = (got["w"], got["h"])
        # cairo's pixels are premultiplied, which is what `composite` below is told.
        return Image.frombuffer("RGBa", size, raw.read_bytes(), "raw", "BGRa", got["stride"], 1).convert("RGBA")

    def overlay_drawn(boxes):
        """What the overlay's window draws: each asking gives its page a frame, until all is there."""
        end = time.time() + 15
        while time.time() < end and not_drawn(picture(f"shot game-overlay {args.scale} {raw}"), boxes):
            time.sleep(0.05)
        for _ in range(20):  # and what still moves comes to rest
            ask(f"shot game-overlay 1 {raw}")
            time.sleep(0.05)
        return picture(f"shot game-overlay {args.scale} {raw}")

    def wait(test, seconds=20):
        end = time.time() + seconds
        while time.time() < end:
            if test():
                return True
            time.sleep(0.2)
        return False

    ask('set {"enabled": true, "design": "overlay-1"}')
    if not args.lib:
        ask("rule on")
    ask("game on")
    check("the overlay shows", wait(lambda: ask("status").get("state") == "shown" and overlay()), ask("status"))
    before = pages()
    ask("main screen=game-overlay")
    check("the app's window opens beside it, with a page process of its own",
          wait(lambda: len(pages()) == len(before) + 1), pages())  # fmt: skip
    title = "eval main document.querySelector('h1')?.textContent ?? ''"
    line = "eval main document.querySelector('[data-game-overlay-status]')?.textContent?.trim() ?? ''"
    check("it shows the settings page", wait(lambda: ask(title) == "Game overlay"), ask(title))
    check("which says what shows", wait(lambda: str(ask(line)).startswith("Showing")), ask(line))
    time.sleep(3)

    def composite(name):
        """The game's picture and over it the overlay's, at KWin's place for it, in screen pixels."""
        w = overlay()
        print("      KWin: " + json.dumps(w))
        size = tuple(args.pixels)
        ground = cairo.ImageSurface(cairo.FORMAT_RGB24, *size)
        cr = cairo.Context(ground)
        cr.scale(args.scale, args.scale)
        paint_game(cr, *SIZE)
        ground.flush()
        image = Image.frombuffer("RGBX", size, bytes(ground.get_data()), "raw", "BGRX", ground.get_stride(), 1).convert("RGBA")
        boxes = places(proof_design()["pages"][0]["parts"], SIZE, (w["x"], w["y"]), args.scale)
        over = overlay_drawn(boxes)
        empty = not_drawn(over, boxes)
        check(f"{name}: every part is drawn at its place", not empty, empty)
        image.alpha_composite(over, (round(w["x"] * args.scale), round(w["y"] * args.scale)))
        if args.shot:
            image.convert("RGB").save(f"{args.shot}-{name}.png")

    name = "x".join(map(str, args.pixels)) + (f"-scale-{args.scale:g}" if args.scale != 1 else "")
    page = picture(f"page main {raw}").convert("RGB")
    check("the settings page is drawn", len(page.getcolors(1 << 24)) > 50, page.size)
    if args.shot:
        page.save(f"{args.shot}-settings-page.png")
    composite(name)

    # The app's window took the focus as it opened: the game is brought back, as a player does.
    fake.click(SIZE[0] - 5, SIZE[1] // 2)
    under.lines.clear()
    # In the middle of the party panel: 32 to 512 of 1920 and 32 to 432 of 1080, kept together.
    k = min(SIZE[0] / 1920, SIZE[1] / 1080)
    at = [round((SIZE[0] - 1920 * k) / 2 + 60 * k), round((SIZE[1] - 1080 * k) / 2 + 200 * k)]
    w = overlay()
    check("the point is on the overlay's window", w["x"] <= at[0] < w["x"] + w["w"] and w["y"] <= at[1] < w["y"] + w["h"], at)
    own = next((x for x in windows() if x["caption"] == "StarOrg Codex"), None)
    print("      app window: " + json.dumps(own))
    fake.click(*at)
    check("a click on the party panel reaches the game", f"click {at[0]} {at[1]}" in under.lines, under.lines)
    check("the game kept the focus", kwin.active() == GAME and "focus-out" not in under.lines)

    ask("preview")
    check("a preview shows", wait(lambda: ask("status").get("state") == "preview" and overlay()), ask("status"))
    time.sleep(2)
    composite(f"{name}-preview")
    wait(lambda: ask("status").get("state") == "shown", 30)

    main_page = pages() - before
    for pid in pages() - main_page:
        os.kill(pid, signal.SIGKILL)
    time.sleep(0.7)
    check("the overlay's page is killed: the app lives and its window's page is the same",
          app.p.poll() is None and main_page <= pages(), pages())  # fmt: skip
    check("the app's window answers", ask(title) == "Game overlay", ask(title))
    check("the overlay comes back by itself", wait(lambda: ask("status").get("state") == "shown" and overlay()), ask("status"))
    check("and its settings page says so", wait(lambda: str(ask(line)).startswith("Showing"), 5), ask(line))
    app.p.stdin.write("quit\n")
    app.p.stdin.flush()
    try:
        code = app.p.wait(10)
    except subprocess.TimeoutExpired:
        code = "hangs"
    check("it ends by itself", code == 0, code)


def prove_arrange_page(args, runtime, started):
    kwin, fake = Kwin(), FakeInput(str(runtime / SOCKET))
    under = Process([sys.executable, __file__, "--game"])
    started.append(under)
    time.sleep(2)
    fake.click(800, 600)
    design = runtime / "design.json"
    design.write_text(json.dumps(proof_design()))
    env = {"PROOF_DIST": str(REPO / "app/dist"), "PROOF_DESIGN": str(design),
           **({"LD_LIBRARY_PATH": args.lib} if args.lib else {})}  # fmt: skip
    app = Process([args.example], env, open(runtime / "overlay.log", "w"))
    started.append(app)

    def ask(command):
        got = app.tell(command, 60)
        return json.loads(got[3:]) if got.startswith("ok ") else {"refused": got}

    def page(script, label="game-overlay"):
        return ask(f"eval {label} {script}")

    def until(what, test, wait=15):
        start = time.time()
        while time.time() < start + wait:
            if test():
                return check(what, True, f"{round(time.time() - start, 1)} s")
            time.sleep(0.1)
        return check(what, False, ask("status"))

    def phase():
        return (ask("status").get("arrange") or {}).get("phase")

    def ended():
        return [json.loads(line[5:])["data"] for line in app.lines if line.startswith("main ") and '"ended"' in line]

    def button(words):
        """The main window's button that begins with these words."""
        return f"[...document.querySelectorAll('button')].find((b) => b.textContent.trim().startsWith('{words}') && !b.disabled)"

    def press(words):
        """On the bar, with the pointer."""
        at = page("(() => { const b = [...document.querySelectorAll('[role=toolbar] button')].find((b) => b.textContent.trim() === '"
                  + words + "' && !b.disabled), r = b?.getBoundingClientRect(); return r ? [r.x + r.width / 2, r.y + r.height / 2] : null; })()")  # fmt: skip
        if not isinstance(at, list):
            return check(f"the bar has {words}", False, at)
        fake.click(*at)

    def place(part, inside):
        got = page("(() => { const r = document.querySelector('" + inside + "[data-part=" + part
                   + "]')?.getBoundingClientRect(); return r ? [r.x, r.y, r.width, r.height] : null; })()")  # fmt: skip
        return got if isinstance(got, list) else None

    def shown(part):
        """Where the overlay as it plays has that part, on the screen."""
        w = next((w for w in kwin.windows() or [] if w["pid"] == app.p.pid and w["caption"] != "StarOrg Codex"), None)
        at = place(part, ".dov-at")
        return at and w and [at[0] + w["x"], at[1] + w["y"], at[2], at[3]]

    def near(a, b, by=1.5):
        return bool(a and b) and all(abs(x - y) <= by for x, y in zip(a, b))

    def saved():
        """The overlays as the app has them saved."""
        page("(window.__got = null, window.__TAURI_INTERNALS__.invoke('cockpit_layouts_get').then((v) => { window.__got = v.doc.overlay_designs; }), 1)", "main")
        end = time.time() + 5
        while time.time() < end:
            got = page("window.__got", "main")
            if got:
                return got
            time.sleep(0.1)
        return {}

    def begin(words="Build on screen"):
        page(f"{button(words)}?.click(), 1", "main")
        until(f"the app's button starts it ({words})", lambda: phase() == "on" and place("speed", ".oc-part"))
        time.sleep(1)

    def over(why, draft):
        until(f"it ends: {why}", lambda: phase() is None and ended() and ended()[-1]["why"] == why)
        check("... kept" if draft else "... not kept", ended()[-1]["draft"] == draft, ended()[-1])

    def reaches_the_game(what, at=(900, 330)):
        # The app's own window lies over the game since it opened; a player clicks the game again.
        fake.click(SIZE[0] - 5, SIZE[1] // 2)
        under.lines.clear()
        fake.key(30)
        fake.click(*at)
        check(f"{what}: click and key are the game's",
              under.lines == ["key 30", f"click {at[0]} {at[1]}"], under.lines)  # fmt: skip

    ask('set {"enabled": true, "design": "overlay-1"}')
    if not args.lib:
        check("the player's button adds the rule", ask("rule on").get("rule_installed") is True)
    ask("game on")
    until("the overlay shows", lambda: ask("status").get("state") == "shown" and shown("speed"))
    ask("main screen=game-overlay")
    until("the app has the button", lambda: page(f"!!{button('Build on screen')}", "main") is True, 30)
    before = {p: shown(p) for p in ("party", "speed", "guns")}

    begin()
    at = {p: place(p, ".oc-part") for p in before}
    check("every part starts where and as large as it showed", all(near(at[p], before[p]) for p in at), (at, before))
    # Without a graphics card a page is drawn on only while its window is asked for a picture.
    raw = runtime / "shot.raw"
    for _ in range(20):
        got = ask(f"shot game-overlay {args.scale} {raw}")
        time.sleep(0.05)
    said = page("document.querySelector('[data-overlay-face]')?.textContent ?? ''")
    check("made-up teammates are drawn", "Test Pilot" in str(said) and "INCAPACITATED" in str(said).upper(), str(said)[:80])
    if args.shot and "w" in got:
        from PIL import Image

        image = Image.frombuffer("RGBa", (got["w"], got["h"]), raw.read_bytes(), "raw", "BGRa", got["stride"], 1)
        ground = Image.new("RGBA", image.size, (60, 70, 90, 255))
        ground.alpha_composite(image.convert("RGBA"))
        ground.convert("RGB").save(f"{args.shot}-arrange.png")
    x, y, w, h = at["speed"]
    fake.drag((x + w / 2, y + h / 2), (-40, -150))
    moved = place("speed", ".oc-part")
    check("a drag moves the part and keeps its size", moved and moved[1] < y - 100 and near(moved[2:], [w, h]), moved)
    press("Save")
    # The stream overlay is off, and the canvas takes the monitor's shape: it asks once.
    until("it says that a source in OBS changes too", lambda: "source in OBS" in str(page("document.querySelector('[role=toolbar]')?.textContent")))
    press("Save anyway")
    over("saved", False)
    until("it shows again", lambda: ask("status").get("state") == "shown" and shown("speed"))
    time.sleep(1)
    now = {p: shown(p) for p in before}
    check("it shows as it was placed, and the rest did not move",
          near(now["speed"], moved) and all(near(now[p], before[p]) for p in ("party", "guns")), (now, moved))  # fmt: skip
    first = saved().get("overlay-1", {})
    check("the saved canvas has the monitor's shape", abs(first.get("w", 0) / first.get("h", 1) - SIZE[0] / SIZE[1]) < 0.002,
          (first.get("w"), first.get("h")))  # fmt: skip
    reaches_the_game("after Save", (round(moved[0] + moved[2] / 2), round(moved[1] + moved[3] / 2)))

    begin()
    x, y, w, h = place("speed", ".oc-part")
    fake.drag((x + w / 2, y + h / 2), (150, 60))
    kept = place("speed", ".oc-part")
    time.sleep(1.5)  # what changed goes out with the next beat
    fake.key(1)
    over("esc", True)
    check("nothing was saved", saved().get("overlay-1") == first)
    reaches_the_game("after Esc")
    begin("Build on screen (continue)")
    check("it goes on where the player was", near(place("speed", ".oc-part"), kept), (place("speed", ".oc-part"), kept))
    press("Save as a copy")
    over("saved", False)
    until("the copy shows", lambda: ask("status").get("state") == "shown" and ask("status")["prefs"]["design"] == "overlay-2")
    until("... as it was placed", lambda: near(shown("speed"), kept))
    got = saved()
    check("the original is as it was", got.get("overlay-1") == first and "overlay-2" in got, sorted(got))
    reaches_the_game("after Save as a copy")

    begin()
    x, y, w, h = place("speed", ".oc-part")
    fake.drag((x + w / 2, y + h / 2), (-150, -60))
    press("Cancel")
    over("cancel", False)
    check("Cancel changed nothing", saved() == got)
    reaches_the_game("after Cancel")

    begin()
    page(f"{button('Stop building')}?.click(), 1", "main")
    over("stopped", False)
    reaches_the_game("after Stop building")

    # Open in editor with nothing changed: it ends at once, and the app opens the overlay editor.
    begin()
    press("Open in editor")
    over("editor", False)
    until("the app shows the overlay editor", lambda: page("!!document.querySelector('[data-overlay-editor]')", "main") is True)
    reaches_the_game("after Open in editor")
    ask("main screen=game-overlay")
    until("the Game overlay page again", lambda: page(f"!!{button('New overlay on screen')}", "main") is True, 30)

    # New overlay on screen: an empty one, the drawer open; a click adds a part; Save keeps it.
    count = len(saved())
    page(f"{button('New overlay on screen')}?.click(), 1", "main")
    until("New overlay on screen starts it, the drawer open", lambda: phase() == "on" and page("!!document.querySelector('#arr-drawer')") is True)
    at = page("(() => { const r = document.querySelector('#arr-drawer [data-part-offer=\"builtin-speed\"]')?.getBoundingClientRect(); return r ? [r.x + r.width / 2, r.y + r.height / 2] : null; })()")
    check("the drawer offers Speed", isinstance(at, list), at)
    fake.click(*at)
    until("a part is added", lambda: page("document.querySelectorAll('[data-arrange] [data-part]').length") == 1)
    press("Save")
    until("it asks about OBS", lambda: "source in OBS" in str(page("document.querySelector('[role=toolbar]')?.textContent")))
    press("Save anyway")
    over("saved", False)
    check("one overlay more, with one part", len(saved()) == count + 1, sorted(saved()))
    reaches_the_game("after New overlay on screen")
    check("nothing went wrong in the app", app.p.poll() is None)
    app.p.stdin.write("quit\n")
    app.p.stdin.flush()


def outer(args):
    """Start over with a clean environment, a throwaway HOME and a session bus of its own."""
    home = Path(tempfile.mkdtemp(prefix="overlay-proof-"))
    runtime = home / "run"
    runtime.mkdir(mode=0o700)
    apps = home / "data/applications"
    apps.mkdir(parents=True)
    (home / "config").mkdir()
    # KWin gives fake input and screenshots to programs whose .desktop file asks for them.
    (apps / "overlay-proof.desktop").write_text(
        "[Desktop Entry]\nType=Application\nName=Overlay proof\n"
        f"Exec={os.path.realpath(sys.executable)}\n"
        "X-KDE-Wayland-Interfaces=org_kde_kwin_fake_input\n"
        "X-KDE-DBUS-Restricted-Interfaces=org.kde.KWin.ScreenShot2\n"
    )
    # A bus that starts no services: desktop helpers have nothing to do here.
    (home / "bus.conf").write_text(
        "<busconfig><type>session</type><listen>unix:tmpdir=/tmp</listen>"
        '<policy context="default"><allow send_destination="*" eavesdrop="true"/>'
        '<allow eavesdrop="true"/><allow own="*"/></policy></busconfig>'
    )
    env = {
        "HOME": str(home),
        "PATH": "/usr/bin",
        "LANG": "C.UTF-8",
        "XDG_RUNTIME_DIR": str(runtime),
        "XDG_CONFIG_HOME": str(home / "config"),
        "XDG_DATA_HOME": str(home / "data"),
        "XDG_CACHE_HOME": str(home / "cache"),
        "XDG_STATE_HOME": str(home / "state"),
        "XDG_CURRENT_DESKTOP": "KDE",
        "XDG_SESSION_TYPE": "wayland",
        "KDE_FULL_SESSION": "true",
        "KDE_SESSION_VERSION": "6",
        "LIBGL_ALWAYS_SOFTWARE": "1",
        "__EGL_VENDOR_LIBRARY_FILENAMES": "/usr/share/glvnd/egl_vendor.d/50_mesa.json",
        "KWIN_DISABLE_VULKAN": "1",
        "NO_AT_BRIDGE": "1",
    }
    try:
        argv = ["dbus-run-session", f"--config-file={home}/bus.conf", "--", sys.executable, __file__, "--inner",
                *sys.argv[1:]]  # fmt: skip
        raise SystemExit(subprocess.run(argv, env=env, timeout=400).returncode)
    finally:
        shutil.rmtree(home, ignore_errors=True)


def main():
    if sys.argv[1:] == ["--game"]:
        return game()
    if sys.argv[1:] == ["--game", "x11"]:
        return game(x11=True)
    if sys.argv[1:] == ["--game", "wayland"]:
        return game(app_id=True)
    if sys.argv[1:2] == ["--other"]:
        return game(other=sys.argv[2])
    p = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    p.add_argument("--inner", action="store_true", help=argparse.SUPPRESS)
    p.add_argument("route", choices=["layer-shell", "kwin-rule", "host", "front", "arrange", "arrange-page", "pictures"])
    p.add_argument("--lib", help="folder with libgtk-layer-shell.so.0")
    p.add_argument("--shot", help="save a picture of the nested screens here")
    p.add_argument("--cycles", type=int, default=10)
    p.add_argument("--scale", type=float, default=1, help="scale of the nested screens (needs kscreen-doctor)")
    p.add_argument("--size", help="pixels of each nested screen, as 1920x1080")
    p.add_argument("--keep-logs", help="copy the logs to this folder")
    p.add_argument("--example", help="the built example, when it is not in target/debug/examples")
    args = p.parse_args()
    name = "game-overlay-host-proof" if args.route in ("host", "front", "arrange", "arrange-page", "pictures") else "game-overlay-proof"
    args.example = args.example or str(REPO / "target/debug/examples" / name)
    global SIZE
    args.pixels = [round(n * args.scale) for n in SIZE]
    if args.size:
        args.pixels = [int(n) for n in args.size.split("x")]
        SIZE = tuple(round(n / args.scale) for n in args.pixels)
    (inner if args.inner else outer)(args)


if __name__ == "__main__":
    main()
