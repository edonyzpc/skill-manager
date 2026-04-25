use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

pub fn home_dir() -> PathBuf {
    if let Ok(path) = env::var("SKILL_MANAGER_HOME") {
        return PathBuf::from(path);
    }
    if let Ok(path) = env::var("HOME") {
        return PathBuf::from(path);
    }
    PathBuf::from(".")
}

fn state_dir() -> PathBuf {
    home_dir().join(".skill-manager")
}

fn recent_repo_file() -> PathBuf {
    state_dir().join("recent-repo")
}

pub fn read_recent_repo() -> Option<PathBuf> {
    let path = recent_repo_file();
    let value = fs::read_to_string(path).ok()?;
    let value = value.trim();
    if value.is_empty() {
        None
    } else {
        Some(PathBuf::from(value))
    }
}

pub fn remember_repo(repo_path: &Path) -> Result<()> {
    let dir = state_dir();
    fs::create_dir_all(&dir).with_context(|| format!("Creating {}", dir.display()))?;
    fs::write(recent_repo_file(), repo_path.display().to_string())
        .with_context(|| "Writing recent repo state")
}

pub fn backup_root() -> PathBuf {
    state_dir().join("backups")
}
