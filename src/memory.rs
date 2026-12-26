//! Reads the memory. Everything that decides what may be seen is here.
use crate::projects;
use crate::sky::Kind;
use rusqlite::types::ValueRef;
use rusqlite::{Connection, OpenFlags, Row};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The one filter for every path that reaches the page. `o` is the observation.
/// The tags are looked at both as text and as JSON, where a letter may be written as an
/// escape; tags that cannot be read hide the row.
pub const VISIBLE: &str = "o.archived_at is null \
    and (o.expires_at is null or julianday(o.expires_at) > julianday('now')) \
    and lower(o.privacy_tags_json) not like '%\"private\"%' \
    and lower(o.privacy_tags_json) not like '%\"sensitive\"%' \
    and not exists (select 1 from json_each(case when json_valid(o.privacy_tags_json) then o.privacy_tags_json \
        else '[\"private\"]' end) t where lower(trim(t.value, char(9,10,11,12,13,32,160,8203,65279))) in ('private', 'sensitive'))";

/// Prompts that tools send to themselves. Looked for near the start only, so a memory
/// that merely talks about them stays.
const SELF_PROMPTS: [&str; 5] = [
    "## Memory Writing Agent",
    "You are a Memory Writing Agent",
    "hyperpersonalized suggestions",
    "Consolidate the supplied rollout summaries",
    "upholding safety and compliance standards",
];

pub fn is_routine(role: &str, tags: &str, text: &str) -> bool {
    let text = text.trim();
    let head: String = text.chars().take(400).collect();
    matches!(role, "session_start" | "session_end")
        || tags.contains("\"session_start\"")
        || tags.contains("\"session_end\"")
        || matches!(text, "" | "agent turn completed" | "No response requested.")
        || SELF_PROMPTS.iter().any(|p| head.contains(p))
}

const PREAMBLES: [&str; 4] = ["# chrome tabs", "# files mentioned", "# in app browser", "# agents.md instructions"];
const BARE_HEADINGS: [&str; 10] = [
    "overview", "summary", "status", "context", "instructions", "result", "goal", "task", "request", "my request for codex",
];
pub const LABEL_LENGTH: usize = 80;

/// The first line that says something.
pub fn label(text: &str) -> String {
    let mut block: Option<String> = None;
    let (mut preamble, mut fence) = (false, false);
    for line in text.lines().take(400) {
        let mut line = line.trim();
        if let Some(close) = &block {
            match line.find(close.as_str()) {
                Some(at) => line = line[at + close.len()..].trim(),
                None => continue,
            }
            block = None;
        }
        while let Some((name, after)) = opening_tag(line) {
            let close = format!("</{name}>");
            if let Some(at) = after.find(&close) {
                line = after[at + close.len()..].trim();
            } else if text.contains(&close) {
                block = Some(close);
                line = "";
            } else {
                line = after.trim();
            }
        }
        if line.starts_with("```") {
            fence = !fence;
            continue;
        }
        let lower = line.to_lowercase();
        if PREAMBLES.iter().any(|p| lower.trim_start_matches('#').trim_start().starts_with(&p[2..]) && line.starts_with('#')) {
            preamble = true;
            continue;
        }
        if preamble {
            if line.is_empty() || line.starts_with("- ") || line.starts_with("* ") {
                continue;
            }
            preamble = false;
        }
        if fence {
            continue;
        }
        let plain = plain(line);
        let bare = plain.trim_end_matches(':').to_lowercase();
        if plain.chars().any(char::is_alphanumeric) && !BARE_HEADINGS.contains(&bare.as_str()) {
            return cut(&plain, LABEL_LENGTH);
        }
    }
    // Nothing outside the tags and fences: take what is inside them.
    let mut inside = false;
    let stripped: String = text
        .chars()
        .take(2000)
        .filter(|&c| {
            if c == '<' {
                inside = true;
            }
            let keep = !inside;
            if c == '>' {
                inside = false;
            }
            keep
        })
        .collect();
    stripped
        .lines()
        .map(plain)
        .find(|l| l.chars().any(char::is_alphanumeric))
        .map(|l| cut(&l, LABEL_LENGTH))
        .unwrap_or_default()
}

