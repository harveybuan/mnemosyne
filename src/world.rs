//! The views, what is remembered about places, and what the page is shown.
use crate::codemaps::Map;
use crate::layout::{self, key, Layout, Slots};
use crate::sky::{file_name, Graph, Kind, Node, NONE};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

const MOST_LOCAL: usize = 700;
const MOST_PARTS: usize = 4000;
/// More places than this are never needed; a larger file is not ours.
const LARGEST_FILE: u64 = 16_000_000;
const SAVE_EVERY: Duration = Duration::from_secs(60);
const MAGIC: &[u8; 4] = b"SKY2";
const GONE: &str = "This star is no longer in the memory.";

#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum View {
    #[default]
    Sky,
    Local { id: String, depth: u8 },
    Project { name: String },
}

/// The stars of a view and, for the local view, the step each is at.
pub fn view_graph(g: &Graph, maps: &[Arc<Map>], view: &View) -> Result<(Graph, Vec<u8>), String> {
    match view {
        View::Sky => Ok((g.clone(), Vec::new())),
        View::Local { id, depth } => {
            let depth = (*depth).clamp(1, 3);
            if g.find(id).is_some() {
                return local(g, id, depth);
            }
            // Parts of the code are only in the view of their project.
            let holds = |m: &&Arc<Map>| ["x", "c"].iter().any(|k| id.starts_with(&format!("{k}:{}:{}:", m.project, m.name)));
            let map = maps.iter().find(holds).ok_or(GONE)?;
            local(&project(g, maps, &map.project)?, id, depth)
        }
        View::Project { name } => Ok((project(g, maps, name)?, Vec::new())),
    }
}

fn pick(g: &Graph, chosen: &[u32]) -> (Graph, HashMap<u32, u32>) {
    let new: HashMap<u32, u32> = chosen.iter().enumerate().map(|(i, &old)| (old, i as u32)).collect();
    let nodes = chosen.iter().map(|&i| g.nodes[i as usize].clone()).collect();
    let links = g.links.iter().filter_map(|(a, b)| Some((*new.get(a)?, *new.get(b)?))).collect();
    (Graph { nodes, links }, new)
}

fn local(g: &Graph, id: &str, depth: u8) -> Result<(Graph, Vec<u8>), String> {
    let start = g.find(id).ok_or(GONE)?;
    let mut near: Vec<Vec<u32>> = vec![Vec::new(); g.nodes.len()];
    for &(a, b) in &g.links {
        near[a as usize].push(b);
        near[b as usize].push(a);
    }
    let mut chosen = vec![start];
    let mut steps = vec![0];
    let mut seen = vec![false; g.nodes.len()];
    seen[start as usize] = true;
    let mut ring = vec![start];
    for step in 1..=depth {
        let mut next: Vec<u32> = Vec::new();
        for &i in &ring {
            for &j in &near[i as usize] {
                if !seen[j as usize] {
                    seen[j as usize] = true;
                    next.push(j);
                }
            }
        }
        // When there is too much to show, the newest stay.
        next.sort_by(|&a, &b| g.nodes[b as usize].at.cmp(&g.nodes[a as usize].at).then(a.cmp(&b)));
        next.truncate(MOST_LOCAL.saturating_sub(chosen.len()));
        chosen.extend(&next);
        steps.resize(chosen.len(), step);
        ring = next;
    }
    let (mut out, _) = pick(g, &chosen);
    out.nodes.iter_mut().for_each(|n| n.home = NONE);
    Ok((out, steps))
}

