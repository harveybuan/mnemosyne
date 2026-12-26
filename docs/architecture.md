# How Mnemosyne is built

Rust reads the memory, builds the graph, gives every star its orbit and watches for changes. A small page of plain JavaScript and WebGL2, without a build step, draws it in macOS's own web view through Tauri.

| File | What it does |
|---|---|
| `src/memory.rs` | reads the database, read-only; the privacy filter `VISIBLE`, routine entries, names of stars |
| `src/projects.rs` | which folders are the same project (worktrees belong to theirs) |
| `src/codemaps.rs` | finds and reads Graphify's `graph.json` files |
| `src/sky.rs` | builds stars and lines from all of it |
| `src/layout.rs` | the orbit of every star; pure and deterministic |
| `src/world.rs` | the open view, and the places that are saved |
| `src/watch.rs` | the two live threads |
| `src/reading.rs` | the reading pane and the search |
| `src/commands.rs` | what the page may ask |
| `src/cli.rs` | the commands for agents and terminals |
| `ui/js/` | camera, drawing, names, input, panels |

## Rules that must hold

1. **Read only.** Connections are opened read-only and with `query_only`. The app has no network access and the page has no rights beyond hearing events and dragging the window.
2. **One filter.** Every query for memories that leads to the page or the command line goes through `VISIBLE`. (Tasks carry no privacy marks in harness-mem, so there is nothing to filter them by.) Text comes from `content_redacted` only, never from `title`, `content` or `raw_text`. The filter is applied again when an entry is read.
3. **Nothing jumps.** A star keeps its orbit when others arrive. A new one takes the next free place: time runs outward along the arms.
4. **Text is text.** Everything from the memory is set with `textContent`; there is no `innerHTML`. The command line removes control characters.
5. **The window never waits.** Code maps are read on a thread of their own, because macOS may hold a read until the user has answered a question about permission.

## Where a star is

Each star has a parent and circles it: radius, start angle, height, speed, tilt. Its place at a moment is a short formula along its parents, at most three deep. The formula exists twice, in the vertex shader (`gl.js`) and in `space.js` for pointing and names. Change both.

- **Project**: a spiral galaxy with its own tilt and turning; its size grows with the root of its memories.
- **Session**: a star system on an arm, from two memories on. **Memory**: circles its session.
- **Topic**: a file, package, symbol or address that two or more memories name. It floats above the disc, or between the galaxies that share it.
- **Code group**: on a ring around the galaxy; inside a project every part of the code circles its group.
- **Task**: close to the core, joined to the tasks it needs.

The disc turns as one, so the arms never wind up. Places are saved as a hash of the star's id and four numbers.

## Live

One thread asks SQLite's `data_version` every second, which costs next to nothing, and reads again when another program has written, at most every 1.5 seconds. It also reads once a minute without that, because an entry can expire. The graph is compared with the last one, and only a real difference reaches the page. Known code maps are checked every 3 seconds, new places every 15.

## Trying things

`python3 scripts/demo.py <folder>` makes a memory with invented projects. `cargo build --features drive,custom-protocol` makes a test build that runs JavaScript from the file `MNEMOSYNE_DRIVE` in the page and writes answers to `MNEMOSYNE_DRIVE_OUT`; that feature is never part of the app that `build.sh` makes. `mnemosyne --measure` prints counts and times for the memory in `MNEMOSYNE_DB`.
