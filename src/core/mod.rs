pub mod git;
pub mod import;
pub mod ops;
pub mod repo;
pub mod state;
pub mod targets;
pub mod types;

#[cfg(test)]
pub mod test_support;

pub use git::{GitStatus, SkillChange, read_git_diff, read_git_status};
pub use import::{ImportConflict, ImportOutcome, import_project_skill};
pub use ops::{create_skill, disable_skill, enable_skill, open_skill_editor, repair_symlink};
pub use repo::{ensure_repo, parse_skill_document, scan_repo, validate_skill_name};
pub use state::{read_recent_repo, remember_repo};
pub use targets::{
    agent_roots, classify_link_status, external_runtime_skills, scan_snapshot, scan_targets,
    target_for,
};
pub use types::*;
