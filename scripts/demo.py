#!/usr/bin/env python3
"""Makes a made-up memory to try Mnemosyne on.

    python3 scripts/demo.py <folder>

Everything in it is invented. The same memory comes out each time; only its dates
move, so that it always ends now.
"""
import json
import os
import random
import shlex
import sqlite3
import sys
from datetime import datetime, timedelta, timezone

MARK = 0x6D6E656D  # tells a demo database from any other
DAYS = 182
SEED = 11

# The files are listed in the order of what they are for.
# name, memories, sessions, extension, what one works on, files, packages
PROJECTS = [
    ("pebble-engine", 700, 54, "rs",
     "the sprite batcher|collision checks|the scene loader|audio mixing|the input map|tilemap drawing|"
     "the fixed time step|asset hot reload|the particle system|save slots|the debug overlay|camera shake",
     "batch|collide|scene|audio|input|tilemap|clock|assets|particles|savegame|overlay|camera|renderer|math|entity",
     "winit|wgpu|serde|glam|rodio"),
    ("featherlog", 340, 26, "ts",
     "the sighting form|the species search|photo uploads|the life list|offline sync|the map of sightings|"
     "rare bird alerts|the season chart|sharing a checklist|the dawn reminder",
     "SightingForm|speciesSearch|photoUpload|lifeList|sync|sightingsMap|alerts|seasonChart|checklist|reminders|db",
     "expo|zod|date-fns|sqlite"),
    ("crumb-and-crust", 290, 23, "tsx",
     "the order form|the daily menu|pickup times|the sourdough page|the photo gallery|gift vouchers|"
     "the newsletter box|opening hours|allergen labels|the checkout",
     "OrderForm|Menu|PickupTimes|Sourdough|Gallery|Vouchers|Newsletter|Hours|Allergens|Checkout|Layout|theme",
     "react|zod|date-fns|vite"),
    ("ladle", 240, 19, "py",
     "the ingredient parser|unit conversion|scaling a recipe|fraction handling|the shopping list|"
     "importing from plain text|timer detection|nutrition notes",
     "parser|units|scale|fractions|shopping|importer|timers|nutrition|cli|models",
     "pytest|rich|pydantic"),
    ("sprout-sensor", 200, 16, "cpp",
     "the soil moisture reading|the watering schedule|battery sleep|the frost warning|sensor calibration|"
     "the greenhouse display|wireless reconnects",
     "moisture|schedule|power|frost|calibrate|display|radio|main|logger",
     "platformio|arduinojson|sqlite"),
    ("tide-tables", 170, 14, "go",
     "the tide forecast|the harbour picker|the week view|caching forecasts|the printable calendar|moon phases",
     "forecast|harbour|week|cache|calendar|moon|server|routes",
     "chi|sqlite"),
    ("paper-lantern", 140, 12, "js",
     "the page builder|the feed|draft previews|the tag pages|image resizing|the dark theme",
     "build|feed|preview|tags|images|theme|markdown|config",
     "marked|vite"),
    ("chess-coach", 120, 10, "py",
     "the puzzle picker|the opening drills|mistake review|the spaced repetition|the board view",
     "puzzles|openings|review|schedule|board|engine",
     "pytest|sqlite|pydantic"),
    ("knit-patterns", 90, 8, "ts",
     "the chart editor|stitch counting|yarn estimates|printing a pattern",
     "chartEditor|stitches|yarn|print|palette",
     "react|zod|vite"),
    ("trail-notes", 80, 7, "swift",
     "route recording|the elevation profile|offline maps|the packing list",
     "Recorder|Elevation|OfflineMaps|PackingList|Store",
     "sqlite"),
    ("star-atlas", 60, 5, "rs",
     "the constellation lines|the sky projection|the planet positions",
     "constellations|projection|planets|catalog",
     "serde|glam"),
    ("quiet-inbox", 40, 4, "go",
     "the digest rules|the morning summary",
     "rules|digest|mailbox",
     "sqlite"),
    ("dotfiles", 20, 3, "sh",
     "the shell prompt|the setup script",
     "prompt|setup|aliases",
     ""),
    ("seed-swap", 8, 2, "py",
     "the seed list|trade requests",
     "seeds|trades",
     ""),
]

