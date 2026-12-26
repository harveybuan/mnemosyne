//! The stars and the lines between them.
use crate::codemaps::Map;
use crate::memory::{cut, Snapshot, LABEL_LENGTH};
use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum Kind {
    Project,
    Session,
    #[default]
    Memory,
    Decision,
    Lesson,
    Pattern,
    Preference,
    Action,
    Summary,
    Topic,
    Group,
    Part,
    TaskOpen,
    TaskWork,
    TaskWait,
    TaskDone,
}

impl Kind {
    pub fn memory(observation_type: &str) -> Kind {
        match observation_type {
            "decision" => Kind::Decision,
            "lesson" => Kind::Lesson,
            "pattern" => Kind::Pattern,
            "preference" => Kind::Preference,
            "action" => Kind::Action,
            "summary" => Kind::Summary,
            _ => Kind::Memory,
        }
    }

    pub fn is_memory(self) -> bool {
        (Kind::Memory..=Kind::Summary).contains(&self)
    }

    pub fn word(self) -> &'static str {
        word_of(self as u8)
    }
}

/// What the kind with this number is called.
pub fn word_of(kind: u8) -> &'static str {
    const WORDS: [&str; 16] = [
        "Project", "Session", "Memory", "Decision", "Lesson", "Pattern", "Preference", "Action", "Summary", "Topic",
        "Code group", "Code", "Open task", "Task in work", "Waiting task", "Done task",
    ];
    WORDS.get(usize::from(kind)).copied().unwrap_or_default()
}

/// No group to belong to.
pub const NONE: u32 = u32::MAX;
const GROUPS_PER_MAP: usize = 24;

#[derive(Clone, Default)]
pub struct Node {
    pub id: String,
    pub label: String,
    pub kind: Kind,
    pub weight: f32,
    /// The star this one gathers around: its project, or the heart of its code group.
    pub home: u32,
    pub at: String,
}

#[derive(Clone, Default)]
pub struct Graph {
    pub nodes: Vec<Node>,
    pub links: Vec<(u32, u32)>,
}

impl Graph {
    pub fn push(&mut self, id: String, kind: Kind, weight: f32, home: u32) -> u32 {
        self.nodes.push(Node { label: id.clone(), id, kind, weight, home, at: String::new() });
        self.nodes.len() as u32 - 1
    }

    fn star(&mut self, id: String, label: String, kind: Kind, weight: f32, home: u32) -> u32 {
        let at = self.push(id, kind, weight, home);
        self.nodes[at as usize].label = label;
        at
    }

    pub fn find(&self, id: &str) -> Option<u32> {
        self.nodes.iter().position(|n| n.id == id).map(|i| i as u32)
    }

    /// Equal for two graphs that would look the same.
    pub fn signature(&self) -> u64 {
        let mut h = DefaultHasher::new();
        for n in &self.nodes {
            (&n.id, &n.label, n.kind, n.weight.to_bits(), n.home, &n.at).hash(&mut h);
        }
        self.links.hash(&mut h);
        h.finish()
    }
}

pub fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

