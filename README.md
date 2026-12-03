<p align="center"><img src="docs/icon.png" width="48" alt="Snip"></p>

# Snip

**Press Ctrl+Q, drag over any part of the screen, paste it anywhere.**

Snip is a small screenshot tool for Windows. The area you select goes straight to the clipboard. There is no file to save, and the editor only opens if you ask for it. It also keeps your last 10 copies one click away. It lives in the tray, works with several monitors and scaled displays, and the whole app is a ~300 KB `.exe` that idles at about 2 MB of memory.

![Snip selecting part of the screen](docs/shot.png)

## How it works

- `Ctrl+Q` freezes and dims the screen.
- Drag to select. The size in pixels shows under the selection while you drag.
- Let go and the image is on the clipboard. A small note with a thumbnail confirms it, then fades out.
- `Esc` or a right click cancels.

## Mark it up

Click the "Copied" note to open the snip in a small editor and mark it in red: a box, an arrow or a freehand pen. Press `Enter` or `Ctrl+C` and the marked image replaces the plain one on the clipboard.

![Marking up a snip](docs/markup.png)

Keys: `1` box, `2` arrow, `3` pen, `Ctrl+Z` undo, `Enter` or `Ctrl+C` copy, `Esc` close. Snips picked from the clipboard drawer can be marked up the same way.

## Clipboard drawer

The same `Ctrl+Q` also slides up a drawer above the tray clock with the last 10 things you copied, text or images. Click one, or press its number key (`1` to `0`), and it goes back on the clipboard.

![Clipboard drawer](docs/drawer.png)

The history lives in memory only. Nothing is written to disk, and it is gone when Snip quits.

## Why not Win+Shift+S and Win+V?

They do the same jobs. Snip puts both behind one shortcut and is a bit quicker: one hand stays on the left side of the keyboard, there is no mode toolbar to pick from, and no Snipping Tool notification shows up afterwards. If the Windows shortcuts already work for you, you don't need this.

## Notes

- While Snip runs, Ctrl+Q belongs to it in every app. Apps that use Ctrl+Q to quit won't receive it.
- Tray icon: left click to snip, right click for *Start with Windows* and *Quit*.
- The UI is in English. Turkish is under tray icon -> *Language*, or start it once with `Snip.exe --lang tr`.

## Download

1. Grab `Snip.exe` from the [latest release](../../releases/latest) and put it anywhere.
2. Run it. Optional: right click the tray icon and tick *Start with Windows*.

> Windows SmartScreen may warn about an unknown publisher (the exe isn't code-signed). Click *More info -> Run anyway*, or build it yourself (below).

## Build from source

Written in Rust. Install [rustup](https://rustup.rs), then:

```powershell
git clone https://github.com/nihat3371/snip
cd snip
cargo build --release
```

The exe lands in `target\release\Snip.exe`. The older C# version is kept under the `csharp-v1.2.1` tag.

## Family

Small, fast, calm Windows tools: [Mote](https://github.com/nihat3371/mote) (Markdown reader) Â· [Glint](https://github.com/nihat3371/glint) (ask Claude about your screen) Â· [Prism](https://github.com/nihat3371/prism) (batch image converter) Â· Snip.

## License

[MIT](LICENSE)
