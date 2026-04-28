use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, Borders, Cell, Clear, List, ListItem, ListState, Paragraph, Row, Table, TableState, Wrap,
};

use super::app::{App, InputMode, View};
use crate::core::{AgentId, LinkStatus, RootStatus};

const ACCENT: Color = Color::Yellow;
const BRAND: Color = Color::LightGreen;
const BORDER: Color = Color::Rgb(85, 98, 115);
const ROW_SELECTED_BG: Color = Color::Rgb(26, 58, 78);
const PANEL_SELECTED_BG: Color = Color::White;
const PANEL_SELECTED_FG: Color = Color::Black;
const MUTED: Color = Color::Gray;
const TEXT: Color = Color::White;

pub fn render_app(frame: &mut Frame<'_>, app: &App) {
    let area = frame.area();
    let footer_height = footer_height(area.width, app);
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(8),
            Constraint::Length(footer_height),
        ])
        .split(area);

    render_header(frame, chunks[0], app);
    if app.repo_path.is_none() {
        render_empty(frame, chunks[1]);
    } else {
        match app.view {
            View::Skills => render_skills(frame, chunks[1], app),
            View::Project => render_project(frame, chunks[1], app),
            View::Health => render_health(frame, chunks[1], app),
            View::Changes => render_changes(frame, chunks[1], app),
        }
    }
    render_footer(frame, chunks[2], app);
    render_input(frame, app);
}

fn render_header(frame: &mut Frame<'_>, area: Rect, app: &App) {
    let repo = app
        .repo_path
        .as_ref()
        .map(|path| path.display().to_string())
        .unwrap_or_else(|| "no repo".to_string());
    let project = app
        .project_path
        .as_ref()
        .map(|path| path.display().to_string())
        .unwrap_or_else(|| "no project".to_string());
    let tabs = [View::Skills, View::Project, View::Health, View::Changes]
        .into_iter()
        .map(|view| {
            if view == app.view {
                Span::styled(
                    format!(" {} ", view.label()),
                    Style::default()
                        .fg(PANEL_SELECTED_FG)
                        .bg(PANEL_SELECTED_BG)
                        .add_modifier(Modifier::BOLD),
                )
            } else {
                Span::styled(format!(" {} ", view.label()), Style::default().fg(MUTED))
            }
        })
        .collect::<Vec<_>>();

    let mut line = vec![Span::styled(
        " skill-manager ",
        Style::default()
            .fg(Color::Black)
            .bg(BRAND)
            .add_modifier(Modifier::BOLD),
    )];
    line.push(Span::raw(" "));
    line.extend(tabs);
    line.push(Span::raw(format!("  repo: {repo}  project: {project}")));

    frame.render_widget(
        Paragraph::new(Line::from(line))
            .block(themed_block(None))
            .alignment(Alignment::Left),
        area,
    );
}