fn opening_tag(line: &str) -> Option<(&str, &str)> {
    let rest = line.strip_prefix('<')?;
    if !rest.starts_with(|c: char| c.is_ascii_alphabetic()) {
        return None;
    }
    let end = rest.find('>')?;
    let name = rest[..end].split_whitespace().next()?;
    let plain = name.trim_end_matches('/').chars().all(|c| c.is_ascii_alphanumeric() || "_-".contains(c));
    plain.then(|| (name.trim_end_matches('/'), &rest[end + 1..]))
}

/// Without markdown signs.
fn plain(line: &str) -> String {
    let mut s = line.trim().trim_start_matches(['#', '>', ' ']);
    for bullet in ["- [ ] ", "- [x] ", "- ", "* ", "• "] {
        s = s.strip_prefix(bullet).unwrap_or(s);
    }
    let digits = s.len() - s.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    if digits > 0 && digits < 3 {
        s = s[digits..].strip_prefix(". ").unwrap_or(s);
    }
    let mut out = String::new();
    let mut rest = s;
    // [words](address) keeps the words.
    while let Some(open) = rest.find('[') {
        let Some(mid) = rest[open..].find("](").map(|i| open + i) else { break };
        let Some(end) = rest[mid..].find(')').map(|i| mid + i) else { break };
        out.push_str(&rest[..open]);
        out.push_str(&rest[open + 1..mid]);
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    out.replace("**", "").replace("__ ", " ").replace('`', "").split_whitespace().collect::<Vec<_>>().join(" ")
}

/// At most `most` characters, never inside one.
pub fn cut(text: &str, most: usize) -> String {
    match text.char_indices().nth(most) {
        Some((at, _)) => format!("{}…", text[..at].trim_end()),
        None => text.to_string(),
    }
}

/// A column as text, whatever is in it.
pub fn text(row: &Row, column: usize) -> String {
    match row.get_ref(column) {
        Ok(ValueRef::Text(t)) => String::from_utf8_lossy(t).into_owned(),
        Ok(ValueRef::Integer(n)) => n.to_string(),
        _ => String::new(),
    }
}

/// The note a `session_end` row carries.
pub fn session_note(content: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(content).ok()?;
    let note = value.get("summary")?.as_str()?.trim();
    (!note.is_empty()).then(|| note.to_string())
}

pub struct Memory {
    pub id: String,
    pub project: String,
    pub session: String,
    pub kind: Kind,
    pub label: String,
    pub at: String,
    pub prompt: bool,
}

#[derive(Default)]
pub struct Project {
    pub last: String,
    pub folders: BTreeSet<PathBuf>,
}

pub struct Topic {
    pub kind: String,
    pub name: String,
    pub memories: Vec<u32>,
}

pub struct Task {
    pub id: String,
    pub project: String,
    pub title: String,
    pub status: String,
}

#[derive(Default)]
pub struct Snapshot {
    pub memories: Vec<Memory>,
    pub projects: BTreeMap<String, Project>,
    pub notes: HashMap<String, String>,
    pub topics: Vec<Topic>,
    /// Positions in `memories`.
    pub links: Vec<(u32, u32)>,
    pub tasks: Vec<Task>,
    /// (first, then)
    pub needs: Vec<(String, String)>,
}

/// Plain English words that harness-mem took for names of things.
const STOP: [&str; 48] = [
    "a", "actionable", "actually", "all", "already", "also", "alone", "an", "and", "any", "are", "as", "at", "be", "both",
    "but", "by", "can", "dump", "for", "from", "has", "have", "if", "in", "instead", "is", "it", "list", "must", "no",
    "not", "now", "of", "on", "or", "points", "should", "so", "that", "the", "then", "this", "to", "was", "when", "with",
    "you",
];

fn is_topic(kind: &str, name: &str) -> bool {
    let lower = name.to_lowercase();
    !(name.trim().is_empty()
        || STOP.contains(&lower.as_str())
        || (kind == "symbol" && name.chars().all(|c| c.is_ascii_lowercase()))
        || ["localhost", "127.0.0.1", "0.0.0.0"].iter().any(|h| lower.contains(h)))
}

struct RawLink {
    from: String,
    to: String,
    rank: u8,
}

/// The links are many and rarely change in place, so they are kept between reads.
#[derive(Default)]
struct Links {
    stamp: Option<(i64, i64, i64)>,
    raw: Vec<RawLink>,
}

pub struct Reader {
    conn: Connection,
    home: String,
    seen: i64,
    links: Links,
}

pub fn open(path: &Path) -> rusqlite::Result<Connection> {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let conn = Connection::open_with_flags(path, flags)?;
    conn.busy_timeout(Duration::from_secs(1))?;
    conn.pragma_update(None, "query_only", true)?;
    Ok(conn)
}

/// A table that an older memory does not have is simply empty.
fn optional<T: Default>(result: rusqlite::Result<T>) -> rusqlite::Result<T> {
    match result {
        Err(e) if e.to_string().contains("no such table") => Ok(T::default()),
        other => other,
    }
}

fn data_version(conn: &Connection) -> rusqlite::Result<i64> {
    conn.query_row("pragma data_version", [], |r| r.get(0))
}

impl Reader {
    pub fn open(path: &Path, home: &str) -> rusqlite::Result<Reader> {
        let conn = open(path)?;
        Ok(Reader { conn, home: home.into(), seen: 0, links: Links::default() })
    }

    #[cfg(test)]
    pub fn connection(&self) -> &Connection {
        &self.conn
    }

    /// Has another connection written since the last read?
    pub fn changed(&self) -> rusqlite::Result<bool> {
        Ok(data_version(&self.conn)? != self.seen)
    }

    pub fn read(&mut self) -> rusqlite::Result<Snapshot> {
        // Taken first: a write that lands during the read is seen next time.
        let version = data_version(&self.conn)?;
        let tx = self.conn.unchecked_transaction()?;
        let mut snap = Snapshot::default();
        let mut names: HashMap<String, String> = HashMap::new();
        let mut index: HashMap<String, u32> = HashMap::new();
        let mut redacted: HashMap<u32, String> = HashMap::new();
        let mut found: Vec<(Memory, Option<String>)> = Vec::new();
        {
            // The title only tells what a row is; its words are never shown.
            let mut query = tx.prepare(&format!(
                "select o.id, o.project, o.session_id, o.observation_type,
                   case when o.title in ('session_start','session_end') then o.title else '' end,
                   o.tags_json, o.privacy_tags_json <> '[]',
                   case when o.title = 'session_end' or o.privacy_tags_json <> '[]' then o.content_redacted
                        else substr(o.content_redacted, 1, 2000) end,
                   coalesce(o.observed_at, o.created_at)
                 from mem_observations o where {VISIBLE}"
            ))?;
            let mut rows = query.query([])?;
            while let Some(row) = rows.next()? {
                let raw = text(row, 1);
                let project = names.entry(raw.clone()).or_insert_with(|| projects::name(&raw, &self.home)).clone();
                let at = text(row, 8);
                let entry = snap.projects.entry(project.clone()).or_default();
                if at > entry.last {
                    entry.last.clone_from(&at);
                }
                if let Some(folder) = projects::folder(&raw) {
                    entry.folders.insert(folder);
                }
                let (role, tags, body) = (text(row, 4), text(row, 5), text(row, 7));
                let session = text(row, 2);
                if role == "session_end" {
                    if let Some(note) = session_note(&body) {
                        snap.notes.insert(session.clone(), note);
                    }
                }
                if is_routine(&role, &tags, &body) {
                    continue;
                }
                let kind = Kind::memory(&text(row, 3));
                let mut label = label(&body);
                if label.is_empty() {
                    label = kind.word().into();
                }
                let prompt = tags.contains("\"user_prompt\"");
                let memory = Memory { id: text(row, 0), project, session, kind, label, at, prompt };
                found.push((memory, row.get::<_, bool>(6).unwrap_or(true).then_some(body)));
            }
        }
        // Sorted here: SQLite would copy every text through a temporary file to do it.
        found.sort_by(|a, b| (&a.0.at, &a.0.id).cmp(&(&b.0.at, &b.0.id)));
        for (n, (memory, body)) in found.into_iter().enumerate() {
            index.insert(memory.id.clone(), n as u32);
            if let Some(body) = body {
                redacted.insert(n as u32, body);
            }
            snap.memories.push(memory);
        }
        snap.topics = optional(topics(&tx, &index, &redacted))?;
        optional(self.links.read(&tx))?;
        snap.links = chosen_links(&self.links.raw, &index, &snap.memories);
        optional(tasks(&tx, &mut snap, &self.home))?;
        drop(tx);
        self.seen = version;
        Ok(snap)
    }
}

impl Links {
    fn read(&mut self, conn: &Connection) -> rusqlite::Result<()> {
        let now = conn.query_row("select coalesce(max(id),0), count(*), count(invalidated_at) from mem_links", [], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })?;
        if self.stamp == Some(now) {
            return Ok(());
        }
        const ORDER: [&str; 7] = ["causes", "extends", "part_of", "contradicts", "derives", "updates", "follows"];
        let mut query = conn.prepare(
            "select from_observation_id, to_observation_id, relation from mem_links
             where invalidated_at is null and relation <> 'shared_entity'",
        )?;
        let mut rows = query.query([])?;
        self.raw.clear();
        while let Some(row) = rows.next()? {
            let relation = text(row, 2);
            if let Some(rank) = ORDER.iter().position(|r| *r == relation) {
                self.raw.push(RawLink { from: text(row, 0), to: text(row, 1), rank: rank as u8 });
            }
        }
        self.stamp = Some(now);
        Ok(())
    }
}