MAPPED = ("pebble-engine", "featherlog", "crumb-and-crust")

ASKS = [
    "Can you look at {f}? It feels off since last week.",
    "Let's finish {f} today.",
    "Please make {f} easier to follow.",
    "{F} needs tests before we change anything else.",
    "Why is {f} so slow on the first run?",
    "I want to rework {f}, step by step.",
]

# type, title, body
NOTES = {
    "context": [
        ("How {f} is put together", "Read through `{file}` first. It loads the settings, then hands the work to `{other}`.\nNothing else calls it directly, so a change stays local."),
        ("Where {f} starts", "The entry point is in `{file}`. Two callers reach it:\n- the normal start\n- the retry after a failed load"),
        ("Current state of {f}", "It works for the usual case. Empty input and very long names are not handled yet."),
        ("What calls {f}", "Only `{other}` does, once at start-up. It passes the settings in and keeps the result."),
        ("Notes on {f} after a first read", "The naming is clear, the order is not. `{file}` does setup and work in one place."),
        ("Open question about {f}", "Should an empty result be an error or just nothing? For now it shows an empty view."),
        ("{F} on a slow machine", "Tried it with the throttle on. It stays usable; the first load takes the longest."),
    ],
    "action": [
        ("Reworked {f}", "- split the long function in `{file}`\n- moved the shared part into `{other}`\n- added a test for the empty case"),
        ("Added a regression test for {f}", "The test failed first, showing the bug, and passes with the fix in `{file}`."),
        ("Cleaned up {f}", "Removed an unused branch and renamed two confusing values. Behaviour is unchanged; all tests pass."),
        ("Fixed an off-by-one in {f}", "The last item was skipped. `{file}` now walks the whole list, and there is a test for a list of one."),
        ("Gave {f} a clearer error", "The message now names what was wrong and what to do. It lives in `{file}`."),
        ("Moved {f} into its own module", "- new file `{file}`\n- `{other}` imports it\n- no behaviour change, tests pass"),
        ("Sped up the first run of {f}", "Read the file once instead of twice. The start is now noticeably quicker."),
        ("Handled empty input in {f}", "Returns early with an empty result, with a test beside `{file}`."),
        ("Documented {f}", "A short note at the top of `{file}` says what goes in and what comes out."),
    ],
    "decision": [
        ("Keep {f} simple", "We will **not** add a plugin system for this. One function in `{file}` is enough until a second case really appears."),
        ("{F} stays on the device", "No server call is needed. The data is small, so it is kept beside `{other}` and works offline."),
        ("One source of truth for {f}", "`{file}` owns the value. Everything else asks it instead of keeping a copy."),
    ],
    "lesson": [
        ("{F} broke on a time zone", "The times were compared as text. Parse them first, then compare.\nAdded a test with a date near midnight."),
        ("Do not cache {f} too early", "The cache hid a real change for a whole afternoon. It is now cleared whenever `{file}` is saved."),
        ("Measure before speeding up {f}", "The slow part was reading the file twice, not the loop we had suspected."),
    ],
    "pattern": [
        ("Small pure functions around {f}", "Keep reading and writing at the edges; `{file}` only takes values and gives values back."),
        ("Errors in {f} are told in plain words", "Each failure says what happened and what to try next."),
    ],
    "preference": [
        ("Short names, no abbreviations in {f}", "Prefer `minutes` over `mins`. The code is read far more often than it is written."),
        ("Show {f} before polishing it", "A rough version on screen beats a finished one nobody has seen."),
    ],
    "summary": [
        ("Where {f} stands", "Done:\n- the main path\n- tests for the edges\n\nStill open: a nicer message when the input is empty."),
        ("Wrapped up {f}", "The change is small and covered by tests. Next time: look at how `{other}` uses it."),
    ],
}
WEIGHTS = {"context": 30, "action": 34, "decision": 11, "lesson": 8, "pattern": 6, "preference": 4, "summary": 3}