fn render_empty(frame: &mut Frame<'_>, area: Rect) {
    let text = vec![
        Line::from(Span::styled(
            "Open your local skill repo",
            Style::default()
                .fg(ACCENT)
                .add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
        Line::from("Enter the repo root that contains skills/<name>/SKILL.md."),
        Line::from("Try /mnt/code/eddie-skills if you want to use the current local skill repo."),
    ];
    frame.render_widget(
        Paragraph::new(text)
            .block(themed_block(Some("Welcome")))
            .alignment(Alignment::Center)
            .wrap(Wrap { trim: true }),
        area,
    );
}

fn render_skills(frame: &mut Frame<'_>, area: Rect, app: &App) {
    let Some(snapshot) = &app.snapshot else {
        render_empty(frame, area);
        return;
    };
    let indices = app.filtered_skill_indices();
    let show_project = app.project_path.is_some();
    let scope_count = if show_project { 2 } else { 1 };
    let target_column_count = AgentId::ALL.len() * scope_count;
    let mut widths = vec![Constraint::Length(24), Constraint::Min(24)];
    widths.extend(std::iter::repeat(Constraint::Length(8)).take(target_column_count));

    let mut header_cells = vec![Cell::from("Skill"), Cell::from("Description")];
    let scope_suffixes: &[&str] = if show_project {
        &["G", "P"]
    } else {
        &["G"]
    };
    for suffix in scope_suffixes {
        for agent in AgentId::ALL {
            header_cells.push(Cell::from(format!("{} {}", agent.label(), suffix)));
        }
    }
    let header = Row::new(header_cells)
        .style(Style::default().fg(ACCENT).add_modifier(Modifier::BOLD))
        .height(1);

    let rows = indices
        .iter()
        .enumerate()
        .map(|(row_index, skill_index)| {
            let skill = &snapshot.skills[*skill_index];
            let records = app.target_records_for_skill(&skill.id);
            let row_selected = row_index == app.selected_skill;
            let mut cells = vec![
                Cell::from(skill.id.clone()).style(skill_cell_style(row_selected)),
                Cell::from(shorten(&skill.description, 70))
                    .style(description_cell_style(row_selected)),
            ];
            for target_index in 0..target_column_count {
                let status = records
                    .get(target_index)
                    .map(|record| record.status)
                    .unwrap_or(LinkStatus::Missing);
                let style = if row_selected && target_index == app.selected_target {
                    active_target_style()
                } else {
                    status_style(status).add_modifier(Modifier::BOLD)
                };
                cells.push(Cell::from(status_badge(status)).style(style));
            }
            Row::new(cells)
        })
        .collect::<Vec<_>>();

    let mut state = TableState::default();
    if !indices.is_empty() {
        state.select(Some(app.selected_skill.min(indices.len() - 1)));
    }

    let title = if app.search.is_empty() {
        format!("Skills ({})", snapshot.skills.len())
    } else {
        format!("Skills ({}/{}) search: {}", indices.len(), snapshot.skills.len(), app.search)
    };
    let table = Table::new(rows, widths)
        .header(header)
        .block(themed_block(Some(&title)))
        .row_highlight_style(Style::default())
        .highlight_symbol(">> ");
    frame.render_stateful_widget(table, area, &mut state);
}

fn render_project(frame: &mut Frame<'_>, area: Rect, app: &App) {
    let chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(45), Constraint::Percentage(55)])
        .split(area);
    let Some(snapshot) = &app.snapshot else {
        render_empty(frame, area);
        return;
    };

    let roots = snapshot
        .roots
        .iter()
        .map(|root| {
            let style = root_style(root.status);
            ListItem::new(Line::from(vec![
                Span::styled(format!("{:<8}", root.agent.label()), Style::default().fg(TEXT)),
                Span::raw(format!("{:<8}", root.scope.short_label())),
                Span::styled(format!("{:<14}", root.status.label()), style),
                Span::raw(root.root.display().to_string()),
            ]))
        })
        .collect::<Vec<_>>();
    frame.render_widget(
        List::new(roots).block(themed_block(Some("Runtime roots"))),
        chunks[0],
    );

    let external = snapshot
        .external_skills
        .iter()
        .map(|skill| {
            ListItem::new(Line::from(vec![
                Span::styled(format!("{:<8}", skill.agent.label()), Style::default().fg(TEXT)),
                Span::raw(format!("{:<8}", skill.scope.short_label())),
                Span::styled(format!("{:<14}", skill.status.label()), status_style(skill.status)),
                Span::raw(skill.name.clone()),
            ]))
        })
        .collect::<Vec<_>>();
    frame.render_widget(
        List::new(external).block(
            themed_block(Some("External/runtime-only skills")),
        ),
        chunks[1],
    );
}

