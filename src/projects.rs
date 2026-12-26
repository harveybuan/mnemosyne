//! What a project is called, from the folder strings the memory records.
use std::path::PathBuf;

pub const HOME_NAME: &str = "Home folder";
pub const SCRATCH: &str = "Scratch";

fn unscoped(raw: &str) -> &str {
    let path = raw.split("::").next().unwrap_or(raw);
    let trimmed = path.trim_end_matches('/');
    if trimmed.is_empty() {
        path
    } else {
        trimmed
    }
}

pub fn name(raw: &str, home: &str) -> String {
    let path = unscoped(raw);
    if !home.is_empty() && path == home.trim_end_matches('/') {
        return HOME_NAME.into();
    }
    let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    for (i, part) in parts.iter().enumerate() {
        // A worktree is its project, however deep the work was done in it.
        if *part == ".t3" && parts.get(i + 1) == Some(&"worktrees") {
            if let Some(project) = parts.get(i + 2) {
                return (*project).into();
            }
        }
        if *part == ".claude" && parts.get(i + 1) == Some(&"worktrees") && i > 0 {
            return parts[i - 1].into();
        }
    }
    let last = parts.last().copied().unwrap_or(path);
    if parts.contains(&"scratch-workspaces") || last.starts_with("scratch-") || last.starts_with("od-conn-") {
        return SCRATCH.into();
    }
    last.into()
}

/// The folder on disk, when the string is one.
pub fn folder(raw: &str) -> Option<PathBuf> {
    let path = unscoped(raw);
    path.starts_with('/').then(|| PathBuf::from(path))
}
