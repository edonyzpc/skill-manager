use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::core::{
    AgentId, ImportConflict, LinkStatus, RepoSnapshot, Scope, TargetRecord, create_skill,
    disable_skill, enable_skill, ensure_repo, import_project_skill, open_skill_editor,
    read_git_diff, read_recent_repo, remember_repo, repair_symlink, scan_snapshot, target_for,
    validate_skill_name,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Skills,
    Project,
    Health,
    Changes,
}

impl View {
    pub fn label(self) -> &'static str {
        match self {
            View::Skills => "Skills",
            View::Project => "Project",
            View::Health => "Health",
            View::Changes => "Changes",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InputMode {
    Normal,
    RepoPath,
    ProjectPath,
    Search,
    NewName,
    NewDescription { name: String },
    ImportName,
    ImportRename { source: PathBuf },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    OpenEditor(String),
}

#[derive(Debug, Clone)]
pub struct App {
    pub repo_path: Option<PathBuf>,
    pub project_path: Option<PathBuf>,
    pub snapshot: Option<RepoSnapshot>,
    pub view: View,
    pub input_mode: InputMode,
    pub input: String,
    pub search: String,
    pub message: String,
    pub selected_skill: usize,
    pub selected_target: usize,
    pub selected_health: usize,
    pub project_candidates: Vec<PathBuf>,
    pub selected_project_candidate: usize,
    pub diff: String,
    pub should_quit: bool,
}

impl App {
    pub fn new() -> Self {
        Self {
            repo_path: None,
            project_path: None,
            snapshot: None,
            view: View::Skills,
            input_mode: InputMode::Normal,
            input: String::new(),
            search: String::new(),
            message: "Open a skill repo to begin.".to_string(),
            selected_skill: 0,
            selected_target: 0,
            selected_health: 0,
            project_candidates: Vec::new(),
            selected_project_candidate: 0,
            diff: String::new(),
            should_quit: false,
        }
    }

    pub fn bootstrap(&mut self) {
        let current = std::env::current_dir().ok();
        let candidates = [
            current,
            read_recent_repo(),
            Some(PathBuf::from("/mnt/code/eddie-skills")),
        ];
        for candidate in candidates.into_iter().flatten() {
            if candidate.join("skills").is_dir() && self.open_repo(candidate).is_ok() {
                return;
            }
        }
        self.input_mode = InputMode::RepoPath;
        self.input.clear();
    }

    pub fn open_repo(&mut self, path: PathBuf) -> Result<()> {
        ensure_repo(&path)?;
        self.repo_path = Some(path.clone());
        let remember_error = remember_repo(&path).err();
        self.selected_skill = 0;
        self.selected_target = 0;
        self.refresh();
        self.message = if let Some(error) = remember_error {
            format!("Opened {} (recent repo not saved: {error})", path.display())
        } else {
            format!("Opened {}", path.display())
        };
        Ok(())
    }

    pub fn refresh(&mut self) {
        let Some(repo_path) = self.repo_path.clone() else {
            self.snapshot = None;
            return;
        };
        match scan_snapshot(&repo_path, self.project_path.as_deref()) {
            Ok(snapshot) => {
                self.snapshot = Some(snapshot);
                self.clamp_selection();
            }
            Err(error) => {
                self.message = format!("Refresh failed: {error}");
            }
        }
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> Result<Option<Action>> {
        if !matches!(self.input_mode, InputMode::Normal) {
            return self.handle_input_key(key);
        }

        match key.code {
            KeyCode::Char('q') | KeyCode::Esc => self.should_quit = true,
            KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.should_quit = true;
            }
            KeyCode::Char('1') => self.view = View::Skills,
            KeyCode::Char('2') => self.view = View::Project,
            KeyCode::Char('3') => self.view = View::Health,
            KeyCode::Char('4') => self.view = View::Changes,
            KeyCode::Tab => self.next_view(),
            KeyCode::BackTab => self.previous_view(),
            KeyCode::Up | KeyCode::Char('k') => self.move_up(),
            KeyCode::Down | KeyCode::Char('j') => self.move_down(),
            KeyCode::Left | KeyCode::Char('h') => self.move_target_left(),
            KeyCode::Right | KeyCode::Char('l') => self.move_target_right(),
            KeyCode::Char(' ') => self.toggle_selected_target(),
            KeyCode::Char('/') => {
                self.input_mode = InputMode::Search;
                self.input = self.search.clone();
            }
            KeyCode::Char('o') => {
                self.input_mode = InputMode::RepoPath;
                self.input = self
                    .repo_path
                    .as_ref()
                    .map(|path| path.display().to_string())
                    .unwrap_or_default();
            }
            KeyCode::Char('p') => {
                self.input_mode = InputMode::ProjectPath;
                self.input = self
                    .project_path
                    .as_ref()
                    .map(|path| path.display().to_string())
                    .unwrap_or_default();
                self.update_project_candidates();
                self.message = "Enter a project path, or type @query to search directories."
                    .to_string();
            }
            KeyCode::Char('@') => {
                self.input_mode = InputMode::ProjectPath;
                self.input = "@".to_string();
                self.update_project_candidates();
                self.message = "Project directory search is active.".to_string();
            }
            KeyCode::Char('n') => {
                self.input_mode = InputMode::NewName;
                self.input.clear();
            }
            KeyCode::Char('i') => {
                self.input_mode = InputMode::ImportName;
                self.input.clear();
                self.message = "Enter a project skill name or source path.".to_string();
            }
            KeyCode::Char('e') => {
                if let Some(skill_id) = self.selected_skill_id() {
                    return Ok(Some(Action::OpenEditor(skill_id)));
                }
            }
            KeyCode::Char('d') => {
                self.load_selected_diff();
                self.view = View::Changes;
            }
            KeyCode::Char('D') => {
                self.load_repo_diff();
                self.view = View::Changes;
            }
            KeyCode::Char('r') => self.repair_selected_health_issue(),
            _ => {}
        }
        Ok(None)
    }

    pub fn open_editor(&self, skill_id: &str) -> Result<()> {
        let repo_path = self
            .repo_path
            .as_deref()
            .context("No repository is open")?;
        open_skill_editor(repo_path, skill_id)
    }

    pub fn filtered_skill_indices(&self) -> Vec<usize> {
        let Some(snapshot) = &self.snapshot else {
            return Vec::new();
        };
        let needle = self.search.trim().to_lowercase();
        snapshot
            .skills
            .iter()
            .enumerate()
            .filter_map(|(index, skill)| {
                if needle.is_empty()
                    || skill.id.to_lowercase().contains(&needle)
                    || skill.name.to_lowercase().contains(&needle)
                    || skill.description.to_lowercase().contains(&needle)
                {
                    Some(index)
                } else {
                    None
                }
            })
            .collect()
    }

    pub fn selected_skill_id(&self) -> Option<String> {
        let snapshot = self.snapshot.as_ref()?;
        let indices = self.filtered_skill_indices();
        let index = *indices.get(self.selected_skill)?;
        Some(snapshot.skills.get(index)?.id.clone())
    }

    pub fn target_records_for_skill(&self, skill_id: &str) -> Vec<TargetRecord> {
        let mut records = self
            .snapshot
            .as_ref()
            .map(|snapshot| {
                snapshot
                    .targets
                    .iter()
                    .filter(|record| record.skill_id == skill_id)
                    .cloned()
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        records.sort_by_key(|record| target_order(record));
        records
    }

    pub fn health_issues(&self) -> Vec<HealthIssue> {
        let mut issues = Vec::new();
        let Some(snapshot) = &self.snapshot else {
            return issues;
        };
        for root in &snapshot.roots {
            if !root.status.is_usable() {
                issues.push(HealthIssue {
                    label: format!(
                        "{} {} root {} at {}",
                        root.agent.label(),
                        root.scope.short_label(),
                        root.status.label(),
                        root.root.display()
                    ),
                    target: None,
                });
            }
        }
        for target in &snapshot.targets {
            if target.status.is_problem() {
                issues.push(HealthIssue {
                    label: format!(
                        "{} -> {} ({})",
                        target.skill_id,
                        target.target.skill_path.display(),
                        target.status.label()
                    ),
                    target: Some(target.clone()),
                });
            }
        }
        for external in &snapshot.external_skills {
            if external.status == LinkStatus::BrokenLink {
                issues.push(HealthIssue {
                    label: format!(
                        "external {} {} {} is broken at {}",
                        external.agent.label(),
                        external.scope.short_label(),
                        external.name,
                        external.path.display()
                    ),
                    target: None,
                });
            }
        }
        issues
    }

    pub fn project_lookup_active(&self) -> bool {
        matches!(self.input_mode, InputMode::ProjectPath)
            && self.input.trim_start().starts_with('@')
    }

    pub fn project_lookup_query(&self) -> String {
        self.input
            .trim_start()
            .strip_prefix('@')
            .unwrap_or("")
            .trim()
            .to_string()
    }

    fn handle_input_key(&mut self, key: KeyEvent) -> Result<Option<Action>> {
        if self.project_lookup_active() {
            match key.code {
                KeyCode::Up => {
                    self.selected_project_candidate = previous_index(
                        self.selected_project_candidate,
                        self.project_candidates.len(),
                    );
                    return Ok(None);
                }
                KeyCode::Down => {
                    self.selected_project_candidate = next_index(
                        self.selected_project_candidate,
                        self.project_candidates.len(),
                    );
                    return Ok(None);
                }
                _ => {}
            }
        }

        match key.code {
            KeyCode::Esc => {
                self.input_mode = InputMode::Normal;
                self.input.clear();
                self.clear_project_candidates();
            }
            KeyCode::Enter => return self.submit_input(),
            KeyCode::Backspace => {
                self.input.pop();
                self.update_project_candidates();
            }
            KeyCode::Char(c) => {
                if !key.modifiers.contains(KeyModifiers::CONTROL) {
                    self.input.push(c);
                    self.update_project_candidates();
                }
            }
            _ => {}
        }
        Ok(None)
    }

    fn submit_input(&mut self) -> Result<Option<Action>> {
        let value = self.input.trim().to_string();
        match std::mem::replace(&mut self.input_mode, InputMode::Normal) {
            InputMode::RepoPath => {
                if value.is_empty() {
                    self.message = "Repo path cannot be empty.".to_string();
                } else if let Err(error) = self.open_repo(expand_tilde(&value)) {
                    self.message = format!("Open repo failed: {error}");
                    self.input_mode = InputMode::RepoPath;
                }
            }
            InputMode::ProjectPath => {
                if value.starts_with('@') {
                    if let Some(path) = self
                        .project_candidates
                        .get(self.selected_project_candidate)
                        .cloned()
                    {
                        self.set_project_path(path);
                    } else {
                        self.message = format!(
                            "No directory matches @{}.",
                            value.strip_prefix('@').unwrap_or("").trim()
                        );
                        self.input_mode = InputMode::ProjectPath;
                    }
                } else if value.is_empty() {
                    self.project_path = None;
                    self.message = "Project target cleared.".to_string();
                } else {
                    let path = expand_tilde(&value);
                    if path.is_dir() {
                        self.set_project_path(path);
                    } else {
                        self.message = format!("Project path is not a directory: {}", path.display());
                        self.input_mode = InputMode::ProjectPath;
                    }
                }
                self.refresh();
            }
            InputMode::Search => {
                self.search = value;
                self.selected_skill = 0;
                self.message = if self.search.is_empty() {
                    "Search cleared.".to_string()
                } else {
                    format!("Filtering skills by '{}'.", self.search)
                };
            }
            InputMode::NewName => {
                if let Err(error) = validate_skill_name(&value) {
                    self.message = error.to_string();
                    self.input_mode = InputMode::NewName;
                } else {
                    self.input_mode = InputMode::NewDescription { name: value };
                    self.input.clear();
                    self.message = "Enter a short description.".to_string();
                }
            }
            InputMode::NewDescription { name } => {
                let Some(repo_path) = self.repo_path.clone() else {
                    self.message = "Open a repo before creating skills.".to_string();
                    return Ok(None);
                };
                let enable_targets = self
                    .target_for_new_skill(&name)
                    .map(|target| vec![target])
                    .unwrap_or_default();
                match create_skill(&repo_path, &name, &value, &enable_targets) {
                    Ok(()) => {
                        self.refresh();
                        self.select_skill(&name);
                        self.message = format!("Created {name}; opening $EDITOR.");
                        self.input.clear();
                        return Ok(Some(Action::OpenEditor(name)));
                    }
                    Err(error) => {
                        self.message = format!("Create failed: {error}");
                        self.input_mode = InputMode::NewName;
                    }
                }
            }
            InputMode::ImportName => {
                if value.is_empty() {
                    self.message = "Import source cannot be empty.".to_string();
                } else if let Some(source) = self.resolve_import_source(&value) {
                    match self.import_source(&source, None) {
                        Ok(()) => {}
                        Err(ImportConflict::NameConflict { .. }) => {
                            self.input_mode = InputMode::ImportRename { source };
                            self.input.clear();
                            self.message =
                                "Repo has a different skill with that name. Enter a new name."
                                    .to_string();
                        }
                        Err(error) => self.message = format!("Import failed: {error}"),
                    }
                } else {
                    self.message = format!("Import source not found: {value}");
                    self.input_mode = InputMode::ImportName;
                }
            }
            InputMode::ImportRename { source } => {
                if let Err(error) = validate_skill_name(&value) {
                    self.message = error.to_string();
                    self.input_mode = InputMode::ImportRename { source };
                } else if let Err(error) = self.import_source(&source, Some(&value)) {
                    self.message = format!("Import failed: {error}");
                    self.input_mode = InputMode::ImportRename { source };
                }
            }
            InputMode::Normal => {}
        }
        self.input.clear();
        if !matches!(self.input_mode, InputMode::ProjectPath) {
            self.clear_project_candidates();
        }
        Ok(None)
    }

    fn set_project_path(&mut self, path: PathBuf) {
        self.project_path = Some(path.clone());
        self.message = format!("Project target set to {}", path.display());
        self.clear_project_candidates();
        self.refresh();
    }

    fn import_source(&mut self, source: &Path, new_name: Option<&str>) -> Result<(), ImportConflict> {
        let Some(repo_path) = self.repo_path.clone() else {
            self.message = "Open a repo before importing skills.".to_string();
            return Ok(());
        };
        let outcome = import_project_skill(&repo_path, source, new_name)?;
        self.refresh();
        if let Some(name) = outcome.destination_skill.file_name().and_then(|name| name.to_str()) {
            self.select_skill(name);
        }
        self.message = format!(
            "Imported {} -> {}",
            outcome.source_skill.display(),
            outcome.destination_skill.display()
        );
        Ok(())
    }

    fn resolve_import_source(&self, value: &str) -> Option<PathBuf> {
        let explicit = PathBuf::from(value);
        if explicit.join("SKILL.md").is_file() {
            return Some(explicit);
        }
        let project = self.project_path.as_ref()?;
        for agent in AgentId::ALL {
            let source = project.join(agent.root_dir_name()).join("skills").join(value);
            if source.join("SKILL.md").is_file() {
                return Some(source);
            }
        }
        None
    }

    fn update_project_candidates(&mut self) {
        if !self.project_lookup_active() {
            self.clear_project_candidates();
            return;
        }
        let query = self.project_lookup_query();
        self.project_candidates = self.find_project_directories(&query);
        self.selected_project_candidate = 0;
    }

    fn clear_project_candidates(&mut self) {
        self.project_candidates.clear();
        self.selected_project_candidate = 0;
    }

    fn find_project_directories(&self, query: &str) -> Vec<PathBuf> {
        const MAX_RESULTS: usize = 32;
        const MAX_DEPTH: usize = 4;

        if let Some(candidates) = path_like_candidates(query, MAX_RESULTS) {
            return candidates;
        }

        let query = query.to_lowercase();
        let roots = dedupe_paths(self.project_search_roots());

        let mut seen = HashSet::new();
        let mut results = Vec::new();
        let max_depth = if query.is_empty() { 1 } else { MAX_DEPTH };
        for root in roots {
            scan_directory_candidates(
                &root,
                &query,
                0,
                max_depth,
                MAX_RESULTS,
                &mut seen,
                &mut results,
            );
            if results.len() >= MAX_RESULTS {
                break;
            }
        }
        results.sort_by_key(|path| {
            (
                !looks_like_project(path),
                path.components().count(),
                path.display().to_string(),
            )
        });
        results.truncate(MAX_RESULTS);
        results
    }

    fn project_search_roots(&self) -> Vec<PathBuf> {
        let mut roots = Vec::new();
        if let Some(repo_path) = &self.repo_path {
            push_existing_dir(&mut roots, repo_path.clone());
            if let Some(parent) = repo_path.parent() {
                push_existing_dir(&mut roots, parent.to_path_buf());
            }
        }
        if let Some(project_path) = &self.project_path {
            push_existing_dir(&mut roots, project_path.clone());
            if let Some(parent) = project_path.parent() {
                push_existing_dir(&mut roots, parent.to_path_buf());
            }
        }
        if let Ok(current) = std::env::current_dir() {
            push_existing_dir(&mut roots, current.clone());
            if let Some(parent) = current.parent() {
                push_existing_dir(&mut roots, parent.to_path_buf());
            }
        }
        push_existing_dir(&mut roots, PathBuf::from("/mnt/code"));
        if let Ok(home) = std::env::var("HOME") {
            push_existing_dir(&mut roots, PathBuf::from(home));
        }
        roots
    }

    fn toggle_selected_target(&mut self) {
        let Some(repo_path) = self.repo_path.clone() else {
            self.message = "Open a repo first.".to_string();
            return;
        };
        let Some(record) = self.selected_target_record() else {
            self.message = "No target selected.".to_string();
            return;
        };
        let result = match record.status {
            LinkStatus::Linked => disable_skill(&repo_path, &record.skill_id, &record.target),
            LinkStatus::Missing => enable_skill(&repo_path, &record.skill_id, &record.target),
            status => {
                self.message = format!(
                    "Refusing to overwrite {} at {}.",
                    status.label(),
                    record.target.skill_path.display()
                );
                return;
            }
        };
        match result {
            Ok(status) => self.message = format!("{} is now {}.", record.skill_id, status.label()),
            Err(error) => self.message = format!("Link action failed: {error}"),
        }
        self.refresh();
    }

    fn repair_selected_health_issue(&mut self) {
        let Some(repo_path) = self.repo_path.clone() else {
            return;
        };
        let issues = self.health_issues();
        let Some(issue) = issues.get(self.selected_health) else {
            self.message = "No repairable health issue selected.".to_string();
            return;
        };
        let Some(record) = &issue.target else {
            self.message = "This issue needs manual review; no safe repair is available.".to_string();
            return;
        };
        match repair_symlink(&repo_path, &record.skill_id, &record.target) {
            Ok(status) => self.message = format!("Repaired {} ({})", record.skill_id, status.label()),
            Err(error) => self.message = format!("Repair failed: {error}"),
        }
        self.refresh();
    }

    fn load_selected_diff(&mut self) {
        let Some(repo_path) = self.repo_path.clone() else {
            return;
        };
        let skill_id = self.selected_skill_id();
        match read_git_diff(&repo_path, skill_id.as_deref()) {
            Ok(diff) => self.diff = diff,
            Err(error) => self.diff = format!("git diff unavailable: {error}\n"),
        }
    }

    fn load_repo_diff(&mut self) {
        let Some(repo_path) = self.repo_path.clone() else {
            return;
        };
        match read_git_diff(&repo_path, None) {
            Ok(diff) => self.diff = diff,
            Err(error) => self.diff = format!("git diff unavailable: {error}\n"),
        }
    }

    fn selected_target_record(&self) -> Option<TargetRecord> {
        let skill_id = self.selected_skill_id()?;
        self.target_records_for_skill(&skill_id)
            .get(self.selected_target)
            .cloned()
    }

    fn target_for_new_skill(&self, skill_id: &str) -> Option<crate::core::Target> {
        let repo_path = self.repo_path.as_deref()?;
        let target_index = self.selected_target;
        if target_index >= self.target_count() {
            return None;
        }
        let agent = AgentId::ALL.get(target_index % AgentId::ALL.len())?;
        let scope = if target_index < AgentId::ALL.len() {
            Scope::Global
        } else {
            Scope::Project(self.project_path.as_ref()?.clone())
        };
        Some(target_for(repo_path, *agent, scope, skill_id))
    }

    fn move_up(&mut self) {
        match self.view {
            View::Health => {
                self.selected_health =
                    previous_index(self.selected_health, self.health_issues().len());
            }
            _ => {
                self.selected_skill =
                    previous_index(self.selected_skill, self.filtered_skill_indices().len());
            }
        }
    }

    fn move_down(&mut self) {
        match self.view {
            View::Health => {
                self.selected_health = next_index(self.selected_health, self.health_issues().len());
            }
            _ => {
                self.selected_skill =
                    next_index(self.selected_skill, self.filtered_skill_indices().len());
            }
        }
    }

    fn move_target_left(&mut self) {
        self.selected_target = previous_index(self.selected_target, self.target_count());
    }

    fn move_target_right(&mut self) {
        self.selected_target = next_index(self.selected_target, self.target_count());
    }

    fn next_view(&mut self) {
        self.view = match self.view {
            View::Skills => View::Project,
            View::Project => View::Health,
            View::Health => View::Changes,
            View::Changes => View::Skills,
        };
    }

    fn previous_view(&mut self) {
        self.view = match self.view {
            View::Skills => View::Changes,
            View::Project => View::Skills,
            View::Health => View::Project,
            View::Changes => View::Health,
        };
    }

    fn target_count(&self) -> usize {
        let scope_count = if self.project_path.is_some() { 2 } else { 1 };
        AgentId::ALL.len() * scope_count
    }

    fn clamp_selection(&mut self) {
        let skill_max = self.filtered_skill_indices().len().saturating_sub(1);
        self.selected_skill = self.selected_skill.min(skill_max);
        self.selected_target = self.selected_target.min(self.target_count().saturating_sub(1));
        self.selected_health = self
            .selected_health
            .min(self.health_issues().len().saturating_sub(1));
    }

    fn select_skill(&mut self, skill_id: &str) {
        let Some(snapshot) = &self.snapshot else {
            return;
        };
        if let Some(index) = self
            .filtered_skill_indices()
            .iter()
            .position(|skill_index| snapshot.skills[*skill_index].id == skill_id)
        {
            self.selected_skill = index;
        }
    }
}

impl Default for App {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone)]
pub struct HealthIssue {
    pub label: String,
    pub target: Option<TargetRecord>,
}

fn target_order(record: &TargetRecord) -> usize {
    let scope_offset = match record.target.scope {
        Scope::Global => 0,
        Scope::Project(_) => AgentId::ALL.len(),
    };
    let agent_offset = AgentId::ALL
        .iter()
        .position(|agent| *agent == record.target.agent)
        .expect("agent not in AgentId::ALL");
    scope_offset + agent_offset
}

fn next_index(current: usize, len: usize) -> usize {
    if len == 0 { 0 } else { (current + 1) % len }
}

fn previous_index(current: usize, len: usize) -> usize {
    if len == 0 {
        0
    } else {
        (current + len - 1) % len
    }
}

fn push_existing_dir(roots: &mut Vec<PathBuf>, path: PathBuf) {
    if path.is_dir() {
        roots.push(path);
    }
}

fn dedupe_paths(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut seen = HashSet::new();
    let mut deduped = Vec::new();
    for path in paths {
        let key = fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
        if seen.insert(key) {
            deduped.push(path);
        }
    }
    deduped
}

fn path_like_candidates(query: &str, max_results: usize) -> Option<Vec<PathBuf>> {
    let query = query.trim();
    if query.is_empty() {
        return None;
    }
    let is_path_like = query.starts_with('/')
        || query.starts_with("~/")
        || query.starts_with("./")
        || query.starts_with("../");
    if !is_path_like {
        return None;
    }

    let expanded = expand_tilde(query);
    let (base, needle) = if expanded.is_dir() {
        (expanded, String::new())
    } else {
        let base = expanded
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        let needle = expanded
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("")
            .to_lowercase();
        (base, needle)
    };

    if !base.is_dir() {
        return Some(Vec::new());
    }

    let mut seen = HashSet::new();
    let mut results = Vec::new();
    scan_directory_candidates(
        &base,
        &needle,
        0,
        if needle.is_empty() { 1 } else { 2 },
        max_results,
        &mut seen,
        &mut results,
    );
    results.sort_by_key(|path| {
        (
            !looks_like_project(path),
            path.components().count(),
            path.display().to_string(),
        )
    });
    results.truncate(max_results);
    Some(results)
}

fn expand_tilde(value: &str) -> PathBuf {
    if let Some(rest) = value.strip_prefix("~/") {
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home).join(rest);
        }
    }
    PathBuf::from(value)
}

fn scan_directory_candidates(
    root: &Path,
    query: &str,
    depth: usize,
    max_depth: usize,
    max_results: usize,
    seen: &mut HashSet<PathBuf>,
    results: &mut Vec<PathBuf>,
) {
    if results.len() >= max_results || depth > max_depth || should_skip_directory(root) {
        return;
    }

    if directory_matches(root, query) {
        push_candidate(root, seen, results);
        if results.len() >= max_results {
            return;
        }
    }

    if depth == max_depth {
        return;
    }

    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    let mut entries = entries.flatten().collect::<Vec<_>>();
    entries.sort_by_key(|entry| entry.file_name());

    for entry in entries {
        if results.len() >= max_results {
            break;
        }
        let path = entry.path();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if !file_type.is_dir() || should_skip_directory(&path) {
            continue;
        }
        scan_directory_candidates(
            &path,
            query,
            depth + 1,
            max_depth,
            max_results,
            seen,
            results,
        );
    }
}

fn push_candidate(path: &Path, seen: &mut HashSet<PathBuf>, results: &mut Vec<PathBuf>) {
    let key = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    if seen.insert(key) {
        results.push(path.to_path_buf());
    }
}

fn directory_matches(path: &Path, query: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("")
        .to_lowercase();
    file_name.contains(query) || path.display().to_string().to_lowercase().contains(query)
}

fn should_skip_directory(path: &Path) -> bool {
    let name = path.file_name().and_then(|name| name.to_str()).unwrap_or("");
    if name.starts_with('.') {
        return true;
    }
    matches!(
        name,
        "node_modules"
            | "target"
            | "dist"
            | "build"
            | ".venv"
            | "__pycache__"
    )
}

fn looks_like_project(path: &Path) -> bool {
    path.join(".git").exists()
        || path.join(".codex").exists()
        || path.join(".claude").exists()
        || path.join(".gemini").exists()
        || path.join("Cargo.toml").exists()
        || path.join("package.json").exists()
        || path.join("pyproject.toml").exists()
        || path.join("go.mod").exists()
}

#[cfg(test)]
mod tests {
    use std::fs;

    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    use crate::core::test_support::{TempDir, write_skill};

