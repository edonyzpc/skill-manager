use std::fs;
use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result, bail};

use super::repo::{skill_dir, validate_skill_name};
use super::targets::{classify_link_status, ensure_root};
use super::types::{LinkStatus, Target};

pub fn enable_skill(repo_path: &Path, skill_id: &str, target: &Target) -> Result<LinkStatus> {
    validate_skill_name(skill_id)?;
    let expected = skill_dir(repo_path, skill_id);
    if !expected.join("SKILL.md").is_file() {
        bail!("Repo skill does not exist: {}", expected.display());
    }
    ensure_root(&target.root)?;

    match classify_link_status(&expected, &target.skill_path) {
        LinkStatus::Linked => Ok(LinkStatus::Linked),
        LinkStatus::Missing => {
            create_dir_symlink(&expected, &target.skill_path).with_context(|| {
                format!(
                    "Linking {} -> {}",
                    target.skill_path.display(),
                    expected.display()
                )
            })?;
            Ok(LinkStatus::Linked)
        }
        status => bail!(
            "Target is not safe to overwrite ({}): {}",
            status.label(),
            target.skill_path.display()
        ),
    }
}

pub fn disable_skill(repo_path: &Path, skill_id: &str, target: &Target) -> Result<LinkStatus> {
    validate_skill_name(skill_id)?;
    let expected = skill_dir(repo_path, skill_id);
    match classify_link_status(&expected, &target.skill_path) {
        LinkStatus::Linked => {
            fs::remove_file(&target.skill_path)
                .with_context(|| format!("Removing {}", target.skill_path.display()))?;
            Ok(LinkStatus::Missing)
        }
        LinkStatus::Missing => Ok(LinkStatus::Missing),
        status => bail!(
            "Refusing to disable non-managed path ({}): {}",
            status.label(),
            target.skill_path.display()
        ),
    }
}

pub fn repair_symlink(repo_path: &Path, skill_id: &str, target: &Target) -> Result<LinkStatus> {
    validate_skill_name(skill_id)?;
    let expected = skill_dir(repo_path, skill_id);
    match classify_link_status(&expected, &target.skill_path) {
        LinkStatus::BrokenLink | LinkStatus::WrongLink => {
            let metadata = fs::symlink_metadata(&target.skill_path)
                .with_context(|| format!("Reading {}", target.skill_path.display()))?;
            if !metadata.file_type().is_symlink() {
                bail!("Repair only removes broken or wrong symlinks");
            }
            fs::remove_file(&target.skill_path)
                .with_context(|| format!("Removing {}", target.skill_path.display()))?;
            enable_skill(repo_path, skill_id, target)
        }
        LinkStatus::Missing | LinkStatus::Linked => enable_skill(repo_path, skill_id, target),
        status => bail!(
            "Repair cannot overwrite real paths ({}): {}",
            status.label(),
            target.skill_path.display()
        ),
    }
}

pub fn create_skill(
    repo_path: &Path,
    name: &str,
    description: &str,
    enable_targets: &[Target],
) -> Result<()> {
    validate_skill_name(name)?;
    let path = skill_dir(repo_path, name);
    if path.exists() {
        bail!("Skill already exists: {}", path.display());
    }
    fs::create_dir_all(&path).with_context(|| format!("Creating {}", path.display()))?;
    let document = format!(
        "---\nname: {name}\ndescription: {description}\n---\n\n# {name}\n\n## Workflow\n\n"
    );
    fs::write(path.join("SKILL.md"), document)
        .with_context(|| format!("Writing {}", path.join("SKILL.md").display()))?;
    for target in enable_targets {
        enable_skill(repo_path, name, target)?;
    }
    Ok(())
}

pub fn open_skill_editor(repo_path: &Path, skill_id: &str) -> Result<()> {
    validate_skill_name(skill_id)?;
    let document = skill_dir(repo_path, skill_id).join("SKILL.md");
    if !document.is_file() {
        bail!("Skill document does not exist: {}", document.display());
    }
    let editor = std::env::var("EDITOR").unwrap_or_else(|_| "vi".to_string());
    let status = Command::new(&editor)
        .arg(&document)
        .status()
        .with_context(|| format!("Launching editor {editor}"))?;
    if status.success() {
        Ok(())
    } else {
        bail!("Editor exited with status {status}");
    }
}

#[cfg(unix)]
fn create_dir_symlink(source: &Path, target: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(source, target)
}

#[cfg(not(unix))]
fn create_dir_symlink(_source: &Path, _target: &Path) -> std::io::Result<()> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "Skill Manager only creates runtime symlinks on Unix-like systems",
    ))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use crate::core::targets::target_for;
    use crate::core::test_support::{TempDir, use_test_home, write_skill};
    use crate::core::types::{AgentId, Scope};

    use super::*;

    #[cfg(unix)]
    #[test]
    fn enable_and_disable_only_managed_symlinks() {
        let temp = TempDir::new("enable-disable");
        let home = temp.path().join("home");
        let _home = use_test_home(home);
        let repo = temp.path().join("repo");
        write_skill(&repo.join("skills"), "draft", "# draft\n");
        let target = target_for(&repo, AgentId::Codex, Scope::Global, "draft");

        enable_skill(&repo, "draft", &target).unwrap();
        assert_eq!(
            fs::read_link(&target.skill_path).unwrap(),
            repo.join("skills").join("draft")
        );
        disable_skill(&repo, "draft", &target).unwrap();
        assert!(!target.skill_path.exists());

        fs::create_dir_all(&target.skill_path).unwrap();
        assert!(disable_skill(&repo, "draft", &target).is_err());
    }

    #[test]
    fn create_skill_writes_front_matter() {
        let temp = TempDir::new("create-skill");
        let repo = temp.path().join("repo");
        fs::create_dir_all(repo.join("skills")).unwrap();
        create_skill(&repo, "new-skill", "A new skill", &[]).unwrap();
        let body = fs::read_to_string(repo.join("skills/new-skill/SKILL.md")).unwrap();
        assert!(body.contains("name: new-skill"));
        assert!(body.contains("description: A new skill"));
    }
}
