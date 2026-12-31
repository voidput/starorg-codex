---
title: Linux
tags: [docs]
updated: 2026-12-30
---

# Linux

StarOrg Codex runs natively on Linux (x86_64). It does not need Wine: it reads and writes the
game's files inside your Wine prefix directly. Builds come from Ubuntu 22.04, so any distro
with glibc 2.35 or newer works (the CLI is a static musl binary and runs anywhere).

The fastest way to get the CLI on your `PATH` (and, with `--app`, the AppImage with a menu
entry), for your user only, without sudo:

```sh
curl -fsSL https://raw.githubusercontent.com/voidput/starorg-codex/main/scripts/install-linux.sh | sh -s -- --app
```

Read the script first if you like ([scripts/install-linux.sh](../scripts/install-linux.sh));
it is described under [Installer script](#installer-script). Everything else on this page is
the manual way.

## Requirements

x86_64 only. The summary for all platforms is in the
[README](../README.md#system-requirements); per flavour on Linux:

| Flavour | Needs |
|---|---|
| AppImage | glibc 2.35+ and a `fusermount3` or `fusermount` program: `fuse3` on Arch, Debian, Ubuntu, Fedora and openSUSE (most desktops have it). The AppImage runtime has FUSE built in, so libfuse2 is **not** needed. No FUSE at all: `--appimage-extract-and-run` |
| .deb | Debian 12 or Ubuntu 22.04+; apt installs `libwebkit2gtk-4.1-0` and `libgtk-3-0`, and recommends `gstreamer1.0-plugins-good`, `libayatana-appindicator3-1` and `libgtk-layer-shell0` |
| .rpm | WebKitGTK 4.1 (`webkit2gtk4.1` on Fedora, `libwebkit2gtk-4_1-0` on openSUSE); recommends `gstreamer1-plugins-good`, `libayatana-appindicator-gtk3` and `gtk-layer-shell` (Fedora) or `gstreamer-plugins-good`, `libayatana-appindicator3-1` and `libgtk-layer-shell0` (openSUSE) |
| CLI tarball | Nothing: a static binary |

For Settings > Look and window (close or minimize to tray, start minimized) only: the tray icon needs
`libayatana-appindicator3` (or the older `libappindicator3`): Arch/CachyOS
`libayatana-appindicator`, Debian/Ubuntu `libayatana-appindicator3-1`, Fedora
`libayatana-appindicator-gtk3`, openSUSE `libayatana-appindicator3-1`. The panel must show tray
(StatusNotifierItem) icons: KDE, Xfce, Cinnamon and most others do; GNOME needs the
AppIndicator extension. Without either the switches change nothing and Settings says so.

For the game overlay on Wayland only: gtk-layer-shell 0.6 or newer, `gtk-layer-shell` on Arch/CachyOS
and Fedora, `libgtk-layer-shell0` on Debian, Ubuntu and openSUSE. The AppImage brings its own.
Without it the app runs as before. GNOME cannot show the overlay over a fullscreen game.

For Developer mode only:

- **Sounds** play through GStreamer and need its "good" plugins: Arch/CachyOS
  `gst-plugins-good`, Debian/Ubuntu `gstreamer1.0-plugins-good`, Fedora
  `gstreamer1-plugins-good`, openSUSE `gstreamer-plugins-good`. The .deb and .rpm pull them in
  as recommended packages (unless you turned recommends off). The AppImage carries its own
  plugins from 2.2 on (GStreamer's base and good sets with the PulseAudio and PipeWire
  outputs), so alert sounds, voices and Developer mode's sounds play without anything
  installed. An AppImage before 2.2 has GStreamer without plugins and cannot load your
  system's, so it plays no sound: update it, or use the .deb or .rpm.
- **The 3D model viewer** needs WebGL 2 in WebKitGTK, which means a working GPU driver with
  hardware acceleration. On some older WebKitGTK builds, `--safe-gpu` and
  `WEBKIT_DISABLE_COMPOSITING_MODE=1` can turn WebGL off, see [Troubleshooting](#troubleshooting).

## Flavours

All files are on the [release page](https://github.com/voidput/starorg-codex/releases).
`<v>` is the version without the `v`, e.g. `0.3.0`.

| | AppImage | .deb | .rpm | CLI tarball | Build from source |
|---|---|---|---|---|---|
| File | `StarOrg.Codex_<v>_amd64.AppImage` | `StarOrg.Codex_<v>_amd64.deb` | `StarOrg.Codex-<v>-1.x86_64.rpm` | `starorg-codex-v<v>-linux-x86_64.tar.gz` | this repo |
| For | Arch, CachyOS, Steam Deck, atomic distros, anything else | Debian, Ubuntu, Mint, Pop!_OS | Fedora, openSUSE, Nobara | Scripts, launch hooks, servers; every flavour's command line | Other CPUs, development |
| Contains | The app (`starorg-codex-app`) with WebKitGTK bundled | `/usr/bin/starorg-codex-app`, menu entry, icons; uses the system `libwebkit2gtk-4.1-0` | Same as the .deb | `starorg-codex` (static) and `LICENSE` | What you build |
| CLI included | No: add the CLI tarball | No: add the CLI tarball | No: add the CLI tarball | Yes | `cargo build -p starorg-cli` |
| Updates | In the app (Settings > Online and privacy > Check for updates, off by default): download, signature check, replace, restart ([updates](updates.md)) | The app tells you; install the new .deb with apt | The app tells you; install the new .rpm with dnf/zypper | Download the new tarball (or rerun the installer script) | `git pull` and rebuild |
| Uninstall | Delete the file (and the menu entry, if you made one) | `sudo apt remove star-org-codex` | `sudo dnf remove star-org-codex` | Delete `~/.local/bin/starorg-codex` | Delete the build |

**Run Remove first.** Uninstalling any flavour leaves the game as it is. To put the game back
to stock, use **Remove** in the app or `starorg-codex remove --all` *before* you uninstall.
All steps, hooks and data folders: [uninstall](uninstall.md).

### App data (all flavours, shared by the app and the CLI)

| What | Where |
|---|---|
| Config (profiles, settings) | `${XDG_CONFIG_HOME:-~/.config}/starorg-codex/` |
| Data (backups of game files, blueprints, update state `app-update.json`) | `${XDG_DATA_HOME:-~/.local/share}/starorg-codex/` |
| Cache (extracted game text, GameData, compressed; can be deleted, it is rebuilt; 1 GB cap in all, [storage](user-guide.md#storage)) | `${XDG_CACHE_HOME:-~/.cache}/starorg-codex/` |
| Asset cache (Developer mode: decoded sounds, exported models, texture previews; 1 GB by default, Settings > Add-ons > Plugins > Developer tools) | `<cache>/assets/`, or a `StarOrg Codex asset cache` subfolder of a folder you choose |
| MCP datasets (local MCP server, experimental) | `<cache>/mcp/` |
| Webview storage (WebKitGTK, made by Tauri) | `~/.local/share/tools.starorg.codex/`, `~/.cache/tools.starorg.codex/` |

Nothing of ours is stored in the game folder, so the RSI Launcher's "Verify files" cannot
remove it. Delete these folders after uninstalling if you want everything gone; keep the data
folder if you may still need a backup.

### Upgrading from 0.2 (the rename to starorg-codex)

Until 0.3.0 everything was called `starorg-strings`: the CLI, the app binary
(`starorg-strings-app`), the release files, the folders above and the webview storage
(`tools.starorg.strings`). From 0.3.0:

- **Folders:** versions 0.3 to 2.0 renamed each `starorg-strings` folder (and
  `tools.starorg.strings`) on their first start. Later versions do not: they never read, move or
  delete an old folder. Coming from 0.2, start version 2.0 once before you update. If an old
  config or data folder is there and its new `starorg-codex` folder is not, 2.2 and later stop
  at start before creating anything and say what they found and how to keep it: start 2.0 once,
  or move each folder by hand (for example `mv ~/.config/starorg-strings
  ~/.config/starorg-codex` and the same for `~/.local/share` and `~/.cache`), then start again.
  The app's **Start fresh anyway** (asked twice) and the CLI's `--start-fresh` go on with empty
  settings instead and leave the old folders as they are. When old and new folders are both
  there, the app says once in Activity where the old ones are; `starorg-codex status` and
  `doctor` always do. If you started fresh and want the old settings after all, quit, move the
  new `starorg-codex` folders aside, then do one of the two steps above. On another drive 2.0
  copies the folder and keeps the old one, which you can then delete.
- **The CLI's old name is gone** from the tarball and the installer script. An old
  `starorg-strings` link the script made stays and works (it points at `starorg-codex`) until you
  delete it; `--uninstall` removes it.
- **Launch hooks:** blocks written by 0.2 (`# >>> starorg-strings hook >>>`) may still run
  (through the old link) but are not updated. Settings > Game > Launch hooks shows them as
  *Old block*; `starorg-codex hook status` reports `broken` with the reason "written before
  version 0.3: remove it and install the hook again". Remove them (the button, or
  `starorg-codex hook uninstall`), then install them again.
- **Packages:** the .deb/.rpm replace `/usr/bin/starorg-strings-app` with
  `/usr/bin/starorg-codex-app` (same package, `star-org-codex`). The installer script with
  `--app` replaces the old `starorg-strings-app.desktop` menu alias and icon.
- **Updates and links** point at `github.com/voidput/starorg-codex`; GitHub redirects the old
  address.

## Install the app

### Debian, Ubuntu, Mint, Pop!_OS

```sh
sudo apt install ./StarOrg.Codex_<v>_amd64.deb
```

The `./` matters: without it apt looks for a package of that name online. apt pulls in
`libwebkit2gtk-4.1-0` and `libgtk-3-0`. Ubuntu 22.04 / Debian 12 or newer. Start it from the
menu (**StarOrg Codex**) or run `starorg-codex-app`. Updating is the same command with the
newer file.

### Fedora, openSUSE, Nobara

```sh
sudo dnf install ./StarOrg.Codex-<v>-1.x86_64.rpm      # Fedora, Nobara
sudo zypper install ./StarOrg.Codex-<v>-1.x86_64.rpm   # openSUSE
```

The package needs WebKitGTK 4.1 (`webkit2gtk4.1` on Fedora, `libwebkit2gtk-4_1-0` on
openSUSE); install it by hand if the package manager does not.

### Arch, CachyOS, Manjaro, EndeavourOS (AppImage)

There is no AUR package yet. Use the AppImage:

```sh
sudo pacman -S --needed fuse3          # the AppImage mounts itself with fusermount3
mkdir -p ~/.local/bin
mv ~/Downloads/StarOrg.Codex_<v>_amd64.AppImage ~/.local/bin/StarOrg-Codex.AppImage
chmod +x ~/.local/bin/StarOrg-Codex.AppImage
~/.local/bin/StarOrg-Codex.AppImage
```

Without FUSE the AppImage can still run: `StarOrg-Codex.AppImage --appimage-extract-and-run`
(slower to start; it unpacks to a temp folder each time). The installer script with `--app`
does the steps above and adds a menu entry and icon. Keep the AppImage in a folder you own
(as here): the in-app update replaces the file in place.

On other distros the package is `fuse3` too (Debian, Ubuntu, Fedora, openSUSE); the older
`fuse` / `fuse2` package with `fusermount` also works. libfuse2 (`libfuse2`, `libfuse2t64`,
`fuse-libs`) is not needed: our AppImage uses the static
[type2-runtime](https://github.com/AppImage/type2-runtime), which has FUSE built in.

### Steam Deck (SteamOS) and atomic distros (Bazzite, Silverblue)

Use the AppImage, in **Desktop Mode** on the Deck. The system folders are read-only, so do not
use pacman, apt or dnf there; everything goes into your home folder:

1. Open Konsole and run the installer script line from the top of this page (or download the
   AppImage in the browser, then right-click -> Properties -> Permissions -> **Is executable**).
2. Start **StarOrg Codex** from the application menu (category Utilities), or from Konsole:
   `~/.local/bin/StarOrg-Codex.AppImage`.
3. If it does not start, run it from Konsole with `--appimage-extract-and-run` and see
   [Troubleshooting](#troubleshooting).

## Start with the PC

Settings > Look and window > **Start StarOrg Codex when the PC starts** (off; setup asks it too)
writes one file, `starorg-codex-autostart.desktop`, in `~/.config/autostart/` (in
`$XDG_CONFIG_HOME/autostart/` when that is set). Your desktop runs it after you sign in. It names the
AppImage file itself, or the program of a deb or rpm install.

- **Moved the AppImage?** The entry still names the old place. Settings then says that it starts
  another copy; turn the switch on to point it at this one.
- **Remove it by hand:** `rm ~/.config/autostart/starorg-codex-autostart.desktop`. The switch does the
  same, and never touches an entry the app did not make.
- **Flatpak or Snap:** the switch says *Not available in this package.* Add the app in your desktop's
  autostart settings.

## Verify the download (optional)

Each release has `SHA256SUMS` over every file and a build provenance attestation per file.
In the folder with your downloads:

```sh
sha256sum -c --ignore-missing SHA256SUMS
gh attestation verify StarOrg.Codex_<v>_amd64.AppImage -R voidput/starorg-codex
```

`sha256sum` must print `OK` for each file you have. `gh attestation verify` (GitHub CLI) proves
the file was built by this repo's release workflow. The installer script always checks
`SHA256SUMS` and refuses a file that does not match. With `minisign` installed it also checks the AppImage's
`.sig` against the updater key built into the script; without it, only the checksum is verified (the script says so). `--no-signature` (or `STARORG_SKIP_SIGNATURE=1`) skips the signature check, e.g. for a fork built with another key. The CLI archive has no signature; it is checked against `SHA256SUMS` only (use `gh attestation verify` for provenance).

## Install the command line tool

None of the app packages include `starorg-codex`; it is the separate CLI tarball. You need it
for the launch hooks and for scripts. The usual mistake is to extract it in Downloads and then
get `starorg-codex: command not found`: the shell only finds programs in the folders listed in
`PATH`.

```sh
tar -xzf starorg-codex-v<v>-linux-x86_64.tar.gz
mkdir -p ~/.local/bin
install -m 755 starorg-codex-v<v>-linux-x86_64/starorg-codex ~/.local/bin/
```

Check that the shell finds it:

```sh
command -v starorg-codex     # should print /home/<you>/.local/bin/starorg-codex
starorg-codex --version
starorg-codex doctor         # installs, paths, casing, other tools' traces; changes nothing
```

If `command -v` prints nothing, `~/.local/bin` is not on your `PATH`. Many distros add it only
at login and only if the folder existed then, so logging out and back in may be enough.
Otherwise add it for your shell (check with `echo $SHELL`):

| Shell | Run once |
|---|---|
| bash | `echo 'export PATH="$HOME/.local/bin:$PATH"' >> ~/.bashrc` |
| zsh | `echo 'export PATH="$HOME/.local/bin:$PATH"' >> ~/.zshrc` |
| fish | `fish_add_path ~/.local/bin` |

Then open a new terminal. Programs started from a launcher (Lutris, the LUG hooks) may not
read your shell's startup files, so give the hooks the full path, see
[Launch hooks](#launch-hooks).

## First run: find the game in the Wine prefix

Star Citizen on Linux lives inside a Wine prefix (LUG Helper, Lutris or your own). The app and
the CLI look for it in this order and list every install they find:

1. `--game-dir <folder>` (CLI only; skips the search).
2. `--prefix <prefix>` (CLI only), else the `WINEPREFIX` environment variable.
3. The LUG Helper config: `~/.config/starcitizen-lug/winedir.conf` (the prefix) and
   `gamedir.conf` (the game folder).
4. The default prefixes `~/Games/star-citizen` and `~/games/star-citizen` (LUG Helper and the
   Lutris installer use the first).

For each prefix (a folder with `drive_c/` and `system.reg`) it reads the RSI Launcher's logs
(`drive_c/users/<you>/AppData/Roaming/rsilauncher/logs/log.log` and `log.old.log`), which name
the library folder on any drive, then tries the default
`drive_c/Program Files/Roberts Space Industries/StarCitizen`. Windows paths from the log are
mapped `C:` -> `<prefix>/drive_c`, `Z:` -> `/`, other letters through `<prefix>/dosdevices/`.
Symlinked paths (for example `~/games/star-citizen` pointing to `/mnt/games/star-citizen`) are
resolved and listed once.

If your prefix is somewhere else, point it at the game:

- **App:** in the setup wizard choose **Browse...** and pick the folder that contains `LIVE`
  (or `PTU`, `HOTFIX`, ...), normally
  `<prefix>/drive_c/Program Files/Roberts Space Industries/StarCitizen`. A Lutris prefix is
  shown in Lutris under the game's Configure -> Game options > Wine prefix. Hidden folders:
  press Ctrl+H in the file picker.
- **App, alternative:** start it with the prefix set, e.g.
  `WINEPREFIX=/path/to/prefix starorg-codex-app` (or the AppImage path).
- **CLI:** `starorg-codex --prefix /path/to/prefix channels`, or
  `starorg-codex --game-dir "/path/to/prefix/drive_c/Program Files/Roberts Space Industries/StarCitizen" channels`.

`starorg-codex channels` lists installs and channels with branch and game version;
`starorg-codex doctor` also says how each install was found.

A few rules the code enforces on Linux:

- **Not as root.** The CLI refuses to run as root (`refusing to run as root or elevated`);
  only `version` and `doctor` still answer. The app shows a message and closes. Hook edits
  and the telemetry switch refuse too, so never use `sudo starorg-codex` or `sudo
  starorg-codex-app`. The hidden worker modes the app and CLI start for themselves are not
  checked: they follow the process that started them.
- **Casing.** The prefix is case-sensitive but Wine is not. We write into the folders as they
  exist (`Data/`, `USER.cfg`) and stop with an error if two spellings exist side by side.
- **Game running.** A running `StarCitizen.exe` in the same prefix and channel blocks an apply
  to that channel (found through `/proc`); quit the game first. Other channels are not blocked.

## Launch hooks

With LUG Helper's launch scripts, `starorg-codex hook install` adds a small block to
`sc-prelaunch.sh` and `sc-postexit.sh` in the prefix (backed up first) so every set-up channel
is re-applied before the game starts and blueprints are read after it exits. Because the
launcher may not have your shell's `PATH`, install the block with the absolute path:

```sh
starorg-codex hook install --bin ~/.local/bin/starorg-codex
starorg-codex hook status
```

Without `--bin`, `hook install` and the app's **Install** button (Settings > Game > Launch hooks)
both write the absolute path of the `starorg-codex` found on `PATH` (absolute `PATH` folders
only, executable files only), so the app and `hook status` agree; they fall back to a `PATH`
lookup at launch only when none is found. A block written by an older version (a `PATH`
lookup) shows as *Outdated*; install again to pin the path. If you move the CLI later, the
block shows as *Outdated* again.

`hook uninstall` removes the block again. A block written by 0.2 (old `starorg-strings`
markers) is reported as `broken`, "written before version 0.3" (*Old block* in the app): `hook install` refuses it, `hook uninstall` removes it. Use `--prefix` (or `--prelaunch-script` /
`--postexit-script`) when the prefix is not found automatically.

A hook never holds up the launcher: `--timeout` (60 s before launch, 120 s after exit by
default) is one deadline for everything it does (blueprint scan, game data read, apply). Each
step checks it, the extraction workers stop themselves at it, and a step that still runs 2 s
past it is stopped with the usual soft report (exit 0). Writes to `global.ini`, `user.cfg` and
the backups always finish. Caches are written to a temp name and renamed into place, so a
stopped run never leaves a half-written one. Hooks run at the lowest priority with at most 4
threads ([user guide: CPU and time](user-guide.md#cpu-and-time)); `--json` reports both under
`priority`.

The game text comes first. The WHERE TO GET lines need datasets that take minutes to build
on a new game build, so the hooks use them only once built: until then `global.ini` is applied
without them, the channel shows *Stale (WHERE TO GET lines)*, and the hooks do not rewrite the
file while the lines are still not ready. Whatever a hook leaves for later (those datasets, or
a game data read that did not fit the budget) the **post-exit** hook hands to a background
job (`hook background`, never started before launch): one at a time, lowest priority, at most
4 threads, no time limit, skipped while the game runs and stopped with its workers as soon as
it starts. It extracts what is missing, applies, and logs to
`~/.cache/starorg-codex/hook-background.log`; the next hook then finds everything up to date.
`--json` says `"background_job": true` when one was started.

## The app link (starorg-codex)

The app takes five kinds of `starorg-codex://` link:

- `starorg-codex://open/<screen>?q=<search>` opens a screen with its search filled in, for
  example from an answer of the local MCP server ([user guide](user-guide.md#links-that-open-a-screen)).
  It only navigates.
- `starorg-codex://nav/go?...` shows a place on the Navigation page, for example from StarOrg Lab
  ([user guide](user-guide.md#a-place-from-a-website)). It only navigates.
- `starorg-codex://fleet/import?ships=...` puts a ship list, for example from RSI+, into the paste box of
  the Ships screen's import ([user guide](user-guide.md#a-ship-list-from-a-link)). It imports nothing.
- The relay's **Open in Star Org Codex** button opens a `starorg-codex://relay/join?...` link. This
  version has no relay: the link only adds a line to Activity ([user guide](user-guide.md#share-with-a-relay)).
- `starorg-codex://overlay/sample`, `overlay/sample-off` and `overlay/test-alert` press the stream
  overlay's **Sample data** and **Test alert**, only while the overlay is on
  ([stream overlay](telemetry-overlay.md#links-from-another-program)).

- **deb and rpm** register the link with their menu entry.
- **AppImage, or a build you run unpacked:** the app registers itself when it starts. It writes
  `~/.local/share/applications/starorg-codex-app-handler.desktop` and makes it the handler with
  `xdg-mime`. It does not do this when an installed copy already handles the link.
- **Flatpak or Snap:** the app does not register anything.

To register an unpacked build by hand (change the path to yours):

```sh
mkdir -p ~/.local/share/applications
cat > ~/.local/share/applications/starorg-codex-app-handler.desktop <<'END'
[Desktop Entry]
Type=Application
Name=StarOrg Codex
Exec="/home/you/starorg-codex/starorg-codex-app" %u
Terminal=false
NoDisplay=true
MimeType=x-scheme-handler/starorg-codex;
END
update-desktop-database ~/.local/share/applications   # optional, if installed
xdg-mime default starorg-codex-app-handler.desktop x-scheme-handler/starorg-codex
xdg-mime query default x-scheme-handler/starorg-codex  # prints the file name above
```

To test it, run `xdg-open 'starorg-codex://open/loot?q=Compboard'`. The app starts if it is not
running (or comes to the front) on Loot with "Compboard" in the search, and Activity says a
link opened Loot. A valid link from the relay's page brings the window to the front with the
join dialog. With the stream
overlay on, `xdg-open 'starorg-codex://overlay/sample'` turns on its Sample data. To undo it,
delete the file, then remove the `x-scheme-handler/starorg-codex` line
from `~/.config/mimeapps.list`.

## Virpil LEDs (device access)

Device lights ([user guide](user-guide.md#devices-experimental)) open a Virpil device's
`hidraw` node, which Linux lets only root open until you add a rule. **The app never installs a
rule and never runs a command for you.** When it cannot open a device, the Devices screen shows
"Linux does not let this app open the device yet" with this rule and Copy buttons. Save it as
root under this name:

```text
# /etc/udev/rules.d/70-starorg-codex-virpil.rules
KERNEL=="hidraw*", ATTRS{idVendor}=="3344", TAG+="uaccess"
```

Then run:

```sh
sudo udevadm control --reload
sudo udevadm trigger
```

and unplug the device and plug it in again.

- The file name must sort before `73-seat-late.rules`, or `uaccess` does nothing; `70-` does.
- The rule lets the logged-in user open every `hidraw` node of Virpil devices, for every program
  that user runs, not only this app. A rule for the LED interface only is not tested yet.
- Check: `ls -l /dev/hidraw*` shows a `+` after the permissions of the Virpil nodes (an ACL).
- No other system package is needed: the app reads `hidraw` through sysfs, with no libusb and no
  libudev.
- Virpil lights do nothing yet: until device support is measured in, the app lists the device
  and sends nothing to it, rule or not.
- Running the game under Wine or Proton with the device in use is not checked yet.

## Build from source

Needs the Rust toolchain from `rust-toolchain.toml` (rustup installs it) and, for the app,
Node 24 and the WebKitGTK development packages (Debian/Ubuntu: `libwebkit2gtk-4.1-dev
libsoup-3.0-dev libgtk-3-dev librsvg2-dev`).

```sh
git clone https://github.com/voidput/starorg-codex && cd starorg-codex
cargo build --release --locked -p starorg-cli        # CLI: target/release/starorg-codex
install -m 755 target/release/starorg-codex ~/.local/bin/
cd app && npm ci && npx tauri build --bundles deb    # app: target/release/bundle/
```

A self-built app shows new versions but never installs them (download only).

## Installer script

`scripts/install-linux.sh` (POSIX `sh`, needs `curl`, `sha256sum`, `tar`):

| Option | Does |
|---|---|
| (none) | Latest release: download the CLI tarball and `SHA256SUMS`, check the checksum, install `starorg-codex` to `${XDG_BIN_HOME:-~/.local/bin}` |
| `--app` | Also the AppImage as `~/.local/bin/StarOrg-Codex.AppImage`, a menu entry `~/.local/share/applications/starorg-codex-app.desktop` and its icon; warns if neither `fusermount3` nor `fusermount` is found |
| `--version X.Y.Z` | That release instead of the latest |
| `--bin-dir DIR` | Install somewhere else |
| `--dry-run` | Resolve the release, check the files exist, print what would happen; writes nothing |
| `--uninstall` | Remove the CLI (with `--app` also the AppImage, menu entry and icon). Settings, backups and the game are kept |

It never uses sudo, refuses to run as root, writes only below your home (temp files go to
`~/.cache` and are removed) and stops if a checksum does not match or the release has no
`SHA256SUMS` yet (a release is complete a few minutes after it appears). When the install folder
is not on your `PATH` it prints the exact line to add for your shell (bash, zsh, fish or
`~/.profile`). `STARORG_REPO=owner/name` installs from a fork.

## Test checklist: LAN view and the stream overlay

For testers on a real Linux PC; the same steps as the
[Windows checklist](windows-test-checklist.md) sections 8c and 8d, with Linux's differences.
Tick each box; when something differs, note what you saw.

### LAN view

- [ ] Turn on Live telemetry. On Settings > **LAN view**, press **Turn on**.
      The card shows "Address in use: 192.168.x.x (private address), automatic" and the port
      (8766). Activity says `LAN view: listening (port 8766)`.
- [ ] Firewall: with ufw or firewalld blocking incoming connections, the phone cannot load the
      page until the rule in [Troubleshooting](#troubleshooting) is added. Note your firewall.
- [ ] With a VPN on (if you have one): note the address the card shows. A 10.x address from
      the VPN is the known limit; type the home address and press Turn on again.
- [ ] Pair a phone: press **Pair a device**. A QR code, a URL, a code `XXXX-XXXX` and
      "Closes in ..." show. Scan the QR with the phone's camera; the page opens and asks for a
      name. The PC shows "<name> asks to pair. Check number NNNN" and the phone the same 4
      digits. Press **Accept**: the phone shows the Cockpit page; the device is in the list.
- [ ] Pair once more with the typed code (open the plain URL, type the code). A wrong code is
      refused with a message; 3 wrong codes close the window.
- [ ] View: Cockpit, Missions and Session update while flying. No wallet balance, player name,
      file path, Start/Stop or setting appears. Turn the phone sideways: no cut-off text.
      Close the Live telemetry page on the PC: the phone keeps updating.
- [ ] Allow actions: in the device list turn **Allow actions** on for the phone and confirm
      "Allow actions from <name>?". Turn on **Allow game actions**. An Actions tab appears on
      the phone within a few seconds.
- [ ] Press: tap a harmless action (lights). It happens in game, the button shows Sent, and
      Activity says `LAN view: <name> pressed v_lights: ...`. Tap fast many times: some are
      refused, and Activity gets one line plus a count, not a flood.
- [ ] A dangerous action is refused: self destruct, eject and power off are only under
      "Pressed on the PC only" and cannot be tapped. Turn **Allow game actions** off: the
      phone's Actions page shows why and no buttons.
- [ ] Revoke: turn **Allow actions** off; the phone's next tap is refused and the Actions tab
      goes. Press **Remove**: the phone shows "Removed on the PC" at once and Activity says
      `LAN view: removed <name>`. **Remove all** (confirm): every device must pair again.
- [ ] Turn LAN view off: Activity says `LAN view: stopped (port 8766)` and the phone shows its
      reconnect banner.

### Stream overlay (OBS)

- [ ] Turn on Live telemetry. On Overlays & screens > **Stream overlay** turn the switch
      on: the badge says "Listening on 127.0.0.1:8768, waiting for an OBS page".
- [ ] Add a browser source: in OBS **+** -> **Browser**, name it "Codex ship bar". Press
      **Copy OBS URL** on Ship status bar and paste it into **URL** (Local file unticked), enter
      the Width and Height from **Copy size**, leave Custom CSS as it is, set Page permissions to
      **No access to OBS Studio**. The card now says 1 of 8 overlay pages open.
- [ ] Turn on **Sample data**: the bar draws on the scene. Note whether OBS's preview shows a
      checkerboard or your scene behind it: the page must be **transparent** (no black or white
      box). Turn Sample data off again.
- [ ] Add **Mission tracker** and **Alert pop-ups** the same way. Press **Test alert** on Alert
      pop-ups: one card slides in and leaves after a few seconds.
- [ ] Switch states: on Ship status bar turn **Location** on: the card warns "Stream overlay
      shows: location" and, in flight, the place appears; turn it off: it goes within a few seconds. On
      Mission tracker with a contract tracked and Location off: it shows "Contract" and the
      progress only. Change **Look** -> **Theme** to Light and **Plate opacity** to 60: the open
      source follows without a refresh. Type 99999 into Width: the card says it set 3840.
      Press **Reset**: the defaults come back.
- [ ] Restart the app while OBS runs: quit StarOrg Codex, wait 10 s (the sources
      go blank), start it again. The sources draw again by themselves within about 10 s. If one
      stays blank or shows an OBS error page, note it, then right-click -> **Refresh**.
- [ ] Turn the overlay off: every source goes blank; the card says Off. Turn it on again: they
      come back.
- [ ] Leave the sources open for 30 minutes in a scene: note OBS's CPU (`top` or your system monitor), and
      that the values still update.

## Troubleshooting

| Symptom | What to do |
|---|---|
| `starorg-codex: command not found` | The CLI is not in a `PATH` folder. Install it to `~/.local/bin` and add that folder to `PATH` ([above](#install-the-command-line-tool)); or call it by full path |
| Hooks do nothing although the CLI works in a terminal | The launcher has a different `PATH`: `starorg-codex hook install --bin ~/.local/bin/starorg-codex` |
| AppImage: nothing happens, or `No suitable fusermount binary found on the $PATH` | Install `fuse3` (it provides `fusermount3`), or run it with `--appimage-extract-and-run`. libfuse2 does not help |
| AppImage: "Permission denied" | `chmod +x StarOrg-Codex.AppImage`; also check the folder is not on a `noexec` mount |
| AppImage crashes at start on a rolling distro (Arch, CachyOS), Wayland errors in the terminal | A library bundled in the AppImage clashes with newer system ones. Try `GDK_BACKEND=x11 ./StarOrg-Codex.AppImage`, or extract it (`--appimage-extract`), delete `squashfs-root/usr/lib/libwayland-*` and run `squashfs-root/AppRun`. Building from source uses only system libraries |
| Window blank, white or black, or flickers (often NVIDIA) | The app already sets WebKitGTK workarounds on NVIDIA (`__NV_DISABLE_EXPLICIT_SYNC=1` and `WEBKIT_DISABLE_DMABUF_RENDERER=1` on KDE Wayland, `WEBKIT_DISABLE_DMABUF_RENDERER=1` on X11 and Hyprland). If it still fails, start it with `--safe-gpu` (adds `WEBKIT_DISABLE_COMPOSITING_MODE=1` too), or set `WEBKIT_DISABLE_DMABUF_RENDERER=1` yourself. If you set any of these variables yourself, the app leaves all of them alone. On some older WebKitGTK builds `--safe-gpu` can also turn WebGL off, so the Developer mode 3D model viewer may not work |
| No icon in the taskbar on Wayland | The window's app id is `starorg-codex-app`; the packages and the installer script ship a `starorg-codex-app.desktop` for it. For a hand-placed AppImage, run the installer with `--app` or create that file |
| .deb: "unable to locate package" | Use `./` before the file name: `sudo apt install ./StarOrg.Codex_<v>_amd64.deb` |
| "No Star Citizen install found" | Start the RSI Launcher in the prefix once (it writes the log we read), or Browse / `--prefix` / `--game-dir` ([first run](#first-run-find-the-game-in-the-wine-prefix)) |
| "refusing to run as root or elevated", or the app says it does not run as root | Run it as your normal user, without sudo |
| "the game is running for LIVE" | Quit the game fully (also check for a leftover `StarCitizen.exe` with `pgrep -af StarCitizen`), then apply again |
| A duplicate-case error (`data` and `Data`) | Two folders differ only in case inside the game folder; Wine may use either. Merge them by hand, then apply again. `starorg-codex doctor` reports casing problems |
| A cockpit display opens on the wrong screen, or not where you left it (Wayland) | Wayland does not let an app place its own windows, so a windowed or borderless display opens at the saved size where the compositor puts it. A fullscreen one can go to its screen: put it in a display set (Cockpits > Display settings) with that monitor and Fullscreen. Else move it to the touch panel: KDE Plasma Meta+Shift+Left/Right, or Alt+F3 -> Move to Screen; then tap Fullscreen. To have it land there every time, add a KWin window rule (System Settings > Window Management > Window Rules) matching the title `StarOrg Codex telemetry display` (the second and third end in ` 2` and ` 3`) with Screen set to the panel (and, if you like, Fullscreen). GNOME: Super+Shift+Left/Right. On X11 the saved place is used |
| A cockpit display blinks when you switch Windowed and Borderless (Wayland) | Expected: under Wayland the app cannot add or remove a window's title bar while it is open (GTK keeps the borderless window's empty title bar), so it closes the window and opens it again at its size, in the new mode. On X11 the switch is in place. A borderless window resizes from its outer edges with the mouse; Windowed has the desktop's own edges |
| A cockpit display: dragging by touch does nothing (Wayland) | Some compositors start a window move only from a mouse button. Drag the handle with the mouse once, or use the keyboard shortcuts above; Fullscreen and Close work by touch |
| Touches on the Xeneon Edge land on the main monitor | Map the touch panel to its output: KDE Plasma System Settings > Touchscreen -> pick the device > Target display; GNOME and X11 map it with `xinput map-to-output <device> <output>` (X11) or the panel's display settings. This is a desktop setting, not the app's |
| Developer mode: the 3D view says "The webview has no WebGL here (...)" | The model viewer needs WebGL 2. On some older WebKitGTK builds, `--safe-gpu` and `WEBKIT_DISABLE_COMPOSITING_MODE=1` can turn it off: try the app without them (and unset the variable). Otherwise check that the GPU driver is installed and working. "Export .glb" works either way; open the file in Blender |
| Developer mode: a sound will not play ("The app's webview could not play…", or `NotSupportedError`) | WebKitGTK plays sounds through GStreamer and needs gst-plugins-good for its audio output (`autoaudiosink`) and for `.wav`: Arch/CachyOS `sudo pacman -S gst-plugins-good`, Debian/Ubuntu `gstreamer1.0-plugins-good`, Fedora `gstreamer1-plugins-good`, openSUSE `gstreamer-plugins-good`; then restart the app. The AppImage has its own plugins from 2.2 on; an older AppImage has none and cannot use the system's (the app then says "This build of the app carries no sound plugins"): update it, or use the .deb or .rpm. Exporting the sound works everywhere |
| In-game text unchanged | The game reads `global.ini` only at start: restart the game. Check that `USER.cfg` in the channel folder has `g_language = english` |
| Devices shows "No permission" ("Linux does not let this app open the device yet") for a Virpil device | Save the udev rule the screen shows ([Virpil LEDs](#virpil-leds-device-access)), run the two commands, then unplug the device and plug it in again. The app never installs the rule |
| LAN view: a phone or tablet cannot open the page (it waits, then times out) | LAN view must be on with Live telemetry on (the card shows the address in use), and the device on the same network. A firewall that blocks incoming connections must let the port through on your home network only: `sudo ufw allow from 192.168.0.0/16 to any port 8766 proto tcp` (ufw; use your network's range), or `sudo firewall-cmd --zone=home --add-port=8766/tcp` with your connection in the `home` zone (firewalld; add `--permanent` to keep it). Use the port shown on the card if you changed it. The stream overlay (127.0.0.1 only) needs no firewall rule |
| Blueprints shows your character twice, or missions mark nothing `[Owned]` | A character reset gives a new id. Same account and name are merged on their own (the store is backed up first under the channel's `blueprints/backups/`). Otherwise: Blueprints > Fix owned blueprints > Re-scan game logs or Re-import from Smart Citizen into your current character, or choose "Any of my characters"; then re-apply. Command line: `starorg-codex blueprints rescan --dry-run`, `blueprints reimport --character <name> --dry-run` |
| The game wiped your blueprints but the app still marks them `[Owned]` | Blueprints > Fix owned blueprints > Reset blueprints, pick the character (and the day of the wipe if you have played since); then re-apply. Old logs do not bring them back. Command line: `starorg-codex blueprints reset --character <name> --dry-run` |

Diagnostics (Activity > Diagnostics) exports a report with user names and home paths replaced.
Attach it to a bug report, together with the output of `starorg-codex doctor`.