/// The project's galaxy with the whole code map.
fn project(g: &Graph, maps: &[Arc<Map>], name: &str) -> Result<Graph, String> {
    let home = g.find(&format!("p:{name}")).ok_or("This project is no longer in the memory.")?;
    let mut inside: Vec<bool> = g.nodes.iter().map(|n| n.home == home && n.kind != Kind::Group).collect();
    for &(a, b) in &g.links {
        for (one, other) in [(a, b), (b, a)] {
            let memory = &g.nodes[one as usize];
            if memory.home == home && memory.kind.is_memory() && g.nodes[other as usize].kind == Kind::Topic {
                inside[other as usize] = true;
            }
        }
    }
    let mut chosen = vec![home];
    chosen.extend((0..g.nodes.len() as u32).filter(|&i| i != home && inside[i as usize]));
    let (mut out, _) = pick(g, &chosen);
    out.nodes.iter_mut().for_each(|n| n.home = 0);

    let mut topics: HashMap<String, Vec<u32>> = HashMap::new();
    for (i, n) in out.nodes.iter().enumerate() {
        if let Some(path) = n.id.strip_prefix("t:file:") {
            topics.entry(file_name(path).to_string()).or_default().push(i as u32);
        }
    }
    let mine: Vec<&Arc<Map>> = maps.iter().filter(|m| m.project == name).collect();
    let total: usize = mine.iter().map(|m| m.parts.len()).sum();
    for map in mine {
        let mut degree = vec![0u32; map.parts.len()];
        for &(a, b) in &map.edges {
            degree[a as usize] += 1;
            degree[b as usize] += 1;
        }
        // A very large map shows its best connected parts.
        let share = if total > MOST_PARTS { MOST_PARTS * map.parts.len() / total } else { map.parts.len() };
        let mut keep: Vec<u32> = (0..map.parts.len() as u32).collect();
        keep.sort_by_key(|&i| (std::cmp::Reverse(degree[i as usize]), i));
        keep.truncate(share);
        keep.sort_by_key(|&i| (map.parts[i as usize].group, i));
        let mut star = vec![NONE; map.parts.len()];
        let mut heart = vec![NONE; map.groups.len()];
        let mut file_stars: HashMap<&str, u32> = HashMap::new();
        for &i in &keep {
            let part = &map.parts[i as usize];
            let group = part.group as usize;
            if heart[group] == NONE {
                let g = &map.groups[group];
                heart[group] = out.nodes.len() as u32;
                out.nodes.push(Node {
                    id: format!("c:{}:{}:{}", map.project, map.name, g.key),
                    label: g.label.clone(),
                    kind: Kind::Group,
                    weight: g.parts.len() as f32,
                    home: 0,
                    at: String::new(),
                });
                out.links.push((0, heart[group]));
            }
            let at = out.nodes.len() as u32;
            star[i as usize] = at;
            out.links.push((heart[group], at));
            out.nodes.push(Node {
                id: format!("x:{}:{}:{}", map.project, map.name, part.id),
                label: part.label.clone(),
                kind: Kind::Part,
                weight: 1.0 + degree[i as usize] as f32,
                home: heart[group],
                at: String::new(),
            });
            let file = file_name(&part.file);
            if !file.is_empty() {
                // The file's own part is the best one to join a topic to.
                if part.label == file {
                    file_stars.insert(file, at);
                } else {
                    file_stars.entry(file).or_insert(at);
                }
            }
        }
        for &(a, b) in &map.edges {
            let (a, b) = (star[a as usize], star[b as usize]);
            if a != NONE && b != NONE {
                out.links.push((a, b));
            }
        }
        for (file, at) in file_stars {
            for &topic in topics.get(file).into_iter().flatten() {
                out.links.push((topic, at));
            }
        }
    }
    Ok(out)
}

pub fn save_slots(path: &Path, slots: &Slots) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut bytes = MAGIC.to_vec();
    for (k, values) in slots {
        bytes.extend_from_slice(&k.to_le_bytes());
        values.iter().for_each(|v| bytes.extend_from_slice(&v.to_le_bytes()));
    }
    let temporary = path.with_extension("tmp");
    std::fs::write(&temporary, bytes)?;
    std::fs::rename(temporary, path)
}

pub fn load_slots(path: &Path) -> Slots {
    if std::fs::metadata(path).is_ok_and(|m| m.len() > LARGEST_FILE) {
        return Slots::new();
    }
    let bytes = std::fs::read(path).unwrap_or_default();
    let Some(rest) = bytes.strip_prefix(MAGIC.as_slice()) else { return Slots::new() };
    rest.chunks_exact(24)
        .filter_map(|c| {
            let k = u64::from_le_bytes(c[..8].try_into().ok()?);
            let mut values = [0.0; 4];
            for (v, b) in values.iter_mut().zip(c[8..].chunks_exact(4)) {
                *v = f32::from_le_bytes(b.try_into().ok()?);
            }
            values.iter().all(|v| v.is_finite()).then_some((k, values))
        })
        .collect()
}

