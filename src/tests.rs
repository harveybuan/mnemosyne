//! Behaviour tests on small made-up databases.
use crate::codemaps::{Finder, Map};
use crate::memory::{self, Reader};
use crate::sky::{self, Graph, Kind};
use crate::{cli, layout, projects, reading, world};
use rusqlite::{params, Connection};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

const HOME: &str = "/Users/ana";

fn folder() -> PathBuf {
    static N: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!(
        "mnemosyne-test-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

struct Mem {
    db: PathBuf,
    writer: Connection,
}

/// One made-up row; only what a test cares about is set.
#[derive(Clone, Copy)]
struct Row<'a> {
    id: &'a str,
    project: &'a str,
    session: &'a str,
    title: &'a str,
    text: &'a str,
    kind: &'a str,
    tags: &'a str,
    privacy: &'a str,
    archived: Option<&'a str>,
    expires: Option<&'a str>,
}

fn row<'a>(id: &'a str, project: &'a str, text: &'a str) -> Row<'a> {
    Row { id, project, session: "s1", title: "assistant_response", text, kind: "context", tags: "[]", privacy: "[]", archived: None, expires: None }
}

impl Mem {
    fn new() -> Mem {
        let db = folder().join("memory.db");
        let writer = Connection::open(&db).unwrap();
        writer
            .execute_batch(
                "pragma journal_mode=wal;
                 create table mem_observations(id text primary key, project text, session_id text, title text,
                   content text, content_redacted text, raw_text text, observation_type text, tags_json text,
                   privacy_tags_json text, archived_at text, expires_at text, observed_at text, created_at text);
                 create table mem_entities(id integer primary key, name text, entity_type text);
                 create table mem_observation_entities(observation_id text, entity_id integer);
                 create table mem_links(id integer primary key autoincrement, from_observation_id text,
                   to_observation_id text, relation text, invalidated_at text);
                 create table mem_work_items(work_id text primary key, project text, title text, description text, status text);
                 create table mem_work_dependencies(from_work_id text, to_work_id text);",
            )
            .unwrap();
        Mem { db, writer }
    }

    fn add(&self, r: Row) {
        self.writer
            .execute(
                "insert into mem_observations values(?1,?2,?3,?4,?5,?5,?5,?6,?7,?8,?9,?10,null,'2026-01-01T10:00:00Z')",
                params![r.id, r.project, r.session, r.title, r.text, r.kind, r.tags, r.privacy, r.archived, r.expires],
            )
            .unwrap();
    }

    fn names(&self, observation: &str, entity: &str, kind: &str) {
        let known: Option<i64> = self
            .writer
            .query_row("select id from mem_entities where name=?1 and entity_type=?2", [entity, kind], |r| r.get(0))
            .ok();
        let id = known.unwrap_or_else(|| {
            self.writer.execute("insert into mem_entities(name,entity_type) values(?1,?2)", [entity, kind]).unwrap();
            self.writer.last_insert_rowid()
        });
        self.writer.execute("insert into mem_observation_entities values(?1,?2)", params![observation, id]).unwrap();
    }

    fn link(&self, from: &str, to: &str, relation: &str) {
        self.writer
            .execute("insert into mem_links(from_observation_id,to_observation_id,relation) values(?1,?2,?3)", [from, to, relation])
            .unwrap();
    }

    fn reader(&self) -> Reader {
        Reader::open(&self.db, HOME).unwrap()
    }

    fn graph(&self) -> Graph {
        sky::build(&self.reader().read().unwrap(), &[])
    }
}

fn has(g: &Graph, id: &str) -> bool {
    g.nodes.iter().any(|n| n.id == id)
}

fn linked(g: &Graph, a: &str, b: &str) -> bool {
    let at = |id: &str| g.nodes.iter().position(|n| n.id == id).map(|i| i as u32);
    match (at(a), at(b)) {
        (Some(a), Some(b)) => g.links.iter().any(|&(x, y)| (x, y) == (a, b) || (x, y) == (b, a)),
        _ => false,
    }
}

