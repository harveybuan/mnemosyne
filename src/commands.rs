//! What the page may ask. Nothing here runs on the main thread.
use crate::codemaps::Map;
use crate::memory;
use crate::reading::{self, Detail, Hit};
use crate::sky::{Graph, Kind, NONE};
use crate::watch::Status;
use crate::world::{lock, Shared, View};
use serde::Serialize;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, State};

pub struct App {
    pub world: Shared,
    pub status: Arc<Mutex<Status>>,
    pub db: PathBuf,
}

#[derive(Serialize)]
pub struct Project {
    id: String,
    name: String,
    count: f32,
    last: String,
}

/// id, name, kind, weight, project (position in `projects`, or -1), then the orbit:
/// parent (or -1), radius, angle, height, speed, tilt, lean
type Star = (String, String, u8, f32, i32, i64, f32, f32, f32, f32, f32, f32);

/// core star, radius, arms, speed, tilt, lean
type Galaxy = (u32, f32, u32, f32, f32, f32);

#[derive(Serialize)]
pub struct Picture {
    version: u32,
    view: View,
    nodes: Vec<Star>,
    links: Vec<u32>,
    projects: Vec<Project>,
    galaxies: Vec<Galaxy>,
    status: Status,
}

fn projects(sky: &Graph) -> (Vec<Project>, HashMap<&str, i32>) {
    let mut list: Vec<usize> = (0..sky.nodes.len()).filter(|&i| sky.nodes[i].kind == Kind::Project).collect();
    list.sort_by(|&a, &b| sky.nodes[b].weight.total_cmp(&sky.nodes[a].weight));
    let rank: HashMap<u32, i32> = list.iter().enumerate().map(|(r, &i)| (i as u32, r as i32)).collect();
    // Which project each star of the sky belongs to, for any view of them.
    let of = sky
        .nodes
        .iter()
        .filter(|n| n.home != NONE)
        .filter_map(|n| Some((n.id.as_str(), *rank.get(&n.home)?)))
        .collect();
    let list = list
        .iter()
        .map(|&i| {
            let n = &sky.nodes[i];
            Project { id: n.id.clone(), name: n.label.clone(), count: n.weight, last: n.at.clone() }
        })
        .collect();
    (list, of)
}

#[tauri::command]
pub async fn graph(app: State<'_, App>) -> Result<Picture, String> {
    let (version, view, sky, shown) = {
        let w = lock(&app.world);
        (w.version, w.view.clone(), w.sky.clone(), w.shown.clone())
    };
    let status = lock(&app.status).clone();
    let (projects, of) = projects(&sky.graph);
    let inside = match &view {
        View::Project { name } => projects.iter().position(|p| &p.name == name).map(|i| i as i32),
        _ => None,
    };
    let nodes = shown
        .graph
        .nodes
        .iter()
        .zip(&shown.layout.orbits)
        .map(|(n, o)| {
            let project = of.get(n.id.as_str()).copied().or(inside).unwrap_or(-1);
            let parent = if o.parent == NONE { -1 } else { i64::from(o.parent) };
            let id = n.id.clone();
            (id, n.label.clone(), n.kind as u8, n.weight, project, parent, o.radius, o.angle, o.height, o.speed, o.tilt, o.lean)
        })
        .collect();
    let links = shown.graph.links.iter().flat_map(|&(a, b)| [a, b]).collect();
    let galaxies = shown.layout.galaxies.iter().map(|g| (g.core, g.radius, g.arms, g.speed, g.tilt, g.lean)).collect();
    Ok(Picture { version, view, nodes, links, projects, galaxies, status })
}

#[tauri::command]
pub async fn view(app: State<'_, App>, view: View) -> Result<u32, String> {
    lock(&app.world).show(view)
}

#[tauri::command]
pub async fn move_project(app: State<'_, App>, handle: AppHandle, name: String, x: f32, y: f32, z: f32) -> Result<(), String> {
    let version = lock(&app.world).move_project(&name, [x, y, z])?;
    handle.emit("changed", version).map_err(|e| e.to_string())
}

/// The open view knows the code; the sky knows everything else.
fn seen(app: &App, id: &str) -> (Arc<Graph>, Arc<Vec<Arc<Map>>>) {
    let w = lock(&app.world);
    let code = id.starts_with("x:") || id.starts_with("c:");
    // Inside a project a code group has all its parts.
    let open = code && w.shown.graph.find(id).is_some() && (matches!(w.view, View::Project { .. }) || w.sky.graph.find(id).is_none());
    let graph = if open { w.shown.graph.clone() } else { w.sky.graph.clone() };
    (graph, w.maps.clone())
}

#[tauri::command]
pub async fn read(app: State<'_, App>, id: String) -> Result<Detail, String> {
    let (graph, maps) = seen(&app, &id);
    let conn = memory::open(&app.db).map_err(|_| "The memory cannot be read just now.".to_string())?;
    reading::detail(&conn, &graph, &maps, &id)
}

#[tauri::command]
pub async fn search(app: State<'_, App>, text: String) -> Result<Vec<Hit>, String> {
    let sky = lock(&app.world).sky.graph.clone();
    let conn = memory::open(&app.db).map_err(|_| "The memory cannot be read just now.".to_string())?;
    reading::search(&conn, &sky, &text)
}

/// Lets a test read values back from the page.
#[cfg(feature = "drive")]
#[tauri::command]
pub async fn drive_out(text: String) -> Result<(), String> {
    let path = std::env::var_os("MNEMOSYNE_DRIVE_OUT").ok_or("no file to write to")?;
    std::fs::write(path, text).map_err(|e| e.to_string())
}

#[cfg(feature = "drive")]
#[tauri::command]
pub async fn drive_size(window: tauri::WebviewWindow, width: f64, height: f64) -> Result<(), String> {
    window.set_size(tauri::LogicalSize::new(width, height)).map_err(|e| e.to_string())
}
