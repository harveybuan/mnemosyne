//! Finds Graphify's code maps, reads them, and keeps the last good one.
use crate::projects;
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

const LARGEST_FILE: u64 = 80_000_000;
/// Graphify may take a file away for a moment while it writes the next.
const GRACE: Duration = Duration::from_secs(60);

#[derive(Clone)]
pub struct Part {
    pub id: String,
    pub label: String,
    /// Position in `groups`.
    pub group: u32,
    pub file: String,
    pub at: String,
}

pub struct Group {
    pub key: String,
    pub label: String,
    /// Best connected first.
    pub parts: Vec<u32>,
}

pub struct Map {
    pub project: String,
    pub name: String,
    pub parts: Vec<Part>,
    pub edges: Vec<(u32, u32)>,
    /// Largest first.
    pub groups: Vec<Group>,
}

#[derive(Deserialize)]
struct RawNode {
    id: Value,
    label: Option<String>,
    community: Option<Value>,
    community_name: Option<String>,
    source_file: Option<String>,
    source_location: Option<Value>,
}

#[derive(Deserialize)]
struct RawLink {
    source: Value,
    target: Value,
}

#[derive(Deserialize)]
struct RawMap {
    nodes: Vec<RawNode>,
    links: Option<Vec<RawLink>>,
    edges: Option<Vec<RawLink>>,
}

fn word(value: &Value) -> String {
    value.as_str().map_or_else(|| value.to_string(), str::to_string)
}

/// None when the file is not a whole map.
pub fn parse(json: &[u8], project: &str, name: &str) -> Option<Map> {
    let raw: RawMap = serde_json::from_slice(json).ok()?;
    let mut index = HashMap::new();
    let mut parts: Vec<Part> = Vec::new();
    let mut keys = Vec::new();
    let mut names = BTreeMap::new();
    for n in raw.nodes {
        let id = word(&n.id);
        if index.contains_key(&id) {
            continue;
        }
        let key = n.community.as_ref().filter(|c| !c.is_null()).map_or_else(|| "none".to_string(), word);
        if let Some(label) = n.community_name.filter(|l| !l.trim().is_empty()) {
            names.insert(key.clone(), label);
        }
        index.insert(id.clone(), parts.len() as u32);
        keys.push(key);
        parts.push(Part {
            label: n.label.unwrap_or_else(|| id.clone()),
            id,
            group: 0,
            file: n.source_file.unwrap_or_default(),
            at: n.source_location.as_ref().filter(|v| !v.is_null()).map(word).unwrap_or_default(),
        });
    }
    let edges: Vec<(u32, u32)> = raw
        .links
        .or(raw.edges)
        .unwrap_or_default()
        .iter()
        .filter_map(|l| Some((*index.get(&word(&l.source))?, *index.get(&word(&l.target))?)))
        .filter(|(a, b)| a != b)
        .collect();
    let mut degree = vec![0u32; parts.len()];
    for &(a, b) in &edges {
        degree[a as usize] += 1;
        degree[b as usize] += 1;
    }
    let mut members: BTreeMap<String, Vec<u32>> = BTreeMap::new();
    for (i, key) in keys.into_iter().enumerate() {
        members.entry(key).or_default().push(i as u32);
    }
    let mut groups: Vec<Group> = members
        .into_iter()
        .map(|(key, mut list)| {
            list.sort_by_key(|&i| (std::cmp::Reverse(degree[i as usize]), i));
            let label = names.get(&key).cloned().unwrap_or_else(|| parts[list[0] as usize].label.clone());
            Group { key, label, parts: list }
        })
        .collect();
    groups.sort_by(|a, b| b.parts.len().cmp(&a.parts.len()).then_with(|| a.key.cmp(&b.key)));
    for (g, group) in groups.iter().enumerate() {
        for &p in &group.parts {
            parts[p as usize].group = g as u32;
        }
    }
    Some(Map { project: project.into(), name: name.into(), parts, edges, groups })
}

struct Known {
    project: String,
    name: String,
    stamp: Option<(u64, SystemTime)>,
    map: Option<(SystemTime, Arc<Map>)>,
    missing: Option<Instant>,
}

/// Deleted, not merely on a drive that was unplugged.
fn deleted(path: &Path) -> bool {
    let drive: PathBuf = path.components().take(3).collect();
    let there = !path.starts_with("/Volumes") || drive.is_dir();
    there && matches!(path.try_exists(), Ok(false))
}