#[test]
fn hidden_rows_reach_nothing() {
    let m = Mem::new();
    m.add(row("ok1", "/w/app", "plain visible words"));
    m.add(row("ok2", "/w/app", "more visible words"));
    let hidden = [
        Row { privacy: "[\"Private\"]", ..row("h1", "/w/app", "SECRET one") },
        Row { privacy: "[\"sensitive\"]", ..row("h2", "/w/app", "SECRET two") },
        Row { archived: Some("2026-01-02T00:00:00Z"), ..row("h3", "/w/app", "SECRET three") },
        Row { expires: Some("2020-01-01T00:00:00Z"), ..row("h4", "/w/app", "SECRET four") },
        Row { privacy: "[\"private\"]", title: "session_end", ..row("h5", "/w/app", "{\"summary\":\"SECRET note\"}") },
        Row { privacy: "[\"private\"]", session: "s9", ..row("h6", "/w/SECRET-project", "SECRET six") },
    ];
    for r in hidden {
        m.add(r);
        m.names(r.id, "SECRET_file.rs", "file");
        m.link("ok1", r.id, "causes");
        m.link(r.id, "ok2", "causes");
    }
    let mut reader = m.reader();
    let snap = reader.read().unwrap();
    let g = sky::build(&snap, &[]);
    assert!(has(&g, "m:ok1") && has(&g, "m:ok2"));
    for n in &g.nodes {
        assert!(!n.label.contains("SECRET") && !n.id.contains("SECRET") && !n.id.starts_with("m:h"), "{}", n.id);
    }
    assert!(snap.notes.values().all(|v| !v.contains("SECRET")));
    let c = reader.connection();
    assert!(reading::search(c, &g, "secret").unwrap().is_empty());
    assert!(reading::detail(c, &g, &[], "m:h1").is_err());
    for id in g.nodes.iter().map(|n| n.id.clone()) {
        let d = serde_json::to_string(&reading::detail(c, &g, &[], &id).unwrap()).unwrap();
        assert!(!d.contains("SECRET"), "{id}");
    }
}

#[test]
fn a_memory_hidden_after_the_sky_was_built_cannot_be_read() {
    let m = Mem::new();
    m.add(row("a", "/w/app", "SECRET soon"));
    let reader = m.reader();
    let g = m.graph();
    m.writer.execute("update mem_observations set privacy_tags_json='[\"private\"]'", []).unwrap();
    assert!(reading::detail(reader.connection(), &g, &[], "m:a").is_err());
    assert!(reading::search(reader.connection(), &g, "soon").unwrap().is_empty());
}

#[test]
fn text_of_a_redacted_row_comes_only_from_the_redacted_column() {
    let m = Mem::new();
    for id in ["a", "b"] {
        m.add(Row { privacy: "[\"redact\"]", ..row(id, "/w/app", "placeholder") });
        m.writer
            .execute(
                "update mem_observations set title='SECRET title', content='SECRET body', raw_text='SECRET raw',
                 content_redacted='[REDACTED] hello there' where id=?1",
                [id],
            )
            .unwrap();
        m.names(id, "SECRET_TOKEN", "symbol");
    }
    let reader = m.reader();
    let g = m.graph();
    let c = reader.connection();
    let all = format!(
        "{}{}{}",
        g.nodes.iter().map(|n| n.label.clone() + &n.id).collect::<String>(),
        serde_json::to_string(&reading::search(c, &g, "hello").unwrap()).unwrap(),
        serde_json::to_string(&reading::detail(c, &g, &[], "m:a").unwrap()).unwrap()
    );
    assert!(all.contains("hello there") && !all.contains("SECRET"), "{all}");
    assert!(reading::search(c, &g, "SECRET").unwrap().is_empty());
}

#[test]
fn routine_entries_are_left_out() {
    let r = memory::is_routine;
    assert!(r("", "[]", "agent turn completed"));
    assert!(r("session_start", "[]", "{\"source\":\"startup\"}"));
    assert!(r("", "[\"hook\",\"session_end\"]", "{}"));
    assert!(r("", "[]", "  No response requested.  "));
    assert!(r("", "[]", "   \n "));
    assert!(r("", "[]", "## Memory Writing Agent: Phase 2 (Consolidation)\n\nYou are one."));
    assert!(r("", "[]", "# Overview\n\nGenerate 0 to 3 hyperpersonalized suggestions for what this user can do"));
    assert!(r("", "[]", "Consolidate the supplied rollout summaries into `memory_summary.md`"));
    assert!(r("", "[]", "You are an expert at upholding safety and compliance standards for suggestions."));
    assert!(!r("", "[]", "We moved the login to the new form."));
    assert!(!r("", "[]", "continue"));
}

#[test]
fn labels_say_the_first_thing_that_means_something() {
    let l = memory::label;
    assert_eq!(l("# Overview\n\n**Fixed** the `login` form"), "Fixed the login form");
    assert_eq!(l("<environment_context>\n<cwd>/x</cwd>\n</environment_context>\nAdd a button"), "Add a button");
    assert_eq!(l("# Chrome tabs:\n- one tab\n- Current URL: x\n\n## My request for Codex:\nMake it blue"), "Make it blue");
    assert_eq!(l("```rust\nfn x() {}\n```\nThat is all"), "That is all");
    assert_eq!(l("See [the run](#local_1) now"), "See the run now");
    let long = l(&"héllo wörld — 日本語 ".repeat(20));
    assert!(long.chars().count() <= 81 && long.ends_with('…'), "{long}");
    assert_eq!(l("<note>only inside</note>"), "only inside");
    assert_eq!(l(""), "");
}

