use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use super::git::read_git_status;
use super::repo::{scan_repo, skill_dir};
use super::state::home_dir;
use super::types::{
    AgentId, ExternalSkill, LinkStatus, RepoSnapshot, RootRecord, RootStatus, Scope, Target,
    TargetRecord,
};

pub fn target_for(_repo_path: &Path, agent: AgentId, scope: Scope, skill_id: &str) -> Target {
    let root = root_for(agent, &scope);
    Target {
        agent,
        scope,
        skill_path: root.join(skill_id),
        root,
    }
}

pub fn root_for(agent: AgentId, scope: &Scope) -> PathBuf {
    match scope {
        Scope::Global => home_dir().join(agent.root_dir_name()).join("skills"),
        Scope::Project(project_path) => project_path.join(agent.root_dir_name()).join("skills"),
    }
}

pub fn agent_roots(project_path: Option<&Path>) -> Vec<RootRecord> {
    let mut roots = Vec::new();
    for agent in AgentId::ALL {
        let scope = Scope::Global;
        let root = root_for(agent, &scope);
        let status = classify_root_status(&root);
        roots.push(RootRecord {
            agent,
            scope,
            root,
            status,
        });

        if let Some(project_path) = project_path {
            let scope = Scope::Project(project_path.to_path_buf());
            let root = root_for(agent, &scope);
            let status = classify_root_status(&root);
            roots.push(RootRecord {
                agent,
                scope,
                root,
                status,
            });
        }
    }
    roots
}

pub fn classify_root_status(root: &Path) -> RootStatus {
    match fs::symlink_metadata(root) {
        Ok(metadata) => {
            let file_type = metadata.file_type();
            if file_type.is_symlink() {
                match fs::read_link(root) {
                    Ok(link_target) => {
                        let resolved = resolve_link_target(root, &link_target);
                        if resolved.is_dir() {
                            RootStatus::ConflictDir
                        } else {
                            RootStatus::BrokenLink
                        }
                    }
                    Err(_) => RootStatus::BrokenLink,
                }
            } else if metadata.is_dir() {
                RootStatus::Ready
            } else if metadata.is_file() {
                RootStatus::ConflictFile
            } else {
                RootStatus::ConflictOther
            }
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => RootStatus::Missing,
        Err(_) => RootStatus::ConflictOther,
    }
}

pub fn scan_targets(
    repo_path: &Path,
    skills: &[super::types::Skill],
    project_path: Option<&Path>,
) -> Vec<TargetRecord> {
    let scopes = scopes(project_path);
    let mut records = Vec::new();
    for skill in skills {
        let expected = skill_dir(repo_path, &skill.id);
        for scope in &scopes {
            for agent in AgentId::ALL {
                let target = target_for(repo_path, agent, scope.clone(), &skill.id);
                let status = classify_link_status(&expected, &target.skill_path);
                records.push(TargetRecord {
                    skill_id: skill.id.clone(),
                    target,
                    status,
                });
            }
        }
    }
    records
}

pub fn classify_link_status(expected_skill: &Path, target_path: &Path) -> LinkStatus {
    match fs::symlink_metadata(target_path) {
        Ok(metadata) => {
            let file_type = metadata.file_type();
            if file_type.is_symlink() {
                return classify_symlink(expected_skill, target_path);
            }
            if metadata.is_dir() {
                LinkStatus::ConflictDir
            } else if metadata.is_file() {
                LinkStatus::ConflictFile
            } else {
                LinkStatus::ConflictOther
            }
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => LinkStatus::Missing,
        Err(_) => LinkStatus::ConflictOther,
    }
}

fn classify_symlink(expected_skill: &Path, target_path: &Path) -> LinkStatus {
    let Ok(raw_target) = fs::read_link(target_path) else {
        return LinkStatus::BrokenLink;
    };
    let resolved_target = resolve_link_target(target_path, &raw_target);
    if canonical_paths_equal(expected_skill, &resolved_target) {
        LinkStatus::Linked
    } else if !resolved_target.exists() {
        LinkStatus::BrokenLink
    } else {
        LinkStatus::WrongLink
    }
}

pub fn external_runtime_skills(
    repo_skill_ids: &BTreeSet<String>,
    project_path: Option<&Path>,
) -> Vec<ExternalSkill> {
    let mut external = Vec::new();
    for root in agent_roots(project_path) {
        if !root.root.is_dir() {
            continue;
        }
        let Ok(entries) = fs::read_dir(&root.root) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if repo_skill_ids.contains(&name) {
                continue;
            }
            let path = entry.path();
            let status = classify_external_status(&path);
            external.push(ExternalSkill {
                agent: root.agent,
                scope: root.scope.clone(),
                name,
                path,
                status,
            });
        }
    }
    external.sort_by(|left, right| {
        left.agent
            .as_str()
            .cmp(right.agent.as_str())
            .then(left.scope.short_label().cmp(right.scope.short_label()))
            .then(left.name.cmp(&right.name))
    });
    external
}

fn classify_external_status(path: &Path) -> LinkStatus {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() => match fs::read_link(path) {
            Ok(raw_target) => {
                let resolved = resolve_link_target(path, &raw_target);
                if resolved.exists() {
                    LinkStatus::External
                } else {
                    LinkStatus::BrokenLink
                }
            }
            Err(_) => LinkStatus::BrokenLink,
        },
        Ok(_) => LinkStatus::External,
        Err(_) => LinkStatus::BrokenLink,
    }
}