/// At most two going out of each memory, the most telling first.
fn chosen_links(raw: &[RawLink], index: &HashMap<String, u32>, memories: &[Memory]) -> Vec<(u32, u32)> {
    let updates = 5;
    let mut shown: Vec<(u32, u8, u32)> = raw
        .iter()
        .filter_map(|l| {
            let (a, b) = (*index.get(&l.from)?, *index.get(&l.to)?);
            let same = memories[a as usize].session == memories[b as usize].session;
            (a != b && !(l.rank == updates && same)).then_some((a, l.rank, b))
        })
        .collect();
    shown.sort_unstable();
    let mut out = Vec::new();
    let mut pairs = HashSet::new();
    let (mut last, mut taken) = (u32::MAX, 0);
    for (a, _, b) in shown {
        if a != last {
            (last, taken) = (a, 0);
        }
        if taken < 2 && pairs.insert((a.min(b), a.max(b))) {
            out.push((a, b));
            taken += 1;
        }
    }
    out
}

fn topics(conn: &Connection, index: &HashMap<String, u32>, redacted: &HashMap<u32, String>) -> rusqlite::Result<Vec<Topic>> {
    let mut query = conn.prepare(
        "select x.observation_id, e.entity_type, e.name from mem_observation_entities x
         join mem_entities e on e.id = x.entity_id where e.entity_type in ('file','package','symbol','url')",
    )?;
    let mut rows = query.query([])?;
    let mut found: BTreeMap<(String, String), Vec<u32>> = BTreeMap::new();
    while let Some(row) = rows.next()? {
        let Some(&memory) = row.get_ref(0)?.as_str().ok().and_then(|id| index.get(id)) else { continue };
        let (kind, name) = (text(row, 1), text(row, 2));
        // A name taken from a redacted row may be the very thing that was redacted.
        let hidden = redacted.get(&memory).is_some_and(|body| !body.contains(&name));
        if !hidden && is_topic(&kind, &name) {
            found.entry((kind, name)).or_default().push(memory);
        }
    }
    Ok(found
        .into_iter()
        .filter_map(|((kind, name), mut memories)| {
            memories.sort_unstable();
            memories.dedup();
            (memories.len() >= 2).then_some(Topic { kind, name, memories })
        })
        .collect())
}

fn tasks(conn: &Connection, snap: &mut Snapshot, home: &str) -> rusqlite::Result<()> {
    let mut query = conn.prepare("select work_id, project, title, status from mem_work_items order by work_id")?;
    let mut rows = query.query([])?;
    while let Some(row) = rows.next()? {
        let raw = text(row, 1);
        let project = projects::name(&raw, home);
        snap.projects.entry(project.clone()).or_default();
        snap.tasks.push(Task { id: text(row, 0), project, title: cut(&text(row, 2), LABEL_LENGTH), status: text(row, 3) });
    }
    let mut query = conn.prepare("select from_work_id, to_work_id from mem_work_dependencies order by 1, 2")?;
    let mut rows = query.query([])?;
    while let Some(row) = rows.next()? {
        snap.needs.push((text(row, 0), text(row, 1)));
    }
    Ok(())
}