GROUP_WORDS = ["core", "loading", "drawing", "storage", "settings", "input", "helpers", "network", "tests", "layout", "timing", "errors"]
VERBS = ["load", "save", "draw", "parse", "check", "update", "build", "find", "merge", "reset", "sort", "apply"]
NOUNS = ["State", "Item", "List", "Frame", "Entry", "Config", "Batch", "Cache", "Event", "Result", "Page", "Value"]


def source(project_ext, name):
    return "src/{}.{}".format(name, project_ext)


def shares(total, parts, rng):
    """Splits `total` into `parts` uneven whole numbers of at least 2."""
    weights = [rng.uniform(0.35, 1.8) for _ in range(parts)]
    sizes = [max(2, int(total * w / sum(weights))) for w in weights]
    at = 0
    while sum(sizes) < total:
        sizes[at % parts] += 1
        at += 1
    while sum(sizes) > total:
        biggest = max(range(parts), key=sizes.__getitem__)
        sizes[biggest] -= 1
    return sizes


def stamp(moment):
    return moment.strftime("%Y-%m-%dT%H:%M:%SZ")


def memory(folder, db_path):
    rng = random.Random(SEED)
    now = datetime.now(timezone.utc).replace(second=0, microsecond=0)
    db = sqlite3.connect(db_path)
    db.executescript(
        """pragma journal_mode=wal;
        pragma application_id={};
        create table mem_observations(id text primary key, project text, session_id text, title text,
          content_redacted text, observation_type text, tags_json text, privacy_tags_json text,
          archived_at text, expires_at text, observed_at text, created_at text);
        create table mem_entities(id integer primary key, name text, entity_type text);
        create table mem_observation_entities(observation_id text, entity_id integer);
        create table mem_links(id integer primary key autoincrement, from_observation_id text,
          to_observation_id text, relation text, invalidated_at text);
        create table mem_work_items(work_id text primary key, project text, title text, description text, status text);
        create table mem_work_dependencies(from_work_id text, to_work_id text);""".format(MARK)
    )
    entities = {}
    counter = {"memory": 0, "session": 0}

    def add(path, session, title, body, kind, tags, when):
        counter["memory"] += 1
        key = "obs-{:05d}".format(counter["memory"])
        db.execute(
            "insert into mem_observations values(?,?,?,?,?,?,?,'[]',null,null,?,?)",
            (key, path, session, title, body, kind, json.dumps(tags), stamp(when), stamp(when)),
        )
        return key

    def name(observation, entity, kind):
        if (entity, kind) not in entities:
            entities[(entity, kind)] = len(entities) + 1
            db.execute("insert into mem_entities values(?,?,?)", (entities[(entity, kind)], entity, kind))
        db.execute("insert into mem_observation_entities values(?,?)", (observation, entities[(entity, kind)]))

    def note_for(kind, deck):
        """No note comes twice in a session until all of its kind have been used."""
        if not deck.get(kind):
            deck[kind] = rng.sample(NOTES[kind], len(NOTES[kind]))
        return deck[kind].pop()

    for rank, (project, total, sessions, ext, features, files, packages) in enumerate(PROJECTS):
        path = os.path.join(folder, "projects", project)
        os.makedirs(path, exist_ok=True)
        features = features.split("|")
        files = [source(ext, f) for f in files.split("|")]
        packages = [p for p in packages.split("|") if p]
        # A few projects are busy right now, the small ones have rested for a while.
        rest = 0 if rank < 4 else rng.randint(1, 8 + rank * 5)
        starts = sorted(rng.uniform(rest, DAYS) for _ in range(sessions))
        starts[0] = rest if rank else 0
        starts.reverse()
        earlier = []
        for number, (age, size) in enumerate(zip(starts, shares(total, sessions, rng))):
            counter["session"] += 1
            session = "sess-{:04d}".format(counter["session"])
            at = rng.randrange(len(features))
            feature = features[at]
            here = [files[(at + k) % len(files)] for k in range(3)]
            words = {"f": feature, "F": feature[0].upper() + feature[1:]}
            # The newest session of the first project ends a few minutes ago.
            when = now - timedelta(days=age, minutes=size * 3 + 4 + rank)
            made, deck = [], {}
            for i in range(size):
                words["file"], words["other"] = here[0], rng.choice(here[1:])
                when += timedelta(minutes=rng.randint(1, 3))
                when = min(when, now - timedelta(minutes=2))
                if i == 0:
                    body = rng.choice(ASKS).format(**words)
                    key = add(path, session, "user_prompt", body, "context", ["user_prompt"], when)
                else:
                    kind = "summary" if i == size - 1 else rng.choices(list(WEIGHTS), WEIGHTS.values())[0]
                    title, text = note_for(kind, deck)
                    body = "## {}\n\n{}".format(title.format(**words), text.format(**words))
                    key = add(path, session, "assistant_response", body, kind, [], when)
                    if rng.random() < 0.3:
                        relation = rng.choice(["causes", "extends", "part_of", "derives", "follows"])
                        db.execute(
                            "insert into mem_links(from_observation_id,to_observation_id,relation) values(?,?,?)",
                            (made[-1] if rng.random() < 0.7 or not earlier else rng.choice(earlier[-60:]), key, relation),
                        )
                    if earlier and rng.random() < 0.03:
                        db.execute(
                            "insert into mem_links(from_observation_id,to_observation_id,relation) values(?,?,?)",
                            (key, rng.choice(earlier), rng.choice(["updates", "contradicts"])),
                        )
                made.append(key)
                if rng.random() < 0.3:
                    name(key, rng.choice(here), "file")
                if packages and rng.random() < 0.07:
                    name(key, rng.choice(packages), "package")
                if rng.random() < 0.012:
                    name(key, rng.choice(["README.md", "CHANGELOG.md", ".github/workflows/test.yml"]), "file")
            earlier += made
            note = "Worked on {}. The main path is done and tested.".format(feature)
            add(path, session, "session_end", json.dumps({"summary": note}), "summary", ["session_end"], min(when, now))

    tasks = [
        ("pebble-engine", "Batch sprites by texture", "closed"),
        ("pebble-engine", "Add a fixed time step", "closed"),
        ("pebble-engine", "Hot reload tilemaps", "in_progress"),
        ("pebble-engine", "Ship the sample platformer", "blocked"),
        ("pebble-engine", "Write the getting started guide", "open"),
        ("featherlog", "Sync sightings made offline", "in_progress"),
        ("featherlog", "Alert for rare birds nearby", "blocked"),
        ("featherlog", "Draw the season chart", "open"),
        ("crumb-and-crust", "Choose a pickup time at checkout", "closed"),
        ("crumb-and-crust", "Label allergens on the menu", "in_progress"),
        ("crumb-and-crust", "Sell gift vouchers", "open"),
        ("ladle", "Read mixed fractions", "closed"),
        ("ladle", "Make one shopping list from many recipes", "open"),
        ("sprout-sensor", "Sleep between readings", "in_progress"),
        ("sprout-sensor", "Warn before a frosty night", "blocked"),
    ]
    for i, (project, title, status) in enumerate(tasks):
        db.execute(
            "insert into mem_work_items values(?,?,?,?,?)",
            ("task-{:02d}".format(i + 1), os.path.join(folder, "projects", project), title,
             "{}.\n\nDone when it works on a fresh start and has a test.".format(title), status),
        )
    for first, then in [(1, 3), (2, 3), (3, 4), (4, 5), (6, 7), (6, 8), (9, 11), (12, 13), (14, 15)]:
        db.execute("insert into mem_work_dependencies values(?,?)", ("task-{:02d}".format(first), "task-{:02d}".format(then)))
    db.commit()
    db.close()
    return counter["memory"], counter["session"]


