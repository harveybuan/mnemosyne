# Contributing

Everyone is welcome to use, change and improve Mnemosyne. Small fixes can come straight as a pull request; for anything larger, open an issue first so that we agree on the direction.

## Getting started

```sh
git clone https://github.com/harveybuan/mnemosyne.git
cd mnemosyne
cargo test
python3 scripts/demo.py /tmp/mnemosyne-demo   # an invented memory, and the command that opens it
```

You need a Mac, [Rust](https://rustup.rs) and the Xcode command line tools. There is no build step for the page in `ui/`. [docs/architecture.md](docs/architecture.md) explains the parts and the rules that must hold.

## Before you open a pull request

- `cargo test` passes, and a changed behaviour has a test.
- The app still only reads, still has no network access, and still leaves out private and sensitive entries.
- You looked at it: say what you tried, and add a picture if the look changed.
- **Never include a real memory**: no database, no text from one, no screenshot of one, no names or paths from your machine. Use `scripts/demo.py`.

Contributions written with an AI agent are fine. Read and understand them before you send them.

## Good places to start

- A ready-made, signed download, so that nobody has to build it
- Better topics than file names, which would join the galaxies better
- Other sources of memory besides harness-mem
- Linux and Windows
- Moving through time: how the sky grew

## Reporting a problem

Open an issue with what you did, what you saw, and your macOS version. If private entries can be seen somewhere, please report it with [invented data](scripts/demo.py) only.

By contributing you agree that your work is published under the [MIT license](LICENSE).
