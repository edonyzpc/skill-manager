# Skill Manager

`skill-manager` is a local TUI for managing repo-backed agent skills.

The repo is the source of truth:

```text
skills/<skill>/SKILL.md
```

Agent runtime entries are individual directory symlinks back to that repo skill:

```text
~/.codex/skills/<skill>  ->  <repo>/skills/<skill>
~/.claude/skills/<skill> ->  <repo>/skills/<skill>
~/.gemini/skills/<skill> ->  <repo>/skills/<skill>
<project>/.codex/skills/<skill>  ->  <repo>/skills/<skill>
<project>/.claude/skills/<skill> ->  <repo>/skills/<skill>
<project>/.gemini/skills/<skill> ->  <repo>/skills/<skill>
```

## Build

```bash
cargo build --release
```

The binary is:

```text
target/release/skill-manager
```

## Release

Create and push a version tag to build and publish GitHub Release artifacts:

```bash
make release TAG=v0.1.0
```

To re-run the workflow for an existing remote tag:

```bash
make release-dispatch TAG=v0.1.0
```

The release workflow builds:

- `skill-manager-linux-x86_64.tar.gz`
- `skill-manager-linux-aarch64.tar.gz`
- `skill-manager-macos-x86_64.tar.gz`
- `skill-manager-macos-aarch64.tar.gz`

Download the archive that matches your platform from GitHub Releases, then run:

```bash
tar -xzf skill-manager-linux-x86_64.tar.gz
./skill-manager-linux-x86_64/skill-manager
```

## Run

```bash
cargo run
```

On startup, the TUI opens the current directory if it contains `skills/`,
then the last opened repo, then `/mnt/code/eddie-skills` if present.
Press `o` to open another repo path.

## Keys

- `tab`: switch views
- `up/down`: move through skills or health issues
- `left/right`: choose a target column
- `space`: enable or disable the selected skill target
- `/`: search skills
- `p`: select or clear a project root; type `@query` to search directories
- `@`: open project directory search directly
- `n`: create a repo skill, then open `$EDITOR`
- `i`: import a project skill by name or path
- `e`: edit the selected `SKILL.md` in `$EDITOR`
- `d`: show diff for the selected skill
- `D`: show repo diff
- `r`: repair a selected broken/wrong symlink in Health
- `q`: quit

## Safety Rules

- The tool only deletes symlinks that point to the active repo skill.
- Real directories, files, and external skills are never overwritten by enable/disable.
- Import backs up the project skill under `~/.skill-manager/backups/` before replacing it with a symlink.
- Same-name import conflicts are blocked unless you provide a new skill name.
- Git features are read-only: status and diff only.