/// A view, ready to be shown.
#[derive(Clone, Default)]
pub struct Scene {
    pub graph: Arc<Graph>,
    pub layout: Arc<Layout>,
}

#[derive(Default)]
pub struct World {
    path: PathBuf,
    slots: Slots,
    pub version: u32,
    pub view: View,
    pub sky: Scene,
    /// The open view; the same as `sky` when that is open.
    pub shown: Scene,
    pub maps: Arc<Vec<Arc<Map>>>,
    unsaved: bool,
    saved: Option<Instant>,
}

pub type Shared = Arc<Mutex<World>>;

pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl World {
    pub fn new(path: PathBuf) -> World {
        World { slots: load_slots(&path), path, ..World::default() }
    }

    fn scene(&mut self, view: &View) -> Result<Scene, String> {
        if *view == View::Sky {
            return Ok(self.sky.clone());
        }
        let (graph, steps) = view_graph(&self.sky.graph, &self.maps, view)?;
        let layout = match view {
            View::Local { .. } => layout::solar(&graph, &steps),
            _ => layout::alone(&graph, &mut self.slots),
        };
        Ok(Scene { graph: Arc::new(graph), layout: Arc::new(layout) })
    }

    pub fn take_sky(&mut self, graph: Graph, maps: Arc<Vec<Arc<Map>>>) -> u32 {
        let layout = layout::sky(&graph, &mut self.slots);
        self.sky = Scene { graph: Arc::new(graph), layout: Arc::new(layout) };
        self.maps = maps;
        self.unsaved = true;
        self.forget_places();
        let view = self.view.clone();
        match self.scene(&view) {
            Ok(mut scene) => {
                if view != View::Sky {
                    let mut layout = (*scene.layout).clone();
                    layout::keep((&self.shown.graph, &self.shown.layout), &scene.graph, &mut layout);
                    scene.layout = Arc::new(layout);
                }
                self.shown = scene;
            }
            // What the view was about is gone.
            Err(_) => (self.view, self.shown) = (View::Sky, self.sky.clone()),
        }
        self.version += 1;
        self.version
    }

    /// Places of stars that are gone stay taken, but not without end.
    fn forget_places(&mut self) {
        if self.slots.len() > 2 * self.sky.graph.nodes.len() + 2000 {
            let live: HashSet<u64> = self.sky.graph.nodes.iter().map(|n| key(&n.id)).collect();
            self.slots.retain(|k, _| live.contains(k));
        }
    }

    #[cfg(test)]
    pub fn places(&self) -> usize {
        self.slots.len()
    }

    pub fn show(&mut self, view: View) -> Result<u32, String> {
        if self.version == 0 {
            return Err("The memory has not been read yet.".into());
        }
        self.shown = self.scene(&view)?;
        self.view = view;
        self.version += 1;
        Ok(self.version)
    }

    /// The user carried a galaxy elsewhere.
    pub fn move_project(&mut self, name: &str, to: [f32; 3]) -> Result<u32, String> {
        let id = format!("p:{name}");
        let slot = self.slots.get_mut(&key(&id)).ok_or(GONE)?;
        if !to.iter().all(|v| v.is_finite()) {
            return Err("That is not a place.".into());
        }
        slot[..3].copy_from_slice(&to);
        let graph = (*self.sky.graph).clone();
        let maps = self.maps.clone();
        Ok(self.take_sky(graph, maps))
    }

    pub fn save(&mut self) {
        if !self.unsaved || self.sky.graph.nodes.is_empty() {
            return;
        }
        // Only what is in the sky now; places of forgotten stars are free at the next start.
        let live: Slots = self
            .sky
            .graph
            .nodes
            .iter()
            .filter_map(|n| {
                let k = key(&n.id);
                Some((k, *self.slots.get(&k)?))
            })
            .collect();
        self.saved = Some(Instant::now());
        match save_slots(&self.path, &live) {
            Ok(()) => self.unsaved = false,
            Err(e) => eprintln!("could not save the places: {e}"),
        }
    }

    pub fn save_if_due(&mut self) {
        if self.saved.is_none_or(|t| t.elapsed() >= SAVE_EVERY) {
            self.save();
        }
    }
}
