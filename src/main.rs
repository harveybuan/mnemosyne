// No console window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod cli;
mod codemaps;
mod commands;
mod layout;
mod memory;
mod projects;
mod reading;
mod sky;
#[cfg(test)]
mod tests;
mod watch;
mod world;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;
#[cfg(feature = "drive")]
use std::time::Duration;
use tauri::{Emitter, Manager, RunEvent};

/// Counts and times only: nothing from the memory is printed.
fn measure(db: &Path, home: &str, named: PathBuf) -> Result<(), Box<dyn std::error::Error>> {
    let ms = |t: Instant| t.elapsed().as_secs_f64() * 1000.0;
    let t = Instant::now();
    let mut reader = memory::Reader::open(db, home)?;
    let snap = reader.read()?;
    let first_read = ms(t);
    let t = Instant::now();
    let snap_again = reader.read()?;
    let again = ms(t);
    let t = Instant::now();
    let graph = sky::build(&snap_again, &[]);
    let build = ms(t);

    let t = Instant::now();
    let mut finder = codemaps::Finder::new(home.into(), named);
    let folders: Vec<(String, PathBuf)> =
        snap.projects.iter().flat_map(|(n, p)| p.folders.iter().map(move |f| (n.clone(), f.clone()))).collect();
    finder.look(&folders);
    let maps = finder.maps();
    let mapping = ms(t);
    let t = Instant::now();
    let full = sky::build(&snap, &maps);
    let build_full = ms(t);

    let t = Instant::now();
    let places = layout::sky(&full, &mut Default::default());
    let lay = ms(t);
    println!("projects {}  memories shown {}  topics {}  tasks {}", snap.projects.len(), snap.memories.len(), snap.topics.len(), snap.tasks.len());
    println!("stars {} (without code {})  lines {}", full.nodes.len(), graph.nodes.len(), full.links.len());
    let parts: usize = maps.iter().map(|m| m.parts.len()).sum();
    println!("code maps {}  parts {parts}", maps.len());
    println!("first read {first_read:.0} ms  read {again:.0} ms  build {build:.0} ms  build with code {build_full:.0} ms");
    println!("find and read code maps {mapping:.0} ms  layout {lay:.1} ms  galaxies {}", places.galaxies.len());
    Ok(())
}

fn main() {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let db = std::env::var_os("MNEMOSYNE_DB").map_or_else(|| home.join(".harness-mem/harness-mem.db"), PathBuf::from);
    let state = std::env::var_os("MNEMOSYNE_STATE")
        .map_or_else(|| home.join("Library/Application Support/Mnemosyne"), PathBuf::from);
    let args: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    if args == ["--measure"] {
        if let Err(e) = measure(&db, &home.to_string_lossy(), state.join("graphs.json")) {
            eprintln!("could not measure: {e}");
            std::process::exit(1);
        }
        return;
    }
    // macOS may add a process serial number of its own; anything else is a command.
    if args.iter().any(|a| !a.starts_with("-psn_")) {
        std::process::exit(cli::main(&args, &db, &home.to_string_lossy()));
    }

    let app = tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            commands::graph,
            commands::view,
            commands::move_project,
            commands::read,
            commands::search,
            #[cfg(feature = "drive")]
            commands::drive_out,
            #[cfg(feature = "drive")]
            commands::drive_size,
        ])
        .setup(move |app| {
            let shared: world::Shared = Arc::new(Mutex::new(world::World::new(state.join("sky.bin"))));
            let status = Arc::new(Mutex::new(watch::Status { state: "starting", ..Default::default() }));
            let changed = app.handle().clone();
            let read = app.handle().clone();
            let handle = app.handle().clone();
            watch::Live {
                db: db.clone(),
                home: home.clone(),
                named: state.join("graphs.json"),
                world: shared.clone(),
                on_change: Box::new(move |version| {
                    let _ = changed.emit("changed", version);
                }),
                on_read: Box::new(move || {
                    let _ = read.emit("read", ());
                }),
                status: status.clone(),
                on_status: Box::new(move |s| {
                    let _ = handle.emit("status", s);
                }),
            }
            .start();
            app.manage(commands::App { world: shared, status, db: db.clone() });
            #[cfg(feature = "drive")]
            drive(app.handle().clone());
            Ok(())
        })
        .build(tauri::generate_context!());
    let app = match app {
        Ok(app) => app,
        Err(e) => {
            eprintln!("Mnemosyne could not start: {e}");
            std::process::exit(1);
        }
    };
    app.run(|handle, event| {
        if let RunEvent::Exit = event {
            // Remember where the galaxies are.
            world::lock(&handle.state::<commands::App>().world).save();
        }
    });
}

/// Runs the JavaScript of a file in the page each time the file changes.
#[cfg(feature = "drive")]
fn drive(app: tauri::AppHandle) {
    let Some(path) = std::env::var_os("MNEMOSYNE_DRIVE").map(PathBuf::from) else { return };
    std::thread::spawn(move || {
        let mut last = None;
        loop {
            std::thread::sleep(Duration::from_millis(150));
            let now = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
            if now.is_some() && now != last {
                last = now;
                if let (Ok(script), Some(window)) = (std::fs::read_to_string(&path), app.get_webview_window("main")) {
                    let _ = window.eval(script);
                }
            }
        }
    });
}
