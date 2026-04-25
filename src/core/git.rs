use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result, bail};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitStatus {
    pub available: bool,
    pub branch: Option<String>,
    pub raw_status: String,
    pub skill_changes: Vec<SkillChange>,
    pub other_changes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillChange {
    pub skill_id: String,
    pub paths: Vec<String>,
}

pub fn read_git_status(repo_path: &Path) -> Result<GitStatus> {
    let output = Command::new("git")
        .arg("-C")
        .arg(repo_path)
        .args(["status", "--short", "--branch", "--untracked-files=all"])
        .output()
        .with_context(|| "Running git status")?;

    if !output.status.success() {
        bail!(
            "git status failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }

    let raw_status = String::from_utf8_lossy(&output.stdout).to_string();
    let mut branch = None;
    let mut grouped: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut other_changes = Vec::new();

    for line in raw_status.lines() {
        if let Some(rest) = line.strip_prefix("## ") {
            branch = Some(rest.to_string());
            continue;
        }
        let Some(path) = status_path(line) else {
            continue;
        };
        if let Some((skill_id, _rest)) = skill_path_parts(path) {
            grouped
                .entry(skill_id.to_string())
                .or_default()
                .push(line.to_string());
        } else {
            other_changes.push(line.to_string());
        }
    }

    let skill_changes = grouped
        .into_iter()
        .map(|(skill_id, paths)| SkillChange { skill_id, paths })
        .collect();

    Ok(GitStatus {
        available: true,
        branch,
        raw_status,
        skill_changes,
        other_changes,
    })
}

pub fn read_git_diff(repo_path: &Path, skill_id: Option<&str>) -> Result<String> {
    let mut command = Command::new("git");
    command.arg("-C").arg(repo_path).arg("diff").arg("--");
    if let Some(skill_id) = skill_id {
        command.arg(format!("skills/{skill_id}"));
    }
    let output = command.output().with_context(|| "Running git diff")?;
    if !output.status.success() {
        bail!(
            "git diff failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    let diff = String::from_utf8_lossy(&output.stdout).to_string();
    if diff.trim().is_empty() {
        Ok("(no tracked diff)\n".to_string())
    } else {
        Ok(diff)
    }
}

fn status_path(line: &str) -> Option<&str> {
    if line.len() < 4 {
        return None;
    }
    let path = line.get(3..)?.trim();
    if path.is_empty() {
        None
    } else if let Some((_old, new)) = path.split_once(" -> ") {
        Some(new.trim())
    } else {
        Some(path)
    }
}

fn skill_path_parts(path: &str) -> Option<(&str, &str)> {
    let rest = path.strip_prefix("skills/")?;
    rest.split_once('/')
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::process::Command;

    use crate::core::test_support::{TempDir, write_skill};

    use super::*;

    #[test]
    fn groups_git_status_by_skill() {
        if Command::new("git").arg("--version").output().is_err() {
            return;
        }
        let temp = TempDir::new("git-status");
        let repo = temp.path();
        Command::new("git").arg("init").arg(repo).output().unwrap();
        Command::new("git")
            .arg("-C")
            .arg(repo)
            .args(["config", "user.email", "skill-manager@example.com"])
            .output()
            .unwrap();
        Command::new("git")
            .arg("-C")
            .arg(repo)
            .args(["config", "user.name", "Skill Manager"])
            .output()
            .unwrap();
        write_skill(&repo.join("skills"), "draft", "# draft\n");
        fs::write(repo.join("README.md"), "# repo\n").unwrap();

        let status = read_git_status(repo).unwrap();
        assert_eq!(status.skill_changes.len(), 1);
        assert_eq!(status.skill_changes[0].skill_id, "draft");
        assert!(status.other_changes.iter().any(|line| line.contains("README.md")));
    }
}