    use super::*;

    #[test]
    fn filters_skills_by_query() {
        let temp = TempDir::new("app-filter");
        let repo = temp.path().join("repo");
        fs::create_dir_all(repo.join("skills")).unwrap();
        write_skill(&repo.join("skills"), "create-commit", "# commit\n");
        write_skill(&repo.join("skills"), "draft", "# draft\n");
        let mut app = App::new();
        app.open_repo(repo).unwrap();
        app.search = "commit".to_string();
        assert_eq!(app.filtered_skill_indices().len(), 1);
        assert_eq!(app.selected_skill_id().unwrap(), "create-commit");
    }

    #[test]
    fn project_lookup_finds_and_selects_directory() {
        let temp = TempDir::new("project-lookup");
        let repo = temp.path().join("repo");
        let project = temp.path().join("anthelion");
        fs::create_dir_all(repo.join("skills")).unwrap();
        fs::create_dir_all(project.join(".codex")).unwrap();

        let mut app = App::new();
        app.open_repo(repo).unwrap();
        app.input_mode = InputMode::ProjectPath;
        app.input = "@anthe".to_string();
        app.update_project_candidates();

        assert!(app.project_candidates.iter().any(|path| path == &project));

        let index = app
            .project_candidates
            .iter()
            .position(|path| path == &project)
            .unwrap();
        app.selected_project_candidate = index;
        app.submit_input().unwrap();

        assert_eq!(app.project_path.as_deref(), Some(project.as_path()));
    }