def code_maps(folder):
    """Small maps in the form `graphify update` writes."""
    rng = random.Random(SEED + 1)
    for project, _, _, ext, _, files, _ in PROJECTS:
        if project not in MAPPED:
            continue
        files = files.split("|")
        nodes, links, groups = [], [], []
        for community, stem in enumerate(files):
            label = "{} {}".format(stem[0].upper() + stem[1:], GROUP_WORDS[community % len(GROUP_WORDS)])
            members = []
            for part in (stem, stem + "_test", stem + "_types")[: rng.choice([2, 2, 3])]:
                path = source(ext, part)
                head = "{}_{}".format(community, part)
                nodes.append({"id": head, "label": path.split("/")[-1], "community": community,
                              "community_name": label, "source_file": path, "source_location": "L1"})
                members.append(head)
                for k in range(rng.randint(4, 13)):
                    key = "{}_{}".format(head, k)
                    nodes.append({"id": key, "label": "{}{}()".format(rng.choice(VERBS), rng.choice(NOUNS)),
                                  "community": community, "community_name": label, "source_file": path,
                                  "source_location": "L{}".format(8 + k * 17)})
                    links.append({"source": head, "target": key, "relation": "contains"})
                    if rng.random() < 0.7:
                        links.append({"source": key, "target": rng.choice(members), "relation": "calls"})
                    members.append(key)
            groups.append(members)
        for members in groups:
            for other in rng.sample(groups, 3):
                for _ in range(rng.randint(1, 4)):
                    links.append({"source": rng.choice(members), "target": rng.choice(other), "relation": "calls"})
        out = os.path.join(folder, "projects", project, "graphify-out")
        os.makedirs(out, exist_ok=True)
        with open(os.path.join(out, "graph.json"), "w") as f:
            json.dump({"nodes": nodes, "links": links}, f)