pub fn scan_snapshot(repo_path: &Path, project_path: Option<&Path>) -> Result<RepoSnapshot> {
    let skills = scan_repo(repo_path)?;
    let repo_skill_ids = skills.iter().map(|skill| skill.id.clone()).collect();
    let roots = agent_roots(project_path);
    let targets = scan_targets(repo_path, &skills, project_path);
    let external_skills = external_runtime_skills(&repo_skill_ids, project_path);
    let git_status = read_git_status(repo_path).ok();
    Ok(RepoSnapshot {
        repo_path: repo_path.to_path_buf(),
        project_path: project_path.map(Path::to_path_buf),
        skills,
        roots,
        targets,
        external_skills,
        git_status,
    })
}

pub fn ensure_root(root: &Path) -> Result<()> {
    match classify_root_status(root) {
        RootStatus::Ready => Ok(()),
        RootStatus::Missing => fs::create_dir_all(root)
            .with_context(|| format!("Creating runtime root {}", root.display())),
        status => anyhow::bail!(
            "Runtime root is not safe to use ({}): {}",
            status.label(),
            root.display()
        ),
    }
}

pub fn canonical_paths_equal(left: &Path, right: &Path) -> bool {
    match (fs::canonicalize(left), fs::canonicalize(right)) {
        (Ok(left), Ok(right)) => left == right,
        _ => absolute_path(left) == absolute_path(right),
    }
}

fn absolute_path(path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(path)
    }
}

pub fn resolve_link_target(link_path: &Path, raw_target: &Path) -> PathBuf {
    if raw_target.is_absolute() {
        raw_target.to_path_buf()
    } else {
        link_path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(raw_target)
    }
}

fn scopes(project_path: Option<&Path>) -> Vec<Scope> {
    let mut scopes = vec![Scope::Global];
    if let Some(project_path) = project_path {
        scopes.push(Scope::Project(project_path.to_path_buf()));
    }
    scopes
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::core::test_support::{TempDir, write_skill};

    #[cfg(unix)]
    #[test]
    fn classifies_link_states() {
        let temp = TempDir::new("link-states");
        let repo = temp.path().join("repo");
        write_skill(&repo.join("skills"), "draft", "# draft\n");
        let expected = repo.join("skills").join("draft");
        let root = temp.path().join("runtime");
        fs::create_dir_all(&root).unwrap();
        let target = root.join("draft");

        assert_eq!(classify_link_status(&expected, &target), LinkStatus::Missing);
        std::os::unix::fs::symlink(&expected, &target).unwrap();
        assert_eq!(classify_link_status(&expected, &target), LinkStatus::Linked);

        fs::remove_file(&target).unwrap();
        std::os::unix::fs::symlink(temp.path().join("missing"), &target).unwrap();
        assert_eq!(
            classify_link_status(&expected, &target),
            LinkStatus::BrokenLink
        );

        fs::remove_file(&target).unwrap();
        let other = temp.path().join("other");
        fs::create_dir_all(&other).unwrap();
        std::os::unix::fs::symlink(&other, &target).unwrap();
        assert_eq!(classify_link_status(&expected, &target), LinkStatus::WrongLink);

        fs::remove_file(&target).unwrap();
        fs::create_dir_all(&target).unwrap();
        assert_eq!(
            classify_link_status(&expected, &target),
            LinkStatus::ConflictDir
        );
    }

    #[test]
    fn computes_project_and_global_targets() {
        let project = PathBuf::from("/tmp/project");
        let global = target_for(Path::new("/repo"), AgentId::Codex, Scope::Global, "draft");
        assert!(global.skill_path.ends_with(".codex/skills/draft"));
        let gemini_global = target_for(
            Path::new("/repo"),
            AgentId::Gemini,
            Scope::Global,
            "draft",
        );
        assert!(gemini_global.skill_path.ends_with(".gemini/skills/draft"));
        let project_target = target_for(
            Path::new("/repo"),
            AgentId::Claude,
            Scope::Project(project.clone()),
            "draft",
        );
        assert_eq!(
            project_target.skill_path,
            project.join(".claude/skills/draft")
        );
        let gemini_project = target_for(
            Path::new("/repo"),
            AgentId::Gemini,
            Scope::Project(project.clone()),
            "draft",
        );
        assert_eq!(
            gemini_project.skill_path,
            project.join(".gemini/skills/draft")
        );
    }

    #[test]
    fn root_file_is_conflict() {
        let temp = TempDir::new("root-conflict");
        let root = temp.path().join(".codex").join("skills");
        fs::create_dir_all(root.parent().unwrap()).unwrap();
        fs::write(&root, "").unwrap();

        assert_eq!(classify_root_status(&root), RootStatus::ConflictFile);
    }
}