#[test]
fn project_names() {
    let n = |p| projects::name(p, HOME);
    assert_eq!(n("/Users/ana"), "Home folder");
    assert_eq!(n("/Users/ana/code/app/"), "app");
    assert_eq!(n("/Users/ana/code/app::scope"), "app");
    assert_eq!(n("/Users/ana/.t3/worktrees/app/t3-12ab"), "app");
    assert_eq!(n("/Users/ana/.t3/worktrees/app/t3-12ab/src-tauri"), "app");
    assert_eq!(n("/Users/ana/code/shop/.claude/worktrees/fix-x"), "shop");
    assert_eq!(n("/Volumes/X/scratch-workspaces/a/b/notes"), "Scratch");
    assert_eq!(n("scratch-2026-01-01-abc"), "Scratch");
    assert_eq!(n("/var/folders/x/T/od-conn-test-q0"), "Scratch");
    assert_eq!(n("moonbase"), "moonbase");
}

#[test]
fn a_write_from_another_connection_is_noticed() {
    let m = Mem::new();
    m.add(row("a", "/w/app", "first"));
    let mut reader = m.reader();
    reader.read().unwrap();
    assert!(!reader.changed().unwrap());
    m.add(row("b", "/w/app", "second"));
    assert!(reader.changed().unwrap());
    assert!(has(&sky::build(&reader.read().unwrap(), &[]), "m:b"));
}

#[test]
fn a_new_project_with_only_a_session_start_shows_at_once() {
    let m = Mem::new();
    m.add(Row { title: "session_start", ..row("a", "/w/fresh", "{\"source\":\"startup\"}") });
    let g = m.graph();
    assert!(has(&g, "p:fresh"));
    assert_eq!(g.nodes.len(), 1);
}

#[test]
fn archiving_removes_the_star() {
    let m = Mem::new();
    m.add(row("a", "/w/app", "first"));
    m.add(row("b", "/w/app", "second"));
    let mut reader = m.reader();
    assert!(has(&sky::build(&reader.read().unwrap(), &[]), "s:s1"));
    m.writer.execute("update mem_observations set archived_at='2026-01-02' where id='b'", []).unwrap();
    let g = sky::build(&reader.read().unwrap(), &[]);
    assert!(!has(&g, "m:b"));
    // One memory is not a session: it hangs on its project.
    assert!(!has(&g, "s:s1") && linked(&g, "p:app", "m:a"));
}

#[test]
fn links_are_capped_and_filtered() {
    let m = Mem::new();
    for id in ["a", "b", "c", "d"] {
        m.add(Row { session: id, ..row(id, "/w/app", "text") });
    }
    m.add(Row { session: "a", ..row("e", "/w/app", "text") });
    m.link("a", "d", "follows");
    m.link("a", "b", "causes");
    m.link("a", "c", "derives");
    m.link("a", "e", "updates");
    m.link("b", "c", "shared_entity");
    m.link("c", "d", "extends");
    m.writer.execute("update mem_links set invalidated_at='2026-01-01' where relation='extends'", []).unwrap();
    let g = m.graph();
    assert!(linked(&g, "m:a", "m:b") && linked(&g, "m:a", "m:c"));
    assert!(!linked(&g, "m:a", "m:d"), "third link out");
    assert!(!linked(&g, "m:a", "m:e"), "updates inside one session");
    assert!(!linked(&g, "m:b", "m:c") && !linked(&g, "m:c", "m:d"));
}

#[test]
fn topics_need_two_memories_and_a_real_name() {
    let m = Mem::new();
    m.add(row("a", "/w/app", "text"));
    m.add(row("b", "/w/app", "text"));
    for id in ["a", "b"] {
        m.names(id, "main.rs", "file");
        m.names(id, "instead", "symbol");
        m.names(id, "The", "symbol");
        m.names(id, "loadUser", "symbol");
        m.names(id, "http://localhost:3000/x", "url");
    }
    m.names("a", "once.rs", "file");
    let g = m.graph();
    let topics: Vec<&str> = g.nodes.iter().filter(|n| n.kind == Kind::Topic).map(|n| n.id.as_str()).collect();
    assert_eq!(topics, ["t:file:main.rs", "t:symbol:loadUser"]);
}

