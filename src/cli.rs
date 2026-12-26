//! The commands for agents and terminals: the same memory, filter and search as the window,
//! printed briefly. Code maps are not read here.
use crate::memory::{self, Reader};
use crate::reading;
use crate::sky::{self, Graph, Kind};
use serde_json::{json, Value};
use std::io::Write;
use std::path::Path;

const FOUND: usize = 20;
const MOST_FOUND: usize = 60;
const CHARS: usize = 8000;

const HELP: &str = "Mnemosyne: your AI agents' memory as a living galaxy.

Usage:
  mnemosyne                          open the window
  mnemosyne projects                 projects, the largest first
  mnemosyne search <words…>          find the words, as one phrase: first in names, then in
                                     the texts of memories, newest first
      --project NAME                 only in this project
      --limit N                      at most N entries (default 20, at most 60)
  mnemosyne read <id>                one entry and what it is connected to
      --max-chars N                  at most N characters of its text (default 8000)

  --json                             answer in JSON
  --help, --version

Ids are those of the app: m: memory, s: session, p: project, t: topic, w: task.
The memory is only read, and private, sensitive, archived and expired entries are left out.
Tasks have no such marks in harness-mem, so they are always shown.
Code maps are not read here (they need folder permissions and take a while); see them in the window.

MNEMOSYNE_DB names another memory database (default ~/.harness-mem/harness-mem.db).
In the installed app the program is Mnemosyne.app/Contents/MacOS/mnemosyne.";

#[derive(Debug, PartialEq)]
pub enum Command {
    Help,
    Version,
    Projects,
    Search { words: String, project: Option<String>, limit: usize },
    Read { id: String, max_chars: usize },
}

#[derive(Debug, PartialEq)]
pub struct Request {
    pub command: Command,
    pub json: bool,
}

pub fn parse(args: &[String]) -> Result<Request, String> {
    let (mut json, mut help, mut version) = (false, false, false);
    let (mut project, mut limit, mut max_chars) = (None, None, None);
    let mut plain: Vec<&str> = Vec::new();
    let mut rest = args.iter().map(String::as_str).filter(|a| !a.starts_with("-psn_"));
    while let Some(arg) = rest.next() {
        if arg == "--" {
            plain.extend(rest.by_ref());
            break;
        }
        let (option, joined) = match arg.split_once('=') {
            Some((o, v)) if o.starts_with("--") => (o, Some(v)),
            _ => (arg, None),
        };
        match option {
            "--json" if joined.is_none() => json = true,
            "--help" | "-h" if joined.is_none() => help = true,
            "--version" | "-V" if joined.is_none() => version = true,
            "--project" | "--limit" | "--max-chars" => {
                let value = joined.or_else(|| rest.next()).ok_or_else(|| format!("{option} needs a value"))?;
                if option == "--project" {
                    project = Some(value.to_string());
                    continue;
                }
                let number: usize = value.parse().map_err(|_| format!("{option} needs a number, not {value:?}"))?;
                if option == "--limit" {
                    if number == 0 {
                        return Err("--limit needs at least 1".into());
                    }
                    limit = Some(number.min(MOST_FOUND));
                } else {
                    max_chars = Some(number);
                }
            }
            _ if arg.starts_with('-') && arg.len() > 1 => return Err(format!("unknown option {arg}")),
            _ => plain.push(arg),
        }
    }
    let only = |command| Ok(Request { command, json });
    if help {
        return only(Command::Help);
    }
    if version {
        return only(Command::Version);
    }
    let Some((&name, operands)) = plain.split_first() else { return Err("no command given".into()) };
    let search_only = project.is_some() || limit.is_some();
    let command = match name {
        "projects" if operands.is_empty() && !search_only && max_chars.is_none() => Command::Projects,
        "projects" => return Err("projects takes nothing but --json".into()),
        "search" if max_chars.is_some() => return Err("--max-chars belongs to read".into()),
        "search" => {
            let words = operands.join(" ").trim().to_string();
            if words.is_empty() {
                return Err("search needs words to look for".into());
            }
            Command::Search { words, project, limit: limit.unwrap_or(FOUND) }
        }
        "read" if search_only => return Err("--project and --limit belong to search".into()),
        "read" => match operands {
            [id] => Command::Read { id: (*id).to_string(), max_chars: max_chars.unwrap_or(CHARS) },
            _ => return Err("read takes one id (put quotes around an id with spaces)".into()),
        },
        other => return Err(format!("unknown command {other}")),
    };
    only(command)
}

