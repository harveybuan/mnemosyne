//! The reading pane and the search. The filter is applied again here.
use crate::codemaps::Map;
use crate::memory::{cut, session_note, text, VISIBLE};
use crate::sky::{file_name, Graph, Kind, NONE};
use rusqlite::{params_from_iter, Connection};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

const PER_KIND: usize = 40;
const MOST_HITS: usize = 60;
const GONE: &str = "This star is no longer in the memory.";
const UNREADABLE: &str = "The memory cannot be read just now. Try again in a moment.";

#[derive(Serialize)]
pub struct Item {
    pub id: String,
    pub label: String,
    pub kind: u8,
}

#[derive(Serialize)]
pub struct Detail {
    pub id: String,
    pub title: String,
    pub kind: u8,
    pub project: String,
    pub when: String,
    pub text: String,
    pub connected: Vec<Item>,
    /// How many of each kind were left out of the list.
    pub more: HashMap<u8, usize>,
}

#[derive(Serialize)]
pub struct Hit {
    pub id: String,
    pub label: String,
    pub kind: u8,
    pub project: String,
    pub when: String,
    pub snippet: String,
}

fn project_of(g: &Graph, i: usize) -> String {
    let mut at = i;
    for _ in 0..3 {
        let n = &g.nodes[at];
        if n.kind == Kind::Project {
            return n.label.clone();
        }
        if n.home == NONE || n.home as usize == at {
            break;
        }
        at = n.home as usize;
    }
    String::new()
}

/// Which of these memory ids may still be seen.
fn visible<'a>(conn: &Connection, ids: &[&'a str]) -> rusqlite::Result<HashSet<String>> {
    let mut out = HashSet::new();
    for chunk in ids.chunks(400) {
        let marks = vec!["?"; chunk.len()].join(",");
        let mut query = conn.prepare(&format!("select o.id from mem_observations o where o.id in ({marks}) and {VISIBLE}"))?;
        let mut rows = query.query(params_from_iter(chunk))?;
        while let Some(row) = rows.next()? {
            out.insert(text(row, 0));
        }
    }
    Ok(out)
}

fn body(conn: &Connection, id: &str) -> rusqlite::Result<Option<String>> {
    let mut query = conn.prepare(&format!("select o.content_redacted from mem_observations o where o.id = ?1 and {VISIBLE}"))?;
    let mut rows = query.query([id])?;
    Ok(rows.next()?.map(|r| text(r, 0)))
}

fn note(conn: &Connection, session: &str) -> rusqlite::Result<String> {
    let mut query = conn.prepare(&format!(
        "select o.content_redacted from mem_observations o
         where o.session_id = ?1 and o.title = 'session_end' and {VISIBLE} order by o.created_at desc"
    ))?;
    let mut rows = query.query([session])?;
    while let Some(row) = rows.next()? {
        if let Some(note) = session_note(&text(row, 0)) {
            return Ok(note);
        }
    }
    Ok(String::new())
}

fn part_text(maps: &[Arc<Map>], id: &str) -> Option<String> {
    for map in maps {
        let prefix = format!("x:{}:{}:", map.project, map.name);
        if let Some(part) = id.strip_prefix(&prefix).and_then(|own| map.parts.iter().find(|p| p.id == own)) {
            return Some(format!("{}\n\n{}", part.file, part.at).trim().to_string());
        }
        let prefix = format!("c:{}:{}:", map.project, map.name);
        if let Some(group) = id.strip_prefix(&prefix).and_then(|key| map.groups.iter().find(|g| g.key == key)) {
            let list: Vec<String> = group
                .parts
                .iter()
                .take(30)
                .map(|&p| {
                    let part = &map.parts[p as usize];
                    format!("- {} `{}`", part.label, file_name(&part.file))
                })
                .collect();
            return Some(format!("{} parts in the {} map. The best connected:\n\n{}", group.parts.len(), map.name, list.join("\n")));
        }
    }
    None
}