pub fn build(snap: &Snapshot, maps: &[Arc<Map>]) -> Graph {
    let mut g = Graph::default();
    let mut projects: HashMap<&str, u32> = HashMap::new();
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for m in &snap.memories {
        *counts.entry(&m.project).or_default() += 1;
    }
    for (name, p) in &snap.projects {
        let at = g.nodes.len() as u32;
        let count = counts.get(name.as_str()).copied().unwrap_or(0);
        g.star(format!("p:{name}"), name.clone(), Kind::Project, count as f32, at);
        g.nodes[at as usize].at.clone_from(&p.last);
        projects.insert(name, at);
    }

    let mut tasks = HashMap::new();
    for t in &snap.tasks {
        let kind = match t.status.as_str() {
            "in_progress" => Kind::TaskWork,
            "blocked" => Kind::TaskWait,
            "closed" => Kind::TaskDone,
            _ => Kind::TaskOpen,
        };
        let Some(&project) = projects.get(t.project.as_str()) else { continue };
        let at = g.star(format!("w:{}", t.id), t.title.clone(), kind, 3.0, project);
        tasks.insert(t.id.as_str(), at);
        g.links.push((project, at));
    }
    for (first, then) in &snap.needs {
        if let (Some(&a), Some(&b)) = (tasks.get(first.as_str()), tasks.get(then.as_str())) {
            g.links.push((a, b));
        }
    }

    let mut sessions: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (i, m) in snap.memories.iter().enumerate() {
        sessions.entry(&m.session).or_default().push(i);
    }
    // Where each memory hangs: its session when that has two or more, else its project.
    let mut anchors: Vec<u32> = snap.memories.iter().map(|m| projects[m.project.as_str()]).collect();
    for (session, members) in &sessions {
        if members.len() < 2 || session.is_empty() {
            continue;
        }
        let first = members.iter().find(|&&i| snap.memories[i].prompt).unwrap_or(&members[0]);
        let m = &snap.memories[*first];
        let project = projects[m.project.as_str()];
        let at = g.star(format!("s:{session}"), m.label.clone(), Kind::Session, members.len() as f32, project);
        g.nodes[at as usize].at.clone_from(&snap.memories[members[members.len() - 1]].at);
        g.links.push((project, at));
        for &i in members {
            anchors[i] = at;
        }
    }

    let start = g.nodes.len() as u32;
    for (i, m) in snap.memories.iter().enumerate() {
        let project = projects[m.project.as_str()];
        let at = g.star(format!("m:{}", m.id), m.label.clone(), m.kind, 1.0, project);
        g.nodes[at as usize].at.clone_from(&m.at);
        g.links.push((anchors[i], at));
    }
    g.links.extend(snap.links.iter().map(|&(a, b)| (start + a, start + b)));

    let mut files: Vec<(u32, &str, Vec<u32>)> = Vec::new();
    for t in &snap.topics {
        let mut homes: BTreeMap<u32, usize> = BTreeMap::new();
        for &m in &t.memories {
            *homes.entry(g.nodes[(start + m) as usize].home).or_default() += 1;
        }
        let home = homes.iter().max_by_key(|(&p, &n)| (n, NONE - p)).map_or(NONE, |(&p, _)| p);
        let shown = t.name.trim_start_matches("https://").trim_start_matches("http://");
        let at = g.star(
            format!("t:{}:{}", t.kind, t.name),
            cut(shown, LABEL_LENGTH),
            Kind::Topic,
            t.memories.len() as f32,
            home,
        );
        g.links.extend(t.memories.iter().map(|&m| (start + m, at)));
        if t.kind == "file" {
            files.push((at, file_name(&t.name), homes.into_keys().collect()));
        }
    }

    add_code(&mut g, maps, &projects, &files);
    g
}

/// The largest groups of each code map, joined to their project and to files the memory names.
fn add_code(g: &mut Graph, maps: &[Arc<Map>], projects: &HashMap<&str, u32>, files: &[(u32, &str, Vec<u32>)]) {
    // (project, file name) to the group stars that hold such a file.
    let mut holding: HashMap<(u32, &str), Vec<u32>> = HashMap::new();
    for map in maps {
        let Some(&project) = projects.get(map.project.as_str()) else { continue };
        let mut shown = vec![NONE; map.groups.len()];
        for (i, group) in map.groups.iter().take(GROUPS_PER_MAP).enumerate() {
            let id = format!("c:{}:{}:{}", map.project, map.name, group.key);
            let at = g.star(id, group.label.clone(), Kind::Group, group.parts.len() as f32, project);
            shown[i] = at;
            g.links.push((project, at));
            let names: HashSet<&str> = group.parts.iter().map(|&p| file_name(&map.parts[p as usize].file)).collect();
            for name in names {
                holding.entry((project, name)).or_default().push(at);
            }
        }
        let mut between: Vec<BTreeMap<u32, usize>> = vec![BTreeMap::new(); map.groups.len()];
        for &(a, b) in &map.edges {
            let (a, b) = (map.parts[a as usize].group, map.parts[b as usize].group);
            if a != b && shown[a as usize] != NONE && shown[b as usize] != NONE {
                *between[a as usize].entry(b).or_default() += 1;
                *between[b as usize].entry(a).or_default() += 1;
            }
        }
        let mut joined = HashSet::new();
        for (a, others) in between.iter().enumerate() {
            let mut best: Vec<(usize, u32)> = others.iter().map(|(&b, &n)| (n, b)).collect();
            best.sort_unstable_by_key(|&(n, b)| (std::cmp::Reverse(n), b));
            for &(_, b) in best.iter().take(3) {
                let pair = (shown[a].min(shown[b as usize]), shown[a].max(shown[b as usize]));
                if joined.insert(pair) {
                    g.links.push(pair);
                }
            }
        }
    }
    for (topic, name, homes) in files {
        for &project in homes {
            if let Some(groups) = holding.get(&(project, *name)).filter(|l| l.len() <= 3) {
                g.links.extend(groups.iter().map(|&at| (*topic, at)));
            }
        }
    }
}
