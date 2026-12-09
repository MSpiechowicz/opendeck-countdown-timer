# opendeck-countdown-timer

**CountdownTimer** is a plugin for [OpenDeck](https://github.com/nekename/OpenDeck) that turns a Stream Deck key into an animated countdown timer. Press the key to start or pause it, and hold it to reset. Each key can use one of four looks. Duration, label and look are saved per key, and a running timer survives an OpenDeck restart. It runs on Linux with no dependencies beyond plain Node.js ≥ 22.

![animation preview: the four looks counting down, pause, hold to reset, done](docs/preview.gif)

![every look in every state: ready, running, paused, almost done, done](docs/states.png)

⬇️ **Download ready-to-install zip:** [`CountdownTimer.zip`](https://github.com/MSpiechowicz/opendeck-countdown-timer/releases/latest/download/CountdownTimer.zip) (always the latest version; release notes and older versions are on the [Releases page](https://github.com/MSpiechowicz/opendeck-countdown-timer/releases/latest)). See [Installation](#installation) below.

## What it does

| On the key | What happens |
|---|---|
| Press | Starts the countdown, or pauses it when it is running. While paused, the time blinks gently and a ⏸ badge shows in the corner. |
| Hold (~1 s) | Resets to the full duration. A ring fills while you hold, so you can let go in time if you change your mind. |
| Time is up | The key pulses red and shows **DONE**, and a short chime plays (optional). Press it to get back to the start. |

All four looks turn amber in the last 20 % and red in the last 5 %.

| Look | |
|---|---|
| **Ring** (default) | A glowing arc runs down clockwise around a minute-tick dial, with a spark at its tip. |
| **Hourglass** | Golden sand falls from the top bulb into a pile below. The hourglass flips over when you reset it and shakes when time is up. |
| **Liquid** | The whole key is liquid that drains as time passes, going violet → amber → red. The waves freeze while paused. |
| **Border** | The key's own border is the progress bar, with a spark running round it. This look has the biggest digits, plus a row of dots that ticks off the seconds. |

A running timer keeps counting while you are on another deck page, and still rings when it ends. Its state is saved in the key's settings, so after an OpenDeck restart it carries on, counting the time that passed while OpenDeck was closed.

### Settings (property inspector)

- **Look**: Ring, Hourglass, Liquid or Border, with live previews. **Use this look for all timer keys** applies it everywhere at once.
- **Label** (optional, up to 24 characters), for example `Stream`. Long labels shrink to fit and end with "…" if they still don't fit.
- **Duration**: hours, minutes and seconds (up to 99:59:59), or one of the presets 5m, 10m, 15m, 25m, 30m, 45m, 1h and 1h30. The default is 30 minutes. A running or paused timer keeps its countdown, and the new duration applies from the next reset.
- **Play a chime** on/off, plus a **Test** button. The plugin synthesises the chime itself (no audio files) and plays it through `pw-play`, `paplay` or `aplay`.
- **Reset now**

## Requirements

- Linux + OpenDeck ≥ 6.0
- Node.js ≥ 22 on the system (built-in WebSocket client; override the path with the `TIMER_NODE` env var)
- optional, for sound: PipeWire (`pw-play`), PulseAudio (`paplay`) or ALSA (`aplay`)

## Installation

### Option A: from the zip

1. **Download the zip:** [`CountdownTimer.zip`](https://github.com/MSpiechowicz/opendeck-countdown-timer/releases/latest/download/CountdownTimer.zip).
   It always points to the latest release. The [Releases page](https://github.com/MSpiechowicz/opendeck-countdown-timer/releases/latest) has the version number, release notes and older versions.
2. **Install it in OpenDeck:** open OpenDeck and go to **Plugins → Install from file**, then pick the downloaded zip.
   Don't unpack it first. The zip has the `io.github.mspiechowicz.countdowntimer.sdPlugin/` folder at its root, which is the layout OpenDeck expects.
3. **Put it on a key:** find the **Countdown Timer** category in the action list and drag **Countdown** onto a key. You don't need to restart anything.
4. **Set it up (optional):** select the key to open its settings, then pick a look, a duration and a label.

To update, download the newer zip and install it the same way.

### Option B: from source (git clone)

```bash
# 1. Clone the repo and link the plugin into OpenDeck's plugins directory
git clone https://github.com/MSpiechowicz/opendeck-countdown-timer.git
cd opendeck-countdown-timer
ln -s "$PWD/io.github.mspiechowicz.countdowntimer.sdPlugin" ~/.config/opendeck/plugins/

# (or copy the folder instead of linking it:
#  cp -r io.github.mspiechowicz.countdowntimer.sdPlugin ~/.config/opendeck/plugins/ )

# 2. Restart OpenDeck
pkill -x opendeck || true
setsid opendeck >/dev/null 2>&1 &
```

Then add **Countdown** to a key, as in step 3 above. With a symlink, `git pull` and an OpenDeck restart are all you need to update.

> The folder is named after the plugin UUID (`io.github.mspiechowicz.countdowntimer`), because OpenDeck requires the directory name to match the UUID in `manifest.json`.

### Troubleshooting

- **The key stays on the static ring image:** the plugin couldn't find Node.js ≥ 22. Check `node --version`. If Node is somewhere unusual, start OpenDeck with `TIMER_NODE=/path/to/node`.
- **No sound:** check that **Play a chime** is on in the key's settings and press **Test**. The plugin needs `pw-play` (PipeWire), `paplay` (PulseAudio) or `aplay` (ALSA) in `/usr/bin`.

## Releases (automatic)

Every push to `main` that changes the plugin folder (or `build-zip.sh`) triggers [`.github/workflows/release.yml`](.github/workflows/release.yml), which:

1. works out the next version with `tools/next-version.py` from the [Conventional Commits](https://www.conventionalcommits.org/) messages since the last tag: `fix:` and anything else bump the patch number, `feat:` bumps minor, and `type!:` or `BREAKING CHANGE` bumps major. If you raise `Version` in `manifest.json` yourself, that version is used as it is.
2. writes the version into `manifest.json` and commits it back to `main` (`chore(release): vX.Y.Z`),
3. builds `dist/CountdownTimer.zip` and publishes it as GitHub Release `vX.Y.Z`.

The download link at the top of this README always points to the latest release.

Local commands:

```bash
./build-zip.sh                  # dist/CountdownTimer.zip (the version comes from manifest.json)
tools/make-icons.sh             # renders every icon SVG to PNG (1x + @2x) and docs/store-icon.png
python3 tools/next-version.py   # prints the version the next release would get
node tools/preview.js docs      # re-renders docs/preview.gif + docs/states.png (needs rsvg-convert + ImageMagick)
```

## How it works

`run.sh` starts `plugin.js` with the host Node and clears any AppImage/Flatpak environment first. `plugin.js` talks to OpenDeck over the Stream Deck SDK v2 WebSocket protocol and keeps one timer per key. A running timer stores the wall-clock time it ends at rather than counting ticks, so it stays exact and survives restarts. `render.js` is a pure frame renderer: given a look, a timer state and a time, it returns a 144×144 SVG. The plugin pushes frames with `setImage` at about 10 fps and skips frames that have not changed. The settings panel loads the same `render.js` for its live previews.

## Repo layout

```
├── .github/workflows/release.yml # auto version + zip + GitHub Release on push to main
├── build-zip.sh                 # packages the plugin into dist/CountdownTimer.zip
├── docs/                        # preview GIF, states grid, store icon
├── tools/
│   ├── next-version.py          # next release version from Conventional Commits
│   ├── make-icons.sh            # SVG -> PNG icons
│   └── preview.js               # offline GIF / states renderer
└── io.github.mspiechowicz.countdowntimer.sdPlugin/
    ├── manifest.json            # plugin + action definition
    ├── run.sh                   # launcher: finds Node ≥ 22, scrubs AppImage/Flatpak env
    ├── plugin.js                # SDK v2 protocol, timers, hold-to-reset, persistence, sound
    ├── render.js                # the four animated looks (SVG frames)
    ├── sound.js                 # synthesised "time is up" chime
    ├── pi/inspector.html        # settings panel with live previews
    ├── icon.svg / icon.png      # plugin icon (+ @2x)
    └── icons/                   # action list icon + default key image (SVG + PNG)
```

## License

See [LICENSE](LICENSE).