    #[test]
    fn arrow_navigation_wraps_around() {
        let temp = TempDir::new("arrow-wrap");
        let repo = temp.path().join("repo");
        fs::create_dir_all(repo.join("skills")).unwrap();
        write_skill(&repo.join("skills"), "alpha", "# alpha\n");
        write_skill(&repo.join("skills"), "beta", "# beta\n");

        let mut app = App::new();
        app.open_repo(repo).unwrap();

        app.selected_target = app.target_count() - 1;
        app.move_target_right();
        assert_eq!(app.selected_target, 0);

        app.move_target_left();
        assert_eq!(app.selected_target, app.target_count() - 1);

        app.selected_skill = app.filtered_skill_indices().len() - 1;
        app.move_down();
        assert_eq!(app.selected_skill, 0);

        app.move_up();
        assert_eq!(app.selected_skill, app.filtered_skill_indices().len() - 1);
    }

    #[test]
    fn new_skill_target_selection_includes_gemini() {
        let temp = TempDir::new("new-skill-targets");
        let repo = temp.path().join("repo");
        let project = temp.path().join("project");
        fs::create_dir_all(repo.join("skills")).unwrap();
        fs::create_dir_all(&project).unwrap();

        let mut app = App::new();
        app.open_repo(repo).unwrap();

        app.selected_target = 2;
        let global = app.target_for_new_skill("draft").unwrap();
        assert_eq!(global.agent, AgentId::Gemini);
        assert!(matches!(global.scope, Scope::Global));
        assert!(global.skill_path.ends_with(".gemini/skills/draft"));

        app.project_path = Some(project.clone());
        app.selected_target = 5;
        let project_target = app.target_for_new_skill("draft").unwrap();
        assert_eq!(project_target.agent, AgentId::Gemini);
        assert_eq!(project_target.scope, Scope::Project(project.clone()));
        assert_eq!(
            project_target.skill_path,
            project.join(".gemini/skills/draft")
        );
    }

    #[test]
    fn project_candidate_navigation_wraps_around() {
        let temp = TempDir::new("candidate-wrap");
        let mut app = App::new();
        app.input_mode = InputMode::ProjectPath;
        app.input = "@project".to_string();
        app.project_candidates = vec![temp.path().join("one"), temp.path().join("two")];

        app.handle_input_key(KeyEvent::new(KeyCode::Up, KeyModifiers::NONE))
            .unwrap();
        assert_eq!(app.selected_project_candidate, 1);

        app.handle_input_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE))
            .unwrap();
        assert_eq!(app.selected_project_candidate, 0);
    }
}
