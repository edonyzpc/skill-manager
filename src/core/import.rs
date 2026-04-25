use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use super::repo::{skill_dir, validate_skill_name};
use super::state::backup_root;
use super::targets::canonical_paths_equal;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportOutcome {
    pub source_skill: PathBuf,
    pub destination_skill: PathBuf,
    pub backup_path: Option<PathBuf>,
    pub linked: bool,
    pub copied: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportConflict {
    InvalidSource(String),
    NameConflict {
        requested_name: String,
        destination_skill: PathBuf,
    },
    Io(String),
}

impl fmt::Display for ImportConflict {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ImportConflict::InvalidSource(message) => f.write_str(message),
            ImportConflict::NameConflict {
                requested_name,
                destination_skill,
            } => write!(
                f,
                "Repo already has a different skill named {requested_name}: {}",
                destination_skill.display()
            ),
            ImportConflict::Io(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for ImportConflict {}

impl From<io::Error> for ImportConflict {
    fn from(error: io::Error) -> Self {
        ImportConflict::Io(error.to_string())
    }
}

pub fn import_project_skill(
    repo_path: &Path,
    source_skill: &Path,
    new_name: Option<&str>,
) -> Result<ImportOutcome, ImportConflict> {
    let source_name = source_skill
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| ImportConflict::InvalidSource("Source skill has no name".to_string()))?;
    let target_name = new_name.unwrap_or(source_name);
    validate_skill_name(target_name).map_err(|error| ImportConflict::InvalidSource(error.to_string()))?;

    if !source_skill.join("SKILL.md").is_file() {
        return Err(ImportConflict::InvalidSource(format!(
            "Source skill must contain SKILL.md: {}",
            source_skill.display()
        )));
    }

    let destination = skill_dir(repo_path, target_name);
    if canonical_paths_equal(source_skill, &destination) {
        return Ok(ImportOutcome {
            source_skill: source_skill.to_path_buf(),
            destination_skill: destination,
            backup_path: None,
            linked: true,
            copied: false,
        });
    }

    let mut copied = false;
    if destination.exists() {
        if !directories_equal(source_skill, &destination).map_err(ImportConflict::from)? {
            return Err(ImportConflict::NameConflict {
                requested_name: target_name.to_string(),
                destination_skill: destination,
            });
        }
    } else {
        copy_skill_dir(source_skill, &destination).map_err(ImportConflict::from)?;
        copied = true;
    }

    let backup = backup_destination(source_skill, target_name);
    replace_source_with_repo_link(source_skill, &destination, &backup).map_err(ImportConflict::from)?;

    Ok(ImportOutcome {
        source_skill: source_skill.to_path_buf(),
        destination_skill: destination,
        backup_path: Some(backup),
        linked: true,
        copied,
    })
}

fn backup_destination(source_skill: &Path, skill_name: &str) -> PathBuf {
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or(0);
    backup_root()
        .join(timestamp.to_string())
        .join(skill_name)
        .join(source_skill.file_name().unwrap_or_default())
}

fn replace_source_with_repo_link(source: &Path, destination: &Path, backup: &Path) -> io::Result<()> {
    if let Some(parent) = backup.parent() {
        fs::create_dir_all(parent)?;
    }
    copy_skill_dir(source, backup)?;
    remove_path(source)?;
    if let Err(error) = create_dir_symlink(destination, source) {
        let _ = restore_backup(backup, source);
        return Err(error);
    }
    Ok(())
}

fn restore_backup(backup: &Path, source: &Path) -> io::Result<()> {
    if source.exists() {
        remove_path(source)?;
    }
    copy_skill_dir(backup, source)
}

fn copy_skill_dir(source: &Path, destination: &Path) -> io::Result<()> {
    let metadata = fs::symlink_metadata(source)?;
    if metadata.file_type().is_symlink() {
        let target = fs::read_link(source)?;
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent)?;
        }
        return create_dir_symlink(&target, destination);
    }
    if metadata.is_file() {
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(source, destination)?;
        return Ok(());
    }
    fs::create_dir_all(destination)?;
    let mut entries = fs::read_dir(source)?.collect::<Result<Vec<_>, _>>()?;
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let source_path = entry.path();
        let destination_path = destination.join(entry.file_name());
        copy_skill_dir(&source_path, &destination_path)?;
    }
    Ok(())
}