fn render_health(frame: &mut Frame<'_>, area: Rect, app: &App) {
    let issues = app.health_issues();
    let items = if issues.is_empty() {
        vec![ListItem::new(Line::from(vec![Span::styled(
            "No blocking health issues. Missing links are handled from the Skills view.",
            Style::default().fg(BRAND),
        )]))]
    } else {
        issues
            .iter()
            .map(|issue| ListItem::new(issue.label.clone()))
            .collect()
    };
    let mut state = ListState::default();
    if !issues.is_empty() {
        state.select(Some(app.selected_health.min(issues.len() - 1)));
    }
    let list = List::new(items)
        .block(
            themed_block(Some("Health - press r to repair broken/wrong symlinks")),
        )
        .highlight_style(
            Style::default()
                .bg(PANEL_SELECTED_BG)
                .fg(PANEL_SELECTED_FG)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol(">> ");
    frame.render_stateful_widget(list, area, &mut state);
}

fn render_changes(frame: &mut Frame<'_>, area: Rect, app: &App) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Percentage(38), Constraint::Percentage(62)])
        .split(area);

    let status_text = if let Some(snapshot) = &app.snapshot {
        if let Some(status) = &snapshot.git_status {
            let mut lines = Vec::new();
            lines.push(Line::from(vec![
                Span::styled("Branch: ", Style::default().fg(ACCENT)),
                Span::raw(status.branch.clone().unwrap_or_else(|| "unknown".to_string())),
            ]));
            if status.skill_changes.is_empty() && status.other_changes.is_empty() {
                lines.push(Line::from(Span::styled(
                    "Clean workspace",
                    Style::default().fg(BRAND),
                )));
            }
            for change in &status.skill_changes {
                lines.push(Line::from(Span::styled(
                    format!("skill: {}", change.skill_id),
                    Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
                )));
                for path in &change.paths {
                    lines.push(Line::from(format!("  {path}")));
                }
            }
            for path in &status.other_changes {
                lines.push(Line::from(format!("repo: {path}")));
            }
            lines
        } else {
            vec![Line::from("Git status unavailable or this is not a git repository.")]
        }
    } else {
        vec![Line::from("Open a repo first.")]
    };

    frame.render_widget(
        Paragraph::new(status_text)
            .block(themed_block(Some("Status")))
            .wrap(Wrap { trim: false }),
        chunks[0],
    );
    frame.render_widget(
        Paragraph::new(app.diff.clone())
            .block(themed_block(Some("Diff - d selected skill, D repo")))
            .wrap(Wrap { trim: false }),
        chunks[1],
    );
}

fn render_footer(frame: &mut Frame<'_>, area: Rect, app: &App) {
    let text = footer_lines(area.width, app);
    frame.render_widget(Paragraph::new(text).block(themed_block(None)), area);
}

fn footer_height(width: u16, app: &App) -> u16 {
    footer_lines(width, app).len() as u16 + 2
}

fn footer_lines(width: u16, app: &App) -> Vec<Line<'static>> {
    let mut lines = help_lines(width, app);
    lines.push(Line::from(Span::styled(
        shorten(&app.message, width.saturating_sub(4) as usize),
        Style::default().fg(TEXT),
    )));
    lines
}

fn help_lines(width: u16, app: &App) -> Vec<Line<'static>> {
    if !matches!(app.input_mode, InputMode::Normal) {
        let groups: &[&str] = if width < 56 {
            &["enter submit | esc cancel", "type to edit"]
        } else {
            &["enter submit | esc cancel | type to edit"]
        };
        return styled_help_lines(groups);
    }

    let groups: &[&str] = if width >= 150 {
        &[
            "q quit | tab view | arrows move | space link/unlink | / skill search | @ project search | o repo | p project | n new | i import | e edit | d diff",
        ]
    } else if width >= 100 {
        &[
            "q quit | tab view | arrows move | space link/unlink | / skill search | @ project search",
            "o repo | p project | n new | i import | e edit | d diff",
        ]
    } else if width >= 72 {
        &[
            "q quit | tab view | arrows move | space link/unlink",
            "/ skill search | @ project search | o repo | p project",
            "n new | i import | e edit | d diff",
        ]
    } else {
        &[
            "q quit | tab view | arrows move",
            "space link | / search | @ project",
            "o repo | p project | n new",
            "i import | e edit | d diff",
        ]
    };
    styled_help_lines(groups)
}

fn styled_help_lines(groups: &[&str]) -> Vec<Line<'static>> {
    groups
        .iter()
        .map(|group| Line::from(Span::styled(group.to_string(), Style::default().fg(MUTED))))
        .collect()
}

