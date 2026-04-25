use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};

use super::types::Skill;

pub fn validate_skill_name(name: &str) -> Result<()> {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        bail!("Skill name cannot be empty");
    };
    if !first.is_ascii_alphanumeric() {
        bail!("Skill name must start with an ASCII letter or number: {name}");
    }
    if !chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-')) {
        bail!("Skill name must match ^[A-Za-z0-9][A-Za-z0-9._-]*$: {name}");
    }
    Ok(())
}

pub fn skills_dir(repo_path: &Path) -> PathBuf {
    repo_path.join("skills")
}

pub fn skill_dir(repo_path: &Path, skill_id: &str) -> PathBuf {
    skills_dir(repo_path).join(skill_id)
}

pub fn scan_repo(repo_path: &Path) -> Result<Vec<Skill>> {
    let root = skills_dir(repo_path);
    if !root.is_dir() {
        bail!(
            "Repository root must contain a skills/ directory: {}",
            repo_path.display()
        );
    }

    let mut skills = Vec::new();
    for entry in fs::read_dir(&root).with_context(|| format!("Reading {}", root.display()))? {
        let entry = entry?;
        let path = entry.path();
        if !entry.file_type()?.is_dir() {
            continue;
        }
        let id = entry.file_name().to_string_lossy().to_string();
        if validate_skill_name(&id).is_err() {
            continue;
        }
        let document = path.join("SKILL.md");
        if !document.is_file() {
            continue;
        }
        let body = fs::read_to_string(&document)
            .with_context(|| format!("Reading {}", document.display()))?;
        let (metadata, _) = parse_skill_document(&body);
        let name = metadata
            .get("name")
            .filter(|value| !value.trim().is_empty())
            .cloned()
            .unwrap_or_else(|| id.clone());
        let description = metadata
            .get("description")
            .map(|value| value.trim().to_string())
            .unwrap_or_default();
        skills.push(Skill {
            id,
            path,
            name,
            description,
            metadata,
        });
    }

    skills.sort_by(|left, right| left.id.cmp(&right.id));
    Ok(skills)
}

pub fn parse_skill_document(body: &str) -> (BTreeMap<String, String>, String) {
    let mut metadata = BTreeMap::new();
    let normalized = body.strip_prefix('\u{feff}').unwrap_or(body);
    if !(normalized.starts_with("---\n") || normalized.starts_with("---\r\n")) {
        return (metadata, normalized.to_string());
    }

    let line_ending = if normalized.starts_with("---\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let mut offset = 3 + line_ending.len();
    let mut meta_lines = Vec::new();
    for line in normalized[offset..].split_inclusive(line_ending) {
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed == "---" {
            offset += line.len();
            for meta_line in meta_lines {
                parse_front_matter_line(meta_line, &mut metadata);
            }
            return (metadata, normalized[offset..].to_string());
        }
        meta_lines.push(trimmed.to_string());
        offset += line.len();
    }

    (BTreeMap::new(), normalized.to_string())
}

fn parse_front_matter_line(line: String, metadata: &mut BTreeMap<String, String>) {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return;
    }
    let Some((key, value)) = trimmed.split_once(':') else {
        return;
    };
    let key = key.trim();
    if key.is_empty() {
        return;
    }
    let value = value.trim().trim_matches('"').trim_matches('\'').to_string();
    metadata.insert(key.to_string(), value);
}

pub fn ensure_repo(repo_path: &Path) -> Result<()> {
    if !repo_path.is_dir() {
        return Err(anyhow!("Repo path is not a directory: {}", repo_path.display()));
    }
    if !skills_dir(repo_path).is_dir() {
        return Err(anyhow!(
            "Repo path does not contain skills/: {}",
            repo_path.display()
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_skill_name() {
        assert!(validate_skill_name("create-commit").is_ok());
        assert!(validate_skill_name("A_1.2").is_ok());
        assert!(validate_skill_name("").is_err());
        assert!(validate_skill_name("-bad").is_err());
        assert!(validate_skill_name("bad/name").is_err());
        assert!(validate_skill_name("技能").is_err());
    }

    #[test]
    fn parses_front_matter_and_body() {
        let (metadata, body) = parse_skill_document(
            "---\nname: create-commit\ndescription: Make commits\n---\n# Body\n",
        );
        assert_eq!(metadata.get("name").unwrap(), "create-commit");
        assert_eq!(metadata.get("description").unwrap(), "Make commits");
        assert_eq!(body, "# Body\n");
    }

    #[test]
    fn parse_without_front_matter_is_body_only() {
        let (metadata, body) = parse_skill_document("# Body\n");
        assert!(metadata.is_empty());
        assert_eq!(body, "# Body\n");
    }

    #[test]
    fn scans_only_skill_directories_and_keeps_skill_path() {
        let temp = crate::core::test_support::TempDir::new("scan-repo");
        let repo = temp.path().join("repo");
        fs::create_dir_all(repo.join("skills/draft/assets")).unwrap();
        fs::write(
            repo.join("skills/draft/SKILL.md"),
            "---\nname: Draft\ndescription: Write drafts\n---\n",
        )
        .unwrap();
        fs::create_dir_all(repo.join("skills/not-a-skill")).unwrap();
        fs::write(repo.join("skills/file.txt"), "ignored").unwrap();

        let skills = scan_repo(&repo).unwrap();

        assert_eq!(skills.len(), 1);
        assert_eq!(skills[0].id, "draft");
        assert!(skills[0].path.join("assets").is_dir());
        assert_eq!(skills[0].name, "Draft");
    }
}
