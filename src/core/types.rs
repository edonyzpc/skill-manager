use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skill {
    pub id: String,
    pub path: PathBuf,
    pub name: String,
    pub description: String,
    pub metadata: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AgentId {
    Codex,
    Claude,
    Gemini,
}

impl AgentId {
    pub const ALL: [AgentId; 3] = [
        AgentId::Codex,
        AgentId::Claude,
        AgentId::Gemini,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            AgentId::Codex => "codex",
            AgentId::Claude => "claude",
            AgentId::Gemini => "gemini",
        }
    }

    pub fn root_dir_name(self) -> &'static str {
        match self {
            AgentId::Codex => ".codex",
            AgentId::Claude => ".claude",
            AgentId::Gemini => ".gemini",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            AgentId::Codex => "Codex",
            AgentId::Claude => "Claude",
            AgentId::Gemini => "Gemini",
        }
    }
}

impl fmt::Display for AgentId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scope {
    Global,
    Project(PathBuf),
}

impl Scope {
    pub fn label(&self) -> String {
        match self {
            Scope::Global => "global".to_string(),
            Scope::Project(path) => format!("project: {}", path.display()),
        }
    }

    pub fn short_label(&self) -> &'static str {
        match self {
            Scope::Global => "global",
            Scope::Project(_) => "project",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub agent: AgentId,
    pub scope: Scope,
    pub root: PathBuf,
    pub skill_path: PathBuf,
}

impl Target {
    pub fn label(&self) -> String {
        format!("{} {}", self.agent.label(), self.scope.short_label())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RootStatus {
    Ready,
    Missing,
    BrokenLink,
    ConflictFile,
    ConflictDir,
    ConflictOther,
}

impl RootStatus {
    pub fn is_usable(self) -> bool {
        matches!(self, RootStatus::Ready | RootStatus::Missing)
    }

    pub fn label(self) -> &'static str {
        match self {
            RootStatus::Ready => "ready",
            RootStatus::Missing => "missing",
            RootStatus::BrokenLink => "broken-link",
            RootStatus::ConflictFile => "conflict-file",
            RootStatus::ConflictDir => "conflict-dir",
            RootStatus::ConflictOther => "conflict-other",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkStatus {
    Linked,
    Missing,
    BrokenLink,
    WrongLink,
    ConflictFile,
    ConflictDir,
    External,
    ConflictOther,
}

impl LinkStatus {
    pub fn label(self) -> &'static str {
        match self {
            LinkStatus::Linked => "linked",
            LinkStatus::Missing => "missing",
            LinkStatus::BrokenLink => "broken-link",
            LinkStatus::WrongLink => "wrong-link",
            LinkStatus::ConflictFile => "conflict-file",
            LinkStatus::ConflictDir => "conflict-dir",
            LinkStatus::External => "external",
            LinkStatus::ConflictOther => "conflict-other",
        }
    }

    pub fn is_problem(self) -> bool {
        !matches!(self, LinkStatus::Linked | LinkStatus::Missing | LinkStatus::External)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetRecord {
    pub skill_id: String,
    pub target: Target,
    pub status: LinkStatus,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RootRecord {
    pub agent: AgentId,
    pub scope: Scope,
    pub root: PathBuf,
    pub status: RootStatus,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternalSkill {
    pub agent: AgentId,
    pub scope: Scope,
    pub name: String,
    pub path: PathBuf,
    pub status: LinkStatus,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoSnapshot {
    pub repo_path: PathBuf,
    pub project_path: Option<PathBuf>,
    pub skills: Vec<Skill>,
    pub roots: Vec<RootRecord>,
    pub targets: Vec<TargetRecord>,
    pub external_skills: Vec<ExternalSkill>,
    pub git_status: Option<crate::core::git::GitStatus>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportPlan {
    pub source_skill: PathBuf,
    pub destination_skill: PathBuf,
    pub backup_path: PathBuf,
    pub target_link: PathBuf,
}