fn render_input(frame: &mut Frame<'_>, app: &App) {
    if matches!(app.input_mode, InputMode::Normal) {
        return;
    }
    let popup_height = if app.project_lookup_active() { 52 } else { 24 };
    let area = centered_rect(72, popup_height, frame.area());
    frame.render_widget(Clear, area);
    let title = match &app.input_mode {
        InputMode::RepoPath => "Open repository",
        InputMode::ProjectPath => "Select project",
        InputMode::Search => "Search skills",
        InputMode::NewName => "New skill name",
        InputMode::NewDescription { .. } => "New skill description",
        InputMode::ImportName => "Import project skill",
        InputMode::ImportRename { .. } => "Rename imported skill",
        InputMode::Normal => "",
    };
    let prompt = match &app.input_mode {
        InputMode::RepoPath => "Repo root containing skills/",
        InputMode::ProjectPath => {
            "Project root; type @query to search directories; empty clears project target"
        }
        InputMode::Search => "Search by id, name, or description",
        InputMode::NewName => "Use letters, numbers, dot, underscore, or dash",
        InputMode::NewDescription { name } => {
            return render_description_input(frame, area, title, name, &app.input);
        }
        InputMode::ImportName => "Skill name under selected project, or explicit skill directory path",
        InputMode::ImportRename { .. } => "New repo skill name",
        InputMode::Normal => "",
    };
    let mut text = vec![
        Line::from(Span::styled(prompt, Style::default().fg(MUTED))),
        Line::from(""),
        Line::from(vec![
            Span::styled(" > ", Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)),
            Span::styled(&app.input, Style::default().fg(TEXT).add_modifier(Modifier::BOLD)),
        ]),
    ];
    if app.project_lookup_active() {
        text.push(Line::from(""));
        let query = app.project_lookup_query();
        let summary = if app.project_candidates.is_empty() {
            format!("No matches for @{query}")
        } else {
            format!(
                "Matches for @{} ({})",
                query,
                app.project_candidates.len()
            )
        };
        text.push(Line::from(Span::styled(
            summary,
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
        )));
        for (index, path) in app.project_candidates.iter().take(8).enumerate() {
            let marker = if index == app.selected_project_candidate {
                ">> "
            } else {
                "   "
            };
            let style = if index == app.selected_project_candidate {
                selected_panel_style()
            } else {
                Style::default().fg(TEXT)
            };
            text.push(Line::from(vec![
                Span::styled(marker, style),
                Span::styled(path.display().to_string(), style),
            ]));
        }
    }
    frame.render_widget(
        Paragraph::new(text)
            .block(
                themed_block(Some(title)).border_style(Style::default().fg(ACCENT)),
            )
            .wrap(Wrap { trim: false }),
        area,
    );
}

fn render_description_input(frame: &mut Frame<'_>, area: Rect, title: &str, name: &str, input: &str) {
    let text = vec![
        Line::from(vec![
            Span::styled("Skill: ", Style::default().fg(MUTED)),
            Span::styled(name, Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)),
        ]),
        Line::from(""),
        Line::from(vec![
            Span::styled(" > ", Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)),
            Span::styled(input.to_string(), Style::default().fg(TEXT).add_modifier(Modifier::BOLD)),
        ]),
    ];
    frame.render_widget(
        Paragraph::new(text)
            .block(
                themed_block(Some(title)).border_style(Style::default().fg(ACCENT)),
            )
            .wrap(Wrap { trim: false }),
        area,
    );
}

fn centered_rect(percent_x: u16, percent_y: u16, area: Rect) -> Rect {
    let popup_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(area);
    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(popup_layout[1])[1]
}

fn status_badge(status: LinkStatus) -> &'static str {
    match status {
        LinkStatus::Linked => "  ON  ",
        LinkStatus::Missing => " OFF  ",
        LinkStatus::BrokenLink => "BROKEN",
        LinkStatus::WrongLink => "WRONG ",
        LinkStatus::ConflictFile => " FILE ",
        LinkStatus::ConflictDir => " DIR  ",
        LinkStatus::External => " EXT  ",
        LinkStatus::ConflictOther => "OTHER ",
    }
}

fn themed_block(title: Option<&str>) -> Block<'_> {
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(BORDER));
    if let Some(title) = title {
        block.title(Span::styled(
            title.to_string(),
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
        ))
    } else {
        block
    }
}

fn skill_cell_style(selected: bool) -> Style {
    let style = Style::default().fg(TEXT).add_modifier(Modifier::BOLD);
    if selected {
        style.bg(ROW_SELECTED_BG)
    } else {
        style
    }
}

fn description_cell_style(selected: bool) -> Style {
    let style = Style::default().fg(MUTED);
    if selected {
        style.bg(ROW_SELECTED_BG).fg(Color::LightCyan)
    } else {
        style
    }
}

fn active_target_style() -> Style {
    selected_panel_style().add_modifier(Modifier::ITALIC)
}