pub fn detail(conn: &Connection, g: &Graph, maps: &[Arc<Map>], id: &str) -> Result<Detail, String> {
    let at = g.find(id).ok_or(GONE)? as usize;
    let node = &g.nodes[at];
    let db = |_: rusqlite::Error| UNREADABLE.to_string();
    let own = id.split_once(':').map_or("", |(_, rest)| rest);
    let content = match node.kind {
        k if k.is_memory() => body(conn, own).map_err(db)?.ok_or(GONE)?,
        Kind::Session => note(conn, own).map_err(db)?,
        Kind::TaskOpen | Kind::TaskWork | Kind::TaskWait | Kind::TaskDone => conn
            .query_row("select description from mem_work_items where work_id = ?1", [own], |r| Ok(text(r, 0)))
            .unwrap_or_default(),
        Kind::Group | Kind::Part => part_text(maps, id).unwrap_or_default(),
        _ => String::new(),
    };
    let mut near: Vec<usize> = g
        .links
        .iter()
        .filter_map(|&(a, b)| match (a as usize == at, b as usize == at) {
            (true, _) => Some(b as usize),
            (_, true) => Some(a as usize),
            _ => None,
        })
        .collect();
    near.sort_unstable();
    near.dedup();
    let memories: Vec<&str> = near.iter().filter(|&&i| g.nodes[i].kind.is_memory()).map(|&i| &g.nodes[i].id[2..]).collect();
    let seen = visible(conn, &memories).map_err(db)?;
    near.retain(|&i| !g.nodes[i].kind.is_memory() || seen.contains(&g.nodes[i].id[2..]));
    // Newest and heaviest first.
    near.sort_by(|&a, &b| {
        let (a, b) = (&g.nodes[a], &g.nodes[b]);
        a.kind.cmp(&b.kind).then_with(|| b.at.cmp(&a.at)).then_with(|| b.weight.total_cmp(&a.weight))
    });
    let mut taken: HashMap<u8, usize> = HashMap::new();
    let mut more = HashMap::new();
    let mut connected = Vec::new();
    for i in near {
        let n = &g.nodes[i];
        let count = taken.entry(n.kind as u8).or_default();
        if *count < PER_KIND {
            *count += 1;
            connected.push(Item { id: n.id.clone(), label: n.label.clone(), kind: n.kind as u8 });
        } else {
            *more.entry(n.kind as u8).or_default() += 1;
        }
    }
    let project = project_of(g, at);
    Ok(Detail {
        id: node.id.clone(),
        title: node.label.clone(),
        kind: node.kind as u8,
        project,
        when: node.at.clone(),
        text: content,
        connected,
        more,
    })
}

/// The words around the first match, cut on character borders.
fn snippet(body: &str, needle: &str) -> String {
    let flat: String = body.split_whitespace().collect::<Vec<_>>().join(" ");
    let chars: Vec<char> = flat.chars().collect();
    let low: Vec<char> = chars.iter().map(|c| c.to_ascii_lowercase()).collect();
    let want: Vec<char> = needle.chars().map(|c| c.to_ascii_lowercase()).collect();
    let found = low.windows(want.len().max(1)).position(|w| w == want.as_slice()).unwrap_or(0);
    let from = found.saturating_sub(40);
    let part: String = chars[from..].iter().take(120).collect();
    format!("{}{}", if from > 0 { "…" } else { "" }, cut(&part, 119))
}

pub fn search(conn: &Connection, g: &Graph, query: &str) -> Result<Vec<Hit>, String> {
    search_in(conn, g, query, None, MOST_HITS)
}

/// At most `limit` hits, of one project if one is named.
pub fn search_in(conn: &Connection, g: &Graph, query: &str, project: Option<&str>, limit: usize) -> Result<Vec<Hit>, String> {
    let query = query.trim();
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let lower = query.to_lowercase();
    let hit = |i: usize, snippet: String| {
        let n = &g.nodes[i];
        let (id, label, when) = (n.id.clone(), n.label.clone(), n.at.clone());
        Hit { id, label, kind: n.kind as u8, project: project_of(g, i), when, snippet }
    };
    let within = |i: usize| project.is_none_or(|p| project_of(g, i) == p);
    // Names first: projects, sessions, topics, code and tasks.
    let mut named: Vec<usize> = (0..g.nodes.len())
        .filter(|&i| !g.nodes[i].kind.is_memory() && g.nodes[i].label.to_lowercase().contains(&lower) && within(i))
        .collect();
    named.sort_by(|&a, &b| {
        let (a, b) = (&g.nodes[a], &g.nodes[b]);
        a.kind.cmp(&b.kind).then_with(|| b.weight.total_cmp(&a.weight))
    });
    let mut per_kind: HashMap<Kind, usize> = HashMap::new();
    named.retain(|&i| {
        let n = per_kind.entry(g.nodes[i].kind).or_default();
        *n += 1;
        *n <= 6
    });
    named.truncate(MOST_HITS / 2);

    let stars: HashMap<&str, usize> = g
        .nodes
        .iter()
        .enumerate()
        .filter(|&(i, n)| n.kind.is_memory() && within(i))
        .map(|(i, n)| (&n.id[2..], i))
        .collect();
    let escaped = query.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_");
    let db = |_: rusqlite::Error| UNREADABLE.to_string();
    let mut statement = conn
        .prepare(&format!(
            "select o.id, o.content_redacted from mem_observations o
             where o.content_redacted like ?1 escape '\\' and {VISIBLE} order by coalesce(o.observed_at, o.created_at) desc"
        ))
        .map_err(db)?;
    let mut rows = statement.query([format!("%{escaped}%")]).map_err(db)?;
    let mut memories = Vec::new();
    while memories.len() < limit {
        let Some(row) = rows.next().map_err(db)? else { break };
        if let Some(&i) = stars.get(text(row, 0).as_str()) {
            memories.push(hit(i, snippet(&text(row, 1), query)));
        }
    }
    // Names have half the room, and more only when the memories leave it free.
    named.truncate(limit.saturating_sub(memories.len()).max(limit.div_ceil(2)));
    memories.truncate(limit - named.len());
    let mut hits: Vec<Hit> = named.into_iter().map(|i| hit(i, String::new())).collect();
    hits.append(&mut memories);
    Ok(hits)
}