def main():
    if len(sys.argv) != 2 or sys.argv[1].startswith("-"):
        sys.exit("usage: python3 scripts/demo.py <folder>")
    folder = os.path.abspath(sys.argv[1])
    db_path = os.path.join(folder, "memory.db")
    if os.path.isdir(folder) and os.listdir(folder) and not os.path.exists(db_path):
        sys.exit("{} is not empty and not a demo. Name a new folder.".format(folder))
    os.makedirs(folder, exist_ok=True)
    if os.path.exists(db_path):
        old = sqlite3.connect(db_path)
        try:
            mark = old.execute("pragma application_id").fetchone()[0]
        except sqlite3.DatabaseError:
            mark = None
        old.close()
        if mark != MARK:
            sys.exit("{} was not made by this script. It stays.".format(db_path))
    state = os.path.join(folder, "state")
    for path in (db_path, db_path + "-wal", db_path + "-shm", os.path.join(state, "sky.bin")):
        if os.path.exists(path):
            os.remove(path)
    memories, sessions = memory(folder, db_path)
    code_maps(folder)
    # The app takes a fresh heartbeat for a running memory service.
    with open(os.path.join(folder, "daemon.heartbeat"), "w") as f:
        f.write("demo\n")

    where = "MNEMOSYNE_DB={} MNEMOSYNE_STATE={}".format(shlex.quote(db_path), shlex.quote(state))
    print("Made {} entries in {} sessions of {} invented projects in {}".format(memories, sessions, len(PROJECTS), folder))
    print("\nStart the app on it, from the repository:")
    print("  {} cargo run --release --features custom-protocol".format(where))
    print("or with the installed app:")
    print("  {} /Applications/Mnemosyne.app/Contents/MacOS/mnemosyne".format(where))
    print("\n(Three minutes after this, the app says the memory service is not running: there is none.)")


if __name__ == "__main__":
    main()
