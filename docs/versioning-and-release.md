# Versioning and Release Rules

This repository uses one product version across all runtime packages:

- `keymander` (CLI/TUI)
- `kmd-core` (shared core)
- `kmd-daemon` (background service)
- `kmd-desktop` (desktop launcher)

## 1) Single Product Version

- Keep the four Cargo package versions identical.
- Use SemVer: `MAJOR.MINOR.PATCH`.
- Git tag format: `vMAJOR.MINOR.PATCH` (example: `v0.2.3`).
- GitHub release title: same as tag.

### Bump Rules

- `MAJOR`: breaking user-facing changes (CLI behavior, config compatibility, major UX break).
- `MINOR`: new user-facing features (commands, providers, UI capabilities).
- `PATCH`: bug fixes, refactors, performance/stability improvements without feature breaks.

## 2) Core Index Schema Version Is Separate

`kmd-core::Index::current_version()` is NOT product SemVer.
It tracks index/data compatibility and can move independently when schema/storage changes.

- Product version can bump without index schema bump.
- Index schema should bump only when index format/compatibility changes.

## 3) Release Flow

What the recent releases (v0.22.0–v0.22.2) actually did. The tag push does the
rest — there is no manual "Create GitHub Release" step.

**Before you start**

- `main` CI is green (Check / Test on ubuntu·macos·windows, Clippy, Format,
  Secret scan, Encoding check).
- The winget token is not expired: see
  [07_distribution.md §2.2](07_distribution.md) (last renewed 2027-01-01). An
  expired token fails only the `Update winget package` job.
- The previous version's winget-pkgs PR is merged. If it is still open, the new
  winget job fails; submit that version with komac by hand afterwards
  (07 §2.2).
- macOS gate: run `kmd daemon e2e` against a daemon built from the release
  commit (Accessibility-granted machine only, don't type while it runs —
  docs/14 Tier 2). If Secure Input is on, it fails with "출력 0회"; that is not
  a code failure.

**Steps**

1. On a branch (`bullpae/release-vX.Y.Z`), bump the version in the four
   manifests — `Cargo.toml`, `crates/kmd-core/Cargo.toml`,
   `crates/kmd-daemon/Cargo.toml`, `crates/kmd-desktop/Cargo.toml` — and let
   `cargo build` update `Cargo.lock` (CI uses `--locked`).
2. In `CHANGELOG.md`, rename `## [Unreleased]` to `## [X.Y.Z] — YYYY-MM-DD` and
   open a new empty `## [Unreleased]` above it.
3. Commit as `chore(release): vX.Y.Z`, open a PR, wait for CI, merge.
4. Tag the merge commit on `main` and push the tag:
   `git tag vX.Y.Z && git push origin vX.Y.Z`.
5. `release.yml` then runs: `validate-version` (tag must equal all four
   manifest versions) → tests on the tagged commit (3 OS) → CLI / desktop /
   portable / deb·rpm builds → `Create Release` (`SHA256SUMS.txt`, notes from
   `generate_release_notes`) → `publish-repos` (apt/yum on GitHub Pages) →
   `update-tap` (Homebrew formula) → `update-winget` (komac PR to
   microsoft/winget-pkgs).
6. Check: `gh run watch`, the Homebrew tap formula version, the apt
   `Packages` index on `https://bullpae.github.io/keymander/apt/`, and the new
   winget-pkgs PR (`gh pr list -R microsoft/winget-pkgs --search bullpae.keymander`).

Tags containing `-` (e.g. `v1.0.0-rc1`) build and publish a GitHub pre-release
but skip apt/yum, Homebrew and winget.

## 3.1) Building and testing locally

Same commands as CI (`.github/workflows/ci.yml`):

```bash
cargo build --workspace                       # kmd, kmd-desktop, kmd-daemon
cargo test --workspace --locked               # add KMD_E2E=1 for daemon process E2E (unix)
cargo clippy --all-targets -- -D warnings     # what CI runs (root package + its deps)
cargo clippy --workspace --all-targets -- -D warnings   # also lints kmd-daemon / kmd-desktop
cargo fmt --all -- --check
```

Linux needs the X11/Wayland dev packages listed in `ci.yml`
(`libx11-dev libxcb1-dev … libudev-dev libssl-dev`). CI's clippy job runs on
Ubuntu only, so Windows/macOS-only code is not linted there — run clippy on
that OS when you touch `cfg(windows)` / `cfg(target_os = "macos")` code.
`scripts/check-encoding.sh` (the CI encoding check) and
`scripts/scan-secrets.sh` (the secret scan) run locally too.

## 4) Practical Policy for This Repo

- Default policy: all four package versions move together.
- Exception policy: if only internal crates are published separately in the future,
  split policy can be introduced, but only with explicit docs update.

## 5) Release Notes Template (Recommended)

Use this checklist for each release:

- New features
- Bug fixes / regressions
- Breaking changes (if any)
- Validation performed (`cargo fmt`, `cargo clippy`, `cargo test`, `kmd daemon e2e` on macOS)
- Service limitations:
  - Some web providers may open with prefilled query but require manual Enter
  - Clipboard fallback is used for providers without URL auto-submit support