pub struct Finder {
    home: PathBuf,
    named: PathBuf,
    known: BTreeMap<PathBuf, Known>,
    pub grace: Duration,
}

impl Finder {
    pub fn new(home: PathBuf, named: PathBuf) -> Finder {
        Finder { home, named, known: BTreeMap::new(), grace: GRACE }
    }

    /// Looks for new places, then reads what changed. `folders` are (project, folder).
    pub fn look(&mut self, folders: &[(String, PathBuf)]) -> bool {
        let wanted: HashSet<&str> = folders.iter().map(|(p, _)| p.as_str()).collect();
        // graphs.json: project name to path.
        let named: BTreeMap<String, String> =
            std::fs::read(&self.named).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        for (project, path) in named {
            if wanted.contains(project.as_str()) {
                self.note(PathBuf::from(path), &project, "code");
            }
        }
        let mut beside = HashSet::new();
        for (project, folder) in folders {
            self.look_in(folder, project);
            if let Some(parent) = folder.parent().filter(|p| self.may_list(p)) {
                beside.insert(parent.to_path_buf());
            }
        }
        for parent in beside {
            let Ok(entries) = std::fs::read_dir(parent) else { continue };
            for entry in entries.flatten() {
                let project = projects::name(&entry.path().to_string_lossy(), &self.home.to_string_lossy());
                if wanted.contains(project.as_str()) {
                    self.look_in(&entry.path(), &project);
                }
            }
        }
        let before = self.known.len();
        self.known.retain(|_, k| wanted.contains(k.project.as_str()));
        self.check() || self.known.len() != before
    }

    /// Never the places that hold everything, or that macOS asks about as a whole.
    fn may_list(&self, dir: &Path) -> bool {
        let volume_root = dir.parent() == Some(Path::new("/Volumes"));
        let broad = ["/", "/Users", "/Volumes"].iter().any(|p| dir == Path::new(p));
        let own = dir == self.home || ["Desktop", "Documents", "Downloads"].iter().any(|d| dir == self.home.join(d));
        !(volume_root || broad || own)
    }

    fn look_in(&mut self, folder: &Path, project: &str) {
        let direct = folder.join("graphify-out/graph.json");
        if direct.is_file() {
            self.note(direct, project, "code");
        }
        let Ok(entries) = std::fs::read_dir(folder.join(".graphify")) else { return };
        for entry in entries.flatten() {
            let path = entry.path().join("graphify-out/graph.json");
            if path.is_file() {
                self.note(path, project, &entry.file_name().to_string_lossy());
            }
        }
    }

    fn note(&mut self, path: PathBuf, project: &str, name: &str) {
        self.known.entry(path).or_insert_with(|| Known {
            project: project.into(),
            name: name.into(),
            stamp: None,
            map: None,
            missing: None,
        });
    }

    /// Reads the files whose time or size changed. A file that is gone or half written
    /// keeps what was read before.
    pub fn check(&mut self) -> bool {
        let mut changed = false;
        let grace = self.grace;
        self.known.retain(|path, known| {
            if !deleted(path) {
                known.missing = None;
                return true;
            }
            let stays = known.missing.get_or_insert_with(Instant::now).elapsed() < grace;
            changed |= !stays && known.map.is_some();
            stays
        });
        for (path, known) in &mut self.known {
            let Ok(meta) = std::fs::metadata(path) else { continue };
            let Ok(modified) = meta.modified() else { continue };
            let stamp = Some((meta.len(), modified));
            if stamp == known.stamp || meta.len() > LARGEST_FILE {
                continue;
            }
            let Ok(bytes) = std::fs::read(path) else { continue };
            known.stamp = stamp;
            if let Some(map) = parse(&bytes, &known.project, &known.name) {
                known.map = Some((modified, Arc::new(map)));
                changed = true;
            }
        }
        changed
    }

    /// One map for each project and name: the newest file.
    pub fn maps(&self) -> Vec<Arc<Map>> {
        let mut best: BTreeMap<(&str, &str), &(SystemTime, Arc<Map>)> = BTreeMap::new();
        for known in self.known.values() {
            if let Some(found) = &known.map {
                let slot = best.entry((&known.project, &known.name)).or_insert(found);
                if found.0 > slot.0 {
                    *slot = found;
                }
            }
        }
        best.into_values().map(|(_, m)| m.clone()).collect()
    }
}
