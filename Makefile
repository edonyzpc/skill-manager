SHELL := /usr/bin/env bash

.DEFAULT_GOAL := help

TAG ?=

.PHONY: help check build release release-dispatch release-runs require-tag ensure-tag-format ensure-clean ensure-origin ensure-new-tag ensure-new-remote-tag ensure-remote-tag

help:
	@printf "Targets:\n"
	@printf "  make check                         Run cargo check with Cargo.lock\n"
	@printf "  make build                         Build the local release binary\n"
	@printf "  make release TAG=v0.1.0            Create and push a release tag\n"
	@printf "  make release-dispatch TAG=v0.1.0   Trigger the release workflow for an existing remote tag\n"
	@printf "  make release-runs                  Show recent release workflow runs\n"

check:
	cargo check --locked

build:
	cargo build --release --locked

release: require-tag ensure-tag-format ensure-clean ensure-origin ensure-new-tag ensure-new-remote-tag check
	git tag -a "$(TAG)" -m "Release $(TAG)"
	git push origin "$(TAG)"
	@printf "Triggered GitHub release workflow for %s\n" "$(TAG)"

release-dispatch: require-tag ensure-tag-format ensure-remote-tag
	@command -v gh >/dev/null || { printf "gh is required for release-dispatch\n" >&2; exit 1; }
	gh workflow run release.yml -f tag="$(TAG)"
	@printf "Triggered GitHub release workflow_dispatch for %s\n" "$(TAG)"

release-runs:
	@command -v gh >/dev/null || { printf "gh is required for release-runs\n" >&2; exit 1; }
	gh run list --workflow release.yml --limit 5

require-tag:
	@if [[ -z "$(TAG)" ]]; then \
		printf "TAG is required. Example: make release TAG=v0.1.0\n" >&2; \
		exit 1; \
	fi

ensure-tag-format: require-tag
	@if [[ "$(TAG)" != v* ]]; then \
		printf "TAG must start with v so it matches the release workflow trigger: %s\n" "$(TAG)" >&2; \
		exit 1; \
	fi

ensure-clean:
	@git diff --quiet || { printf "Commit or stash tracked changes before releasing\n" >&2; exit 1; }
	@git diff --cached --quiet || { printf "Commit or unstage indexed changes before releasing\n" >&2; exit 1; }

ensure-origin:
	@git remote get-url origin >/dev/null || { printf "Git remote origin is required for release\n" >&2; exit 1; }

ensure-new-tag: require-tag
	@if git rev-parse -q --verify "refs/tags/$(TAG)" >/dev/null; then \
		printf "Tag already exists locally: %s\n" "$(TAG)" >&2; \
		exit 1; \
	fi

ensure-new-remote-tag: require-tag ensure-origin
	@if git ls-remote --exit-code --tags origin "refs/tags/$(TAG)" >/dev/null 2>&1; then \
		printf "Tag already exists on origin: %s\n" "$(TAG)" >&2; \
		exit 1; \
	fi

ensure-remote-tag: require-tag ensure-origin
	@git ls-remote --exit-code --tags origin "refs/tags/$(TAG)" >/dev/null || { \
		printf "Remote tag does not exist on origin: %s\n" "$(TAG)" >&2; \
		exit 1; \
	}