fn selected_panel_style() -> Style {
    Style::default()
        .fg(PANEL_SELECTED_FG)
        .bg(PANEL_SELECTED_BG)
        .add_modifier(Modifier::BOLD)
}

fn status_style(status: LinkStatus) -> Style {
    match status {
        LinkStatus::Linked => Style::default()
            .fg(Color::Black)
            .bg(BRAND)
            .add_modifier(Modifier::BOLD),
        LinkStatus::Missing => Style::default()
            .fg(Color::White)
            .bg(Color::Rgb(72, 82, 96))
            .add_modifier(Modifier::BOLD),
        LinkStatus::External => Style::default()
            .fg(Color::Black)
            .bg(Color::LightBlue)
            .add_modifier(Modifier::BOLD),
        LinkStatus::BrokenLink
        | LinkStatus::WrongLink
        | LinkStatus::ConflictFile
        | LinkStatus::ConflictDir
        | LinkStatus::ConflictOther => Style::default()
            .fg(Color::White)
            .bg(Color::LightRed)
            .add_modifier(Modifier::BOLD),
    }
}

fn root_style(status: RootStatus) -> Style {
    match status {
        RootStatus::Ready => Style::default().fg(BRAND).add_modifier(Modifier::BOLD),
        RootStatus::Missing => Style::default().fg(ACCENT),
        RootStatus::BrokenLink
        | RootStatus::ConflictFile
        | RootStatus::ConflictDir
        | RootStatus::ConflictOther => Style::default().fg(Color::LightRed).add_modifier(Modifier::BOLD),
    }
}

fn shorten(value: &str, max_chars: usize) -> String {
    let mut out = String::new();
    for c in value.chars().take(max_chars) {
        out.push(c);
    }
    if value.chars().count() > max_chars {
        out.push_str("...");
    }
    out
}

#[cfg(test)]
mod tests {
    use std::fs;

    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use crate::core::test_support::{TempDir, use_test_home, write_skill};

    use super::*;

    #[test]
    fn renders_skill_table() {
        let temp = TempDir::new("render-skills");
        let _home = use_test_home(temp.path().join("home"));
        let repo = temp.path().join("repo");
        fs::create_dir_all(repo.join("skills")).unwrap();
        write_skill(
            &repo.join("skills"),
            "create-commit",
            "---\nname: create-commit\ndescription: Make commits\n---\n",
        );
        let mut app = App::new();
        app.open_repo(repo).unwrap();
        let backend = TestBackend::new(120, 30);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal.draw(|frame| render_app(frame, &app)).unwrap();
        let buffer = terminal.backend().buffer();
        let rendered = format!("{buffer:?}");
        assert!(rendered.contains("create-commit"));
        assert!(rendered.contains("Codex G"));
        assert!(rendered.contains("Gemini G"));
    }

    #[test]
    fn renders_project_lookup_candidates() {
        let temp = TempDir::new("render-project-lookup");
        let repo = temp.path().join("repo");
        let project = temp.path().join("anthelion");
        fs::create_dir_all(repo.join("skills")).unwrap();
        fs::create_dir_all(&project).unwrap();
        let mut app = App::new();
        app.open_repo(repo).unwrap();
        app.input_mode = InputMode::ProjectPath;
        app.input = "@anthe".to_string();
        app.project_candidates = vec![project.clone()];

        let backend = TestBackend::new(120, 30);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal.draw(|frame| render_app(frame, &app)).unwrap();
        let buffer = terminal.backend().buffer();
        let rendered = format!("{buffer:?}");
        assert!(rendered.contains("Matches for @anthe"));
        assert!(rendered.contains("anthelion"));
    }

    #[test]
    fn footer_help_splits_for_narrow_width() {
        let app = App::new();
        let lines = footer_lines(64, &app);
        let rendered = format!("{lines:?}");

        assert!(lines.len() > 2);
        assert!(rendered.contains("space link"));
        assert!(rendered.contains("i import"));
    }

    #[test]
    fn footer_help_stays_compact_for_wide_width() {
        let app = App::new();
        let lines = footer_lines(180, &app);
        let rendered = format!("{lines:?}");

        assert_eq!(lines.len(), 2);
        assert!(rendered.contains("@ project search"));
    }
}