/// Signs that move a terminal's cursor, rewrite its title or turn text around.
fn harmful(c: char) -> bool {
    c.is_control() || ('\u{202a}'..='\u{202e}').contains(&c) || ('\u{2066}'..='\u{2069}').contains(&c)
}

fn line(text: &str) -> String {
    let safe: String = text.chars().map(|c| if harmful(c) { ' ' } else { c }).collect();
    safe.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn lines(text: &str) -> String {
    text.chars().filter(|&c| c == '\n' || c == '\t' || !harmful(c)).collect()
}

/// The parts of an entry's first line; empty ones are left out.
fn entry(parts: &[&str]) -> String {
    let shown: Vec<String> = parts.iter().map(|p| line(p)).filter(|p| !p.is_empty()).collect();
    shown.join(" · ") + "\n"
}

fn day(at: &str) -> String {
    at.chars().take(10).collect()
}

/// JSON escapes only the first 32 control characters; the others are escaped here.
/// They can only be inside strings.
fn safe_json(value: &Value) -> String {
    let mut out = String::new();
    for c in value.to_string().chars() {
        if harmful(c) {
            out.push_str(&format!("\\u{:04x}", c as u32));
        } else {
            out.push(c);
        }
    }
    out + "\n"
}

/// What the command prints, or the message it fails with.
pub fn run(request: &Request, db: &Path, home: &str) -> Result<String, String> {
    match &request.command {
        Command::Help => return Ok(format!("{HELP}\n")),
        Command::Version => return Ok(format!("mnemosyne {}\n", env!("CARGO_PKG_VERSION"))),
        _ => {}
    }
    if !db.is_file() {
        return Err(format!("No memory database at {}. MNEMOSYNE_DB can name another one.", db.display()));
    }
    let unreadable = |e: rusqlite::Error| format!("The memory at {} cannot be read: {e}", db.display());
    let snapshot = Reader::open(db, home).and_then(|mut r| r.read()).map_err(unreadable)?;
    let graph = sky::build(&snapshot, &[]);
    match &request.command {
        Command::Projects => Ok(projects(&graph, request.json)),
        Command::Search { words, project, limit } => {
            if let Some(name) = project {
                if graph.find(&format!("p:{name}")).is_none() {
                    return Err(format!("No project named {}. `mnemosyne projects` lists them.", line(name)));
                }
            }
            let conn = memory::open(db).map_err(unreadable)?;
            let hits = reading::search_in(&conn, &graph, words, project.as_deref(), *limit)?;
            if request.json {
                let found: Vec<Value> = hits
                    .iter()
                    .map(|h| {
                        json!({"id": h.id, "kind": sky::word_of(h.kind), "project": h.project, "date": day(&h.when),
                               "title": h.label, "snippet": h.snippet})
                    })
                    .collect();
                return Ok(safe_json(&Value::Array(found)));
            }
            if hits.is_empty() {
                return Ok("Nothing found.\n".into());
            }
            Ok(hits
                .iter()
                .map(|h| {
                    let says = if h.snippet.is_empty() { &h.label } else { &h.snippet };
                    // A project's id already says its name.
                    let project = if h.id.starts_with("p:") { "" } else { &h.project };
                    entry(&[&h.id, sky::word_of(h.kind), project, &day(&h.when), says])
                })
                .collect())
        }
        Command::Read { id, max_chars } => {
            if id.starts_with("c:") || id.starts_with("x:") {
                return Err("Code maps are not read on the command line; see them in the window.".into());
            }
            if graph.find(id).is_none() {
                return Err(format!("No entry with the id {}. `mnemosyne search` finds ids.", line(id)));
            }
            let conn = memory::open(db).map_err(unreadable)?;
            let star = reading::detail(&conn, &graph, &[], id)?;
            Ok(read(&graph, &star, *max_chars, request.json))
        }
        Command::Help | Command::Version => Ok(String::new()),
    }
}

fn projects(graph: &Graph, as_json: bool) -> String {
    let mut list: Vec<&sky::Node> = graph.nodes.iter().filter(|n| n.kind == Kind::Project).collect();
    list.sort_by(|a, b| b.weight.total_cmp(&a.weight).then_with(|| a.label.cmp(&b.label)));
    if as_json {
        let all = list.iter().map(|n| json!({"id": n.id, "name": n.label, "memories": n.weight as u64, "last": day(&n.at)}));
        return safe_json(&Value::Array(all.collect()));
    }
    if list.is_empty() {
        return "The memory is empty so far.\n".into();
    }
    list.iter()
        .map(|n| {
            let last = if n.at.is_empty() { String::new() } else { format!("last {}", day(&n.at)) };
            entry(&[&n.id, &format!("{} memories", n.weight as u64), &last])
        })
        .collect()
}

fn read(graph: &Graph, star: &reading::Detail, max_chars: usize, as_json: bool) -> String {
    let (text, cut) = match star.text.char_indices().nth(max_chars) {
        Some((at, _)) => (&star.text[..at], star.text[at..].chars().count()),
        None => (star.text.as_str(), 0),
    };
    if as_json {
        let connected: Vec<Value> = star
            .connected
            .iter()
            .map(|i| json!({"id": i.id, "kind": sky::word_of(i.kind), "title": i.label}))
            .collect();
        let more: serde_json::Map<String, Value> =
            star.more.iter().map(|(&kind, &n)| (sky::word_of(kind).to_string(), n.into())).collect();
        return safe_json(&json!({"id": star.id, "kind": sky::word_of(star.kind), "project": star.project,
            "date": day(&star.when), "title": star.title, "text": text, "cut": cut,
            "connected": connected, "more": more}));
    }
    let kind = sky::word_of(star.kind);
    let project = if star.id.starts_with("p:") { "" } else { &star.project };
    let mut out = entry(&[&star.id, kind, project, &day(&star.when)]);
    // A memory's title is its own first line.
    let memory = graph.find(&star.id).is_some_and(|i| graph.nodes[i as usize].kind.is_memory());
    if !memory || text.is_empty() {
        out += &entry(&[&star.title]);
    }
    if !text.is_empty() {
        out += lines(text).trim_end();
        out.push('\n');
    }
    if cut > 0 {
        out += &format!("[{cut} more characters left out; --max-chars shows more]\n");
    }
    if !star.connected.is_empty() {
        out += "\nConnected:\n";
        for item in &star.connected {
            out += &entry(&[&item.id, sky::word_of(item.kind), &item.label]);
        }
        let mut more: Vec<(&u8, &usize)> = star.more.iter().collect();
        more.sort_unstable();
        for (&kind, &n) in more {
            out += &format!("({n} more of kind {})\n", sky::word_of(kind));
        }
    }
    out
}

/// Runs a command line and gives the exit code.
pub fn main(args: &[String], db: &Path, home: &str) -> i32 {
    let fail = |message: &str, code| {
        // Nobody may be listening; that is no reason to panic.
        let _ = writeln!(std::io::stderr(), "mnemosyne: {}", line(message));
        code
    };
    let request = match parse(args) {
        Ok(request) => request,
        Err(e) => return fail(&format!("{e} (see mnemosyne --help)"), 2),
    };
    let out = match run(&request, db, home) {
        Ok(out) => out,
        Err(e) => return fail(&e, 1),
    };
    let mut stdout = std::io::stdout().lock();
    match stdout.write_all(out.as_bytes()).and_then(|()| stdout.flush()) {
        Ok(()) => 0,
        // `| head` has read enough.
        Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe => 0,
        Err(e) => fail(&format!("could not write: {e}"), 1),
    }
}