fn write_map(path: &Path, second_label: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        path,
        format!(
            "{{\"nodes\":[{{\"id\":\"f\",\"label\":\"main.rs\",\"community\":0,\"source_file\":\"src/main.rs\"}},
             {{\"id\":\"g\",\"label\":\"{second_label}\",\"community\":0,\"source_file\":\"src/main.rs\"}}],
             \"links\":[{{\"source\":\"f\",\"target\":\"g\",\"relation\":\"contains\"}}]}}"
        ),
    )
    .unwrap();
}

#[test]
fn a_half_written_code_map_keeps_the_old_one() {
    let root = folder();
    let project = root.join("work/app");
    let path = project.join("graphify-out/graph.json");
    write_map(&path, "start");
    let mut finder = Finder::new(root.join("home"), root.join("none.json"));
    let folders = vec![("app".to_string(), project.clone())];
    assert!(finder.look(&folders));
    assert_eq!(finder.maps()[0].parts.len(), 2);
    assert!(!finder.check());

    std::fs::write(&path, "{\"nodes\":[{\"id\":\"f\",").unwrap();
    assert!(!finder.check());
    assert_eq!(finder.maps()[0].parts[1].label, "start");

    write_map(&path, "launch_it");
    assert!(finder.check());
    assert_eq!(finder.maps()[0].parts[1].label, "launch_it");

    std::fs::remove_file(&path).unwrap();
    assert!(!finder.check());
    assert_eq!(finder.maps().len(), 1);
}

#[test]
fn a_file_topic_joins_the_code_that_holds_it() {
    let root = folder();
    let project = root.join("app");
    write_map(&project.join("graphify-out/graph.json"), "start");
    let mut finder = Finder::new(root.join("home"), root.join("none.json"));
    finder.look(&[("app".to_string(), project)]);
    let m = Mem::new();
    for id in ["a", "b"] {
        m.add(row(id, "/w/app", "text"));
        m.names(id, "main.rs", "file");
    }
    let maps: Vec<Arc<Map>> = finder.maps();
    let g = sky::build(&m.reader().read().unwrap(), &maps);
    assert!(linked(&g, "t:file:main.rs", "c:app:code:0"));
    assert!(linked(&g, "p:app", "c:app:code:0"));
    let (inside, _) = world::view_graph(&g, &maps, &world::View::Project { name: "app".into() }).unwrap();
    assert!(has(&inside, "x:app:code:g") && has(&inside, "m:a") && linked(&inside, "c:app:code:0", "x:app:code:g"));
}

/// About 3,000 stars in eight projects: sessions of ten memories and some memories alone.
fn made_up(extra: usize, new_project: bool) -> Graph {
    let mut g = Graph::default();
    let projects = 8 + u32::from(new_project);
    for p in 0..projects {
        g.push(format!("p:{p}"), Kind::Project, 1.0, p);
    }
    let mut sessions = HashMap::new();
    for i in 0..2700usize {
        let p = (i % 36).min(7) as u32;
        let alone = i % 9 == 0;
        let parent = if alone {
            p
        } else {
            *sessions.entry((p, i / 600)).or_insert_with(|| {
                let at = g.push(format!("s:{p}-{}", i / 600), Kind::Session, 10.0, p);
                g.links.push((p, at));
                at
            })
        };
        let at = g.push(format!("m:{i}"), Kind::Memory, 1.0, p);
        g.nodes[at as usize].at = format!("{i:06}");
        g.links.push((parent, at));
        if i % 50 < 2 {
            let topic = format!("t:file:{}", i / 50);
            let t = g.find(&topic).unwrap_or_else(|| g.push(topic, Kind::Topic, 2.0, p));
            g.links.push((at, t));
        }
    }
    g.push("w:1".into(), Kind::TaskOpen, 3.0, 0);
    g.push("c:0:code:1".into(), Kind::Group, 9.0, 0);
    for i in 0..extra {
        // New memories: into a session, on their own, and into the new project.
        let p = if i < 4 { 2 } else { 8 };
        let parent = if i % 2 == 0 && i < 4 { sessions[&(2, 0)] } else { p };
        let at = g.push(format!("m:new{i}"), Kind::Memory, 1.0, p);
        g.nodes[at as usize].at = format!("9{i}");
        g.links.push((parent, at));
    }
    g
}

fn by_id(g: &Graph, l: &layout::Layout) -> HashMap<String, (String, [u32; 6])> {
    g.nodes
        .iter()
        .zip(&l.orbits)
        .map(|(n, o)| {
            let parent = g.nodes.get(o.parent as usize).map_or_else(String::new, |p| p.id.clone());
            (n.id.clone(), (parent, [o.radius, o.angle, o.height, o.speed, o.tilt, o.lean].map(f32::to_bits)))
        })
        .collect()
}

#[test]
fn the_same_input_gives_the_same_places_and_all_are_numbers() {
    let g = made_up(0, false);
    let a = layout::sky(&g, &mut Default::default());
    let b = layout::sky(&g, &mut Default::default());
    assert_eq!(a.orbits, b.orbits);
    for o in &a.orbits {
        assert!([o.radius, o.angle, o.height, o.speed, o.tilt, o.lean].iter().all(|v| v.is_finite()));
    }
    // Every parent chain ends, at most three deep.
    for o in &a.orbits {
        let (mut at, mut depth) = (o.parent, 0);
        while at != u32::MAX {
            (at, depth) = (a.orbits[at as usize].parent, depth + 1);
            assert!(depth <= 3);
        }
    }
}

#[test]
fn galaxies_do_not_overlap_and_time_runs_outward() {
    let g = made_up(0, false);
    let l = layout::sky(&g, &mut Default::default());
    assert_eq!(l.galaxies.len(), 8);
    for (i, a) in l.galaxies.iter().enumerate() {
        for b in &l.galaxies[i + 1..] {
            let (p, q) = (l.orbits[a.core as usize], l.orbits[b.core as usize]);
            let d = ((p.radius - q.radius).powi(2) + (p.angle - q.angle).powi(2) + (p.height - q.height).powi(2)).sqrt();
            assert!(d >= a.radius + b.radius, "{d} < {} + {}", a.radius, b.radius);
        }
    }
    let radius = |id: &str| l.orbits[g.find(id).unwrap() as usize].radius;
    assert!(radius("m:9") < radius("m:2691"), "the oldest is nearer the core");
}

#[test]
fn nothing_jumps_when_new_things_arrive() {
    let before = made_up(0, false);
    let mut slots = layout::Slots::new();
    let first = by_id(&before, &layout::sky(&before, &mut slots));
    let after = made_up(5, true);
    let second = by_id(&after, &layout::sky(&after, &mut slots));
    assert_eq!(second.len(), first.len() + 6);
    for (id, values) in &first {
        assert_eq!(&second[id], values, "{id}");
    }
    // And again from what was saved and read back.
    let path = folder().join("sky.bin");
    world::save_slots(&path, &slots).unwrap();
    let third = by_id(&after, &layout::sky(&after, &mut world::load_slots(&path)));
    assert_eq!(second, third);
}

#[test]
fn a_session_that_appears_takes_the_place_of_its_first_memory() {
    let m = Mem::new();
    m.add(row("a", "/w/app", "first"));
    let mut slots = layout::Slots::new();
    let g = m.graph();
    let l = layout::sky(&g, &mut slots);
    let alone = l.orbits[g.find("m:a").unwrap() as usize];
    m.add(row("b", "/w/app", "second"));
    let g = m.graph();
    let l = layout::sky(&g, &mut slots);
    let at = |id: &str| l.orbits[g.find(id).unwrap() as usize];
    assert_eq!((at("s:s1").radius, at("s:s1").angle), (alone.radius, alone.angle));
    assert_eq!(at("m:a").parent, g.find("s:s1").unwrap());
}

#[test]
fn saved_places_hold_no_names_and_survive_damage() {
    let path = folder().join("state/sky.bin");
    let slots: layout::Slots = [(layout::key("p:app"), [1.5, -2.0, 3.0, 2.0]), (layout::key("m:x"), [4.0, 0.0, 7.25, 0.0])].into();
    world::save_slots(&path, &slots).unwrap();
    assert_eq!(world::load_slots(&path), slots);
    let bytes = std::fs::read(&path).unwrap();
    assert!(!bytes.windows(3).any(|w| w == b"app"), "no names in the file");
    std::fs::write(&path, &bytes[..bytes.len() - 3]).unwrap();
    assert!(world::load_slots(&path).len() <= 1);
    assert!(world::load_slots(Path::new("/nowhere/sky.bin")).is_empty());
}

#[test]
fn privacy_tags_hide_however_they_are_written() {
    let m = Mem::new();
    for (id, privacy) in [("a", r#"["priva\u0074e"]"#), ("b", r#"["sensiti\u0076e"]"#), ("c", r#"[" Private "]"#), ("d", "not json"), ("e", r#""private""#),
        ("f", r#"["\tPrivate\t"]"#), ("g", r#"["sensitive\n"]"#), ("h", r#"["\u00a0private\u200b"]"#)] {
        m.add(Row { privacy, ..row(id, "/w/app", "hidden words") });
    }
    m.add(Row { privacy: r#"["other"]"#, ..row("ok", "/w/app", "open words") });
    let g = m.graph();
    assert_eq!(g.nodes.iter().filter(|n| n.kind.is_memory()).map(|n| n.id.as_str()).collect::<Vec<_>>(), ["m:ok"]);
    assert_eq!(reading::search(&memory::open(&m.db).unwrap(), &g, "words").unwrap().len(), 1);
}

/// A project with `parts` parts in one map, in the order given.
fn with_code(parts: &[&str]) -> (Mem, PathBuf) {
    let dir = folder().join("app");
    std::fs::create_dir_all(dir.join("graphify-out")).unwrap();
    let nodes: Vec<String> = parts.iter().map(|p| format!(r#"{{"id":"{p}","label":"{p}","community":1,"source_file":"{p}.rs"}}"#)).collect();
    let links: Vec<String> = parts[1..].iter().map(|p| format!(r#"{{"source":"{}","target":"{p}"}}"#, parts[0])).collect();
    std::fs::write(dir.join("graphify-out/graph.json"), format!(r#"{{"nodes":[{}],"links":[{}]}}"#, nodes.join(","), links.join(","))).unwrap();
    let m = Mem::new();
    m.add(row("a", dir.to_str().unwrap(), "first"));
    m.add(row("b", dir.to_str().unwrap(), "second"));
    (m, dir)
}

fn maps_of(m: &Mem, dir: &Path) -> (Graph, Arc<Vec<Arc<Map>>>) {
    let mut finder = Finder::new(PathBuf::from(HOME), PathBuf::from("/nowhere"));
    finder.look(&[("app".into(), dir.to_path_buf())]);
    let maps = finder.maps();
    (sky::build(&m.reader().read().unwrap(), &maps), Arc::new(maps))
}

#[test]
fn an_open_view_does_not_jump_either() {
    let (m, dir) = with_code(&["heart", "k", "z"]);
    for view in [world::View::Project { name: "app".into() }, world::View::Local { id: "s:s1".into(), depth: 2 }] {
        let (g, maps) = maps_of(&m, &dir);
        let mut w = world::World::new(folder().join("sky.bin"));
        w.take_sky(g, maps);
        w.show(view.clone()).unwrap();
        let first = by_id(&w.shown.graph, &w.shown.layout);
        // Something new in the middle of the list, for both the code and the memory.
        let (_, richer) = with_code(&["heart", "b", "k", "z"]);
        std::fs::copy(richer.join("graphify-out/graph.json"), dir.join("graphify-out/graph.json")).unwrap();
        m.add(row(&format!("new{}", first.len()), dir.to_str().unwrap(), "third"));
        let (g, maps) = maps_of(&m, &dir);
        w.take_sky(g, maps);
        let second = by_id(&w.shown.graph, &w.shown.layout);
        assert!(second.len() > first.len(), "{view:?}");
        for (id, values) in &first {
            assert_eq!(&second[id], values, "{id} in {view:?}");
        }
    }
}

#[test]
fn a_part_of_the_code_has_a_local_view() {
    let (m, dir) = with_code(&["heart", "k", "z"]);
    let (g, maps) = maps_of(&m, &dir);
    let id = "x:app:code:k".to_string();
    let (local, _) = world::view_graph(&g, &maps, &world::View::Local { id: id.clone(), depth: 1 }).unwrap();
    assert_eq!(local.nodes[0].id, id);
    assert!(has(&local, "x:app:code:heart"));
    assert!(world::view_graph(&g, &maps, &world::View::Local { id: "x:app:code:nothing".into(), depth: 1 }).is_err());
}

#[test]
fn what_is_gone_is_forgotten_in_time() {
    let (m, dir) = with_code(&["heart", "k"]);
    let mut finder = Finder::new(PathBuf::from(HOME), PathBuf::from("/nowhere"));
    let folders = [("app".to_string(), dir.clone())];
    assert!(finder.look(&folders));
    std::fs::remove_file(dir.join("graphify-out/graph.json")).unwrap();
    assert!(!finder.check());
    assert_eq!(finder.maps().len(), 1, "it may only be away for a moment");
    finder.grace = std::time::Duration::ZERO;
    assert!(finder.check());
    assert!(finder.maps().is_empty());

    let mut w = world::World::new(folder().join("sky.bin"));
    for round in 0..40 {
        m.writer.execute("delete from mem_observations", []).unwrap();
        for k in 0..200 {
            m.add(row(&format!("r{round}-{k}"), "/w/app", "words"));
        }
        w.take_sky(m.graph(), Arc::default());
    }
    assert!(w.places() < 2700, "{}", w.places());
}

#[test]
fn a_moved_galaxy_takes_its_stars_and_leaves_the_others() {
    let g = made_up(0, false);
    let mut w = world::World::new(folder().join("sky.bin"));
    w.take_sky(g.clone(), Default::default());
    let before = by_id(&g, &w.shown.layout);
    w.move_project("3", [1.0, 2.0, 3.0]).unwrap();
    let after = by_id(&g, &w.shown.layout);
    let changed: Vec<&String> = before.keys().filter(|&k| before[k] != after[k]).filter(|k| !k.starts_with("t:")).collect();
    assert_eq!(changed, ["p:3"]);
    assert!(w.move_project("nope", [0.0; 3]).is_err());
    assert!(w.move_project("3", [f32::NAN, 0.0, 0.0]).is_err());
}

#[test]
fn the_local_view_goes_as_deep_as_asked_on_rings() {
    let mut g = Graph::default();
    for i in 0..5 {
        g.push(format!("m:{i}"), Kind::Memory, 1.0, u32::MAX);
    }
    g.links = vec![(0, 1), (1, 2), (2, 3), (3, 4)];
    for depth in 1..=3 {
        let (v, steps) = world::view_graph(&g, &[], &world::View::Local { id: "m:0".into(), depth }).unwrap();
        assert_eq!(v.nodes.len(), depth as usize + 1);
        assert_eq!(v.links.len(), depth as usize);
        let l = layout::solar(&v, &steps);
        assert_eq!(l.orbits[0].parent, u32::MAX);
        assert!(l.orbits[1..].windows(2).all(|w| w[0].radius < w[1].radius));
    }
}

#[test]
fn an_unknown_star_is_a_plain_error() {
    let m = Mem::new();
    m.add(row("a", "/w/app", "text"));
    let g = m.graph();
    let reader = m.reader();
    for id in ["m:zz", "s:zz", "p:zz", "x:a:b:c", "", "nonsense"] {
        assert!(reading::detail(reader.connection(), &g, &[], id).is_err(), "{id}");
    }
    assert!(world::view_graph(&g, &[], &world::View::Local { id: "m:zz".into(), depth: 1 }).is_err());
    assert!(world::view_graph(&g, &[], &world::View::Project { name: "zz".into() }).is_err());
}

/// `MNEMOSYNE_DB=copy.db cargo test --release -- --ignored --nocapture`
#[test]
#[ignore = "needs MNEMOSYNE_DB"]
fn measure_the_real_shape() {
    let db = std::env::var_os("MNEMOSYNE_DB").expect("MNEMOSYNE_DB");
    let named = folder().join("graphs.json");
    crate::measure(Path::new(&db), &std::env::var("HOME").unwrap_or_default(), named).unwrap();
}

fn words(line: &str) -> Vec<String> {
    line.split_whitespace().map(str::to_string).collect()
}

/// What a command line prints on this memory, or the message it fails with.
fn command(m: &Mem, args: &[&str]) -> Result<String, String> {
    let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    cli::run(&cli::parse(&args)?, &m.db, HOME)
}

#[test]
fn command_lines_are_understood() {
    let p = |line: &str| cli::parse(&words(line));
    let search = |words: &str, project: Option<&str>, limit| cli::Command::Search { words: words.into(), project: project.map(Into::into), limit };
    assert_eq!(p("projects").unwrap(), cli::Request { command: cli::Command::Projects, json: false });
    assert_eq!(p("--json search two words").unwrap(), cli::Request { command: search("two words", None, 20), json: true });
    assert_eq!(p("search a --project app --limit 5").unwrap().command, search("a", Some("app"), 5));
    assert_eq!(p("search --limit=500 a").unwrap().command, search("a", None, 60));
    assert_eq!(p("search -- --help me").unwrap().command, search("--help me", None, 20));
    assert_eq!(p("read m:1").unwrap().command, cli::Command::Read { id: "m:1".into(), max_chars: 8000 });
    assert_eq!(p("read m:1 --max-chars 10").unwrap().command, cli::Command::Read { id: "m:1".into(), max_chars: 10 });
    assert_eq!(p("read t:file:a b.rs").unwrap_err(), "read takes one id (put quotes around an id with spaces)");
    assert_eq!(p("search x --help").unwrap().command, cli::Command::Help);
    assert_eq!(p("-V").unwrap().command, cli::Command::Version);
    for bad in ["nothing", "--nothing", "--json", "search", "search x --limit", "search x --limit 0", "search x --limit no",
        "read", "read m:1 --limit 2", "projects more", "projects --project a", "search x --max-chars 2"]
    {
        assert!(p(bad).is_err(), "{bad}");
    }
}

#[test]
fn hidden_rows_appear_in_no_command() {
    let m = Mem::new();
    m.add(row("ok1", "/w/app", "plain visible words"));
    m.add(row("ok2", "/w/app", "more visible words"));
    let hidden = [
        Row { privacy: "[\"private\"]", ..row("h1", "/w/app", "SECRET words one") },
        Row { privacy: "[\"Sensitive\"]", ..row("h2", "/w/app", "SECRET words two") },
        Row { archived: Some("2026-01-02T00:00:00Z"), ..row("h3", "/w/app", "SECRET words three") },
        Row { expires: Some("2020-01-01T00:00:00Z"), ..row("h4", "/w/app", "SECRET words four") },
        Row { privacy: "[\"private\"]", title: "session_end", ..row("h5", "/w/app", "{\"summary\":\"SECRET note\"}") },
        Row { privacy: "[\"private\"]", session: "s9", ..row("h6", "/w/SECRET-project", "SECRET words six") },
    ];
    for r in hidden {
        m.add(r);
        m.names(r.id, "SECRET_file.rs", "file");
        m.link("ok1", r.id, "causes");
    }
    for json in [&["--json"][..], &[]] {
        let run = |args: &[&str]| command(&m, &[args, json].concat());
        let mut all = run(&["projects"]).unwrap() + &run(&["search", "words"]).unwrap();
        assert!(all.contains("ok1") && all.contains("app"), "{all}");
        for id in m.graph().nodes.iter().map(|n| n.id.clone()) {
            all += &run(&["read", &id]).unwrap();
        }
        assert!(!all.contains("SECRET") && !all.contains("m:h"), "{all}");
        assert!(!run(&["search", "SECRET"]).unwrap().contains("m:"));
        for id in ["m:h1", "m:h2", "m:h3", "m:h4", "m:h5", "m:h6", "s:s9", "p:SECRET-project"] {
            assert!(run(&["read", id]).is_err(), "{id}");
        }
        assert!(run(&["search", "words", "--project", "SECRET-project"]).is_err());
    }
}

#[test]
fn the_project_is_chosen_before_the_limit() {
    let m = Mem::new();
    for (id, project) in [("a1", "/w/quiet"), ("a2", "/w/quiet")] {
        m.add(Row { session: id, ..row(id, project, "shared word") });
    }
    for i in 0..30 {
        let id = format!("z{i:02}");
        m.add(row(&id, "/w/busy", "shared word"));
    }
    let out = command(&m, &["search", "shared", "--project", "quiet", "--limit", "2"]).unwrap();
    assert!(out.contains("m:a1") && out.contains("m:a2") && !out.contains("m:z"), "{out}");
    assert_eq!(out.lines().count(), 2, "{out}");
    assert_eq!(command(&m, &["search", "shared", "--limit", "3"]).unwrap().lines().count(), 3);
    assert!(command(&m, &["search", "shared", "--project", "nowhere"]).unwrap_err().contains("nowhere"));
}

#[test]
fn long_text_is_cut_between_characters_and_says_how_much() {
    let m = Mem::new();
    m.add(row("a", "/w/app", "héllo — 日本語 wörld"));
    let out = command(&m, &["read", "m:a", "--max-chars", "9"]).unwrap();
    assert!(out.contains("héllo — 日\n[8 more characters"), "{out}");
    let json: serde_json::Value = serde_json::from_str(&command(&m, &["read", "m:a", "--max-chars", "9", "--json"]).unwrap()).unwrap();
    assert_eq!((json["text"].as_str(), json["cut"].as_u64()), (Some("héllo — 日"), Some(8)));
    assert!(!command(&m, &["read", "m:a"]).unwrap().contains("more characters"));
}

#[test]
fn an_unknown_id_and_a_missing_memory_are_plain_errors() {
    let m = Mem::new();
    m.add(row("a", "/w/app", "text"));
    for id in ["m:zz", "nonsense", "c:app:code:1"] {
        assert!(command(&m, &["read", id]).is_err(), "{id}");
    }
    let gone = m.db.with_file_name("gone.db");
    let request = cli::parse(&words("projects")).unwrap();
    assert!(cli::run(&request, &gone, HOME).unwrap_err().contains(gone.to_str().unwrap()));
    assert!(!gone.exists());
}

#[test]
fn control_characters_never_reach_the_terminal() {
    let m = Mem::new();
    let nasty = "title \u{1b}]0;owned\u{7} here\r\nsecond\u{9b}31m line\u{202e}\n\tindented";
    for id in ["a", "b"] {
        m.add(row(id, "/w/app", nasty));
        m.names(id, "bad\u{1b}name.rs", "file");
    }
    for args in [&["projects"][..], &["search", "title"], &["read", "m:a"], &["read", "s:s1"], &["read", "p:app"]] {
        let out = command(&m, args).unwrap();
        assert!(out.chars().all(|c| c == '\n' || c == '\t' || !(c.is_control() || c == '\u{202e}')), "{args:?} {out:?}");
        let json = command(&m, &[args, &["--json"]].concat()).unwrap();
        assert!(json.chars().all(|c| c == '\n' || !c.is_control()), "{args:?} {json:?}");
        serde_json::from_str::<serde_json::Value>(&json).unwrap();
    }
    assert!(command(&m, &["read", "m:a"]).unwrap().contains("\n\tindented"));
}