fn remove_path(path: &Path) -> io::Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    if metadata.file_type().is_symlink() || metadata.is_file() {
        fs::remove_file(path)
    } else {
        fs::remove_dir_all(path)
    }
}

fn directories_equal(left: &Path, right: &Path) -> io::Result<bool> {
    let left_meta = fs::symlink_metadata(left)?;
    let right_meta = fs::symlink_metadata(right)?;
    let left_type = left_meta.file_type();
    let right_type = right_meta.file_type();

    if left_type.is_symlink() || right_type.is_symlink() {
        return Ok(left_type.is_symlink()
            && right_type.is_symlink()
            && fs::read_link(left)? == fs::read_link(right)?);
    }
    if left_meta.is_file() || right_meta.is_file() {
        return Ok(left_meta.is_file() && right_meta.is_file() && fs::read(left)? == fs::read(right)?);
    }
    if !(left_meta.is_dir() && right_meta.is_dir()) {
        return Ok(false);
    }

    let mut left_entries = fs::read_dir(left)?.collect::<Result<Vec<_>, _>>()?;
    let mut right_entries = fs::read_dir(right)?.collect::<Result<Vec<_>, _>>()?;
    left_entries.sort_by_key(|entry| entry.file_name());
    right_entries.sort_by_key(|entry| entry.file_name());
    if left_entries.len() != right_entries.len() {
        return Ok(false);
    }
    for (left_entry, right_entry) in left_entries.iter().zip(right_entries.iter()) {
        if left_entry.file_name() != right_entry.file_name() {
            return Ok(false);
        }
        if !directories_equal(&left_entry.path(), &right_entry.path())? {
            return Ok(false);
        }
    }
    Ok(true)
}

#[cfg(unix)]
fn create_dir_symlink(source: &Path, target: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(source, target)
}

#[cfg(not(unix))]
fn create_dir_symlink(_source: &Path, _target: &Path) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "Skill Manager only creates runtime symlinks on Unix-like systems",
    ))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use crate::core::test_support::{TempDir, use_test_home, write_skill};

    use super::*;

    #[cfg(unix)]
    #[test]
    fn imports_project_skill_and_replaces_source_with_link() {
        let temp = TempDir::new("import-project");
        let _home = use_test_home(temp.path().join("home"));
        let repo = temp.path().join("repo");
        let project = temp.path().join("project");
        let source_root = project.join(".codex/skills");
        write_skill(&source_root, "project-skill", "# project\n");
        fs::write(source_root.join("project-skill/notes.md"), "notes").unwrap();

        let outcome =
            import_project_skill(&repo, &source_root.join("project-skill"), None).unwrap();

        assert!(outcome.copied);
        assert!(repo.join("skills/project-skill/notes.md").is_file());
        assert_eq!(
            fs::read_link(source_root.join("project-skill")).unwrap(),
            repo.join("skills/project-skill")
        );
        assert!(outcome.backup_path.unwrap().join("SKILL.md").is_file());
    }

    #[cfg(unix)]
    #[test]
    fn links_existing_identical_skill() {
        let temp = TempDir::new("import-identical");
        let _home = use_test_home(temp.path().join("home"));
        let repo = temp.path().join("repo");
        let project = temp.path().join("project");
        let source_root = project.join(".claude/skills");
        write_skill(&repo.join("skills"), "shared", "# shared\n");
        write_skill(&source_root, "shared", "# shared\n");

        let outcome = import_project_skill(&repo, &source_root.join("shared"), None).unwrap();
        assert!(!outcome.copied);
        assert_eq!(
            fs::read_link(source_root.join("shared")).unwrap(),
            repo.join("skills/shared")
        );
    }

    #[test]
    fn rejects_same_name_different_content() {
        let temp = TempDir::new("import-conflict");
        let repo = temp.path().join("repo");
        let project = temp.path().join("project");
        let source_root = project.join(".codex/skills");
        write_skill(&repo.join("skills"), "shared", "# repo\n");
        write_skill(&source_root, "shared", "# project\n");

        let error = import_project_skill(&repo, &source_root.join("shared"), None).unwrap_err();
        assert!(matches!(error, ImportConflict::NameConflict { .. }));
        assert!(source_root.join("shared").is_dir());
    }
}
