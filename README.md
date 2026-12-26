<h1 align="center">Mnemosyne</h1>

<p align="center"><b>Your AI agents' memory as a living galaxy.</b><br>
A light, native Mac app that turns what your coding agents remember into a sky you can fly through.</p>

![The whole sky: every project is a galaxy](docs/images/sky.png)

Coding agents remember decisions, lessons and actions, but that memory sits in a database nobody looks at. Mnemosyne shows it. Every project is a spiral galaxy, every session a small star system, every memory a star. Click one and you fly there and read it.

Mnemosyne (say *nih-MOZ-uh-nee*) is the Greek goddess of memory and the mother of the Muses.

- **Live.** When an agent stores a memory or starts a project, its star appears within about a second. Nothing that was there moves out of its place.
- **One sky for everything.** Memories from [harness-mem](https://github.com/Chachamaru127/harness-mem), code maps from [Graphify](https://github.com/Graphify-Labs/graphify), and tasks with what they depend on.
- **For agents too.** `mnemosyne search` and `mnemosyne read` give any agent the same memory in few tokens. See [AGENTS.md](AGENTS.md).
- **Private.** It only reads, and it has no network access. Entries marked private or sensitive are never shown.
- **Light.** Rust and [Tauri](https://tauri.app), an app of about 8 MB. No account, no background service, no login item.

| Fly into a galaxy | Read a memory and what it is connected to | Step inside a project and its code |
|---|---|---|
| ![A galaxy](docs/images/galaxy.png) | ![The reading pane](docs/images/reading.png) | ![A project with its code map](docs/images/code.png) |

*All pictures show made-up data from `scripts/demo.py`.*

## Install

You need a Mac with macOS 13 or later, [Rust](https://rustup.rs) and the Xcode command line tools (`xcode-select --install`). It has been tried on Apple silicon with macOS 27 only.

```sh
git clone https://github.com/harveybuan/mnemosyne.git
cd mnemosyne
scripts/build.sh      # makes build/Mnemosyne.app
scripts/install.sh    # copies it to /Applications
```

There is no ready-made download yet. The app is signed for your own Mac only, so macOS asks again for access to your folders after each new build.

**Where the memory comes from.** Mnemosyne shows the database of [harness-mem](https://github.com/Chachamaru127/harness-mem), which records what Claude Code, Codex and other agents do. Without it the sky is empty, so try the demo first:

```sh
python3 scripts/demo.py /tmp/mnemosyne-demo   # prints the command that opens it
```

**Code maps** are optional. Run `graphify update .` in a project and its map appears around the galaxy. On the first start macOS asks whether Mnemosyne may read Downloads, Documents, Desktop or an external drive. That is only to find these maps; your memory shows without it.

## Flying

| | |
|---|---|
| Drag | turn the sky |
| Scroll or pinch | fly nearer or farther |
| Shift-drag | shift the view |
| Click a star | fly there and read it |
| Double-click | step inside a project, or see what is joined to a star |
| Point at a star | everything stops, so that you can read it |
| Drag a galaxy's core | move the galaxy; it stays there |
| `⌘K` or `/` | search |
| `Esc` | back out, one level at a time |
| `Space` · `0` · `+` `-` · arrows | pause · whole sky · zoom · turn |

The list at the bottom left explains the colours, and shows or hides each kind.

## On the command line

```sh
# once, if you like: any folder on your PATH will do
ln -s /Applications/Mnemosyne.app/Contents/MacOS/mnemosyne ~/.local/bin/mnemosyne

mnemosyne projects
mnemosyne search "retry limit" --project my-app
mnemosyne read m:obs_123
```

To let your agents use it, copy the short block from [AGENTS.md](AGENTS.md#add-this-to-your-own-agent-file) into your own `CLAUDE.md` or `AGENTS.md`.

## What is shown, and what is not

Left out everywhere, in the window and on the command line: entries that are archived, expired, or marked private or sensitive. Of redacted entries only the redacted text is used. Tasks have no such marks in harness-mem, so they are always shown. Routine entries such as "agent turn completed" are not worth a star and are left out too.

The app saves one file, `~/Library/Application Support/Mnemosyne/sky.bin`, with the places of the stars. It holds numbers only, no names and no text.

What a command prints goes to whoever ran it. If that is an agent with a cloud model, the text goes to that model like everything else the agent reads.

## Settings

| | |
|---|---|
| `MNEMOSYNE_DB` | another memory database (default `~/.harness-mem/harness-mem.db`) |
| `MNEMOSYNE_STATE` | another folder for `sky.bin` and `graphs.json` |
| `graphs.json` in that folder | code maps kept elsewhere: `{"project name": "/path/to/graph.json"}` |

## Working on it

`cargo test` runs the tests. [docs/architecture.md](docs/architecture.md) explains how it is built. Everyone is welcome to use and improve it: see [CONTRIBUTING.md](CONTRIBUTING.md). Please never attach a real memory database or a screenshot of one; `scripts/demo.py` makes a safe one.

## License

[MIT](LICENSE). harness-mem and Graphify are separate projects with their own licences; nothing of theirs is included here. This app is not related to the flashcard program of the same name.
