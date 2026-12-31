# Changelog

All notable changes to dotfm are documented here.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/).

While the project is in `0.0.x`, minor and patch releases may both introduce
breaking changes to the TOML schema or CLI surface; once a `0.1.0` is cut,
regular semver rules apply.

## [Unreleased]

### Changed
- The `remove` help line changed from 'Disable tools on this machine
  (removes their symlinks)' in 0.0.8 to 'Disable tools on this machine
  (removes the tool's registry-declared symlinks)', shown by `dotfm --help`
  and `dotfm remove --help`.
- `dotfm apply` inspects every link of a tool before changing any. When a
  link is blocked (missing source, occupied destination, occupied `.bak`
  path, a file where a parent folder is needed), the tool stops with an
  error naming every blocked link before any of its links is created,
  replaced or backed up, and `--dry-run` reports the same errors. Earlier,
  the links declared before the blocked one were already applied. The other
  tools of the run are still applied, as before.

### Fixed
- Fixed `status`, `diff` and `doctor` calling working relative links wrong,
  exiting 1, and `apply` replacing them with full-path links.
  `status` could call a broken relative link ok and `apply` leave it broken,
  for example when started in the dotfiles folder.
  On Windows, `remove` could delete a relative link leading outside
  `dotfiles_root` when its folder was itself a link.
  `remove` could delete the source itself when the destination folder linked
  into `dotfiles_root` and the source was itself a link.
  Relative links are now judged by where the operating system follows them.
  `apply` leaves links already leading to the source as written and points
  others at the source.
  `remove` keeps working relative links that lead outside `dotfiles_root`.
  It also keeps the source itself.
  On Windows it also keeps broken relative links whose folders are reached
  through a link and says they may point outside.
- Previously, without `--apply`, `add` enabled tools not for this OS without
  a note and printed the hint to run `dotfm apply`, even though `apply` skips
  them. `status` and `doctor` checked their links when they had a destination
  for this OS and exited 1 for missing, wrong, conflicting, or sourceless
  links, although `apply` would never create them. Now, without `--apply`,
  `add` prints one note for each named tool not for this OS and prints the hint
  only when at least one newly enabled tool is for this OS; it still enables
  the tool and exits 0. `status` and `doctor` report that such tools are not
  for this OS, skip their links, and do not count them as faults. `status`
  and `doctor` also hide links left on disk from before `platforms` was
  narrowed; `dotfm remove` still deletes them as long as the registry entry
  keeps their destination for this OS and they point into the dotfiles folder.
- Before, `dotfm init --force` emptied a non-empty `enabled` list without
  saying which tools it held or that any links made for them stayed on disk
  unmanaged. Now, when replacing an existing config with such a list, it names
  those tools, says any links stay on disk, and explains how to run
  `dotfm add <tool>...` to put them back in the enabled list when each tool is
  in the dotfiles folder's registry. With `--dry-run`, it says what would
  happen and leaves the config untouched. An empty old list adds no output.
  If the old config file could not be read, it says that the enabled tools
  cannot be named and that links made earlier stay on disk. Exit codes are
  unchanged.
- For an enabled tool missing from the registry, a run without `--dry-run`
  printed only `not in registry anymore: <tool>` and took the tool out of the
  enabled list; it did not say that it deletes no link for the tool, and it
  printed no `disabled <tool>` line. Now: it says that no link is deleted and
  that links made for the tool earlier stay on disk, prints the steps to have
  `dotfm remove <tool>` delete them: put the entry back in the registry with
  the same destinations, run `dotfm add <tool>`, then `dotfm remove <tool>`,
  and prints `disabled <tool>`. With `--dry-run`, it prints that no link
  would be deleted and links made for the tool earlier would stay on disk,
  the steps to have `dotfm remove <tool>` delete them: put the entry back in
  the registry with the same destinations first, then run `dotfm remove
  <tool>`, and `would disable <tool>`; the config is not written. This case
  does not change the exit code.
- A config with an `enabled` key that is not an array of strings is now
  rejected by `add`, `apply`, `remove`, `status`, `diff`, `doctor` and
  `list`. The error names the file, says `enabled` must be an array of
  strings, and says what it found (for example, that it is a string or
  that entry 2 is an integer). These commands print nothing on stdout,
  write nothing, and exit 1. A config without `enabled` is still accepted.
  Before, a non-array value (for example, `enabled = "foo"`) made `add`
  panic with exit code 101; the other commands acted as if no tool were
  enabled and could exit 0. For an array with a non-string entry (for
  example, `enabled = ["foo", 1]`), the entry was ignored when read, and
  `add` deleted it from the file only when enabling a tool that was not yet
  in the list; enabling a tool already in the list left the entry in place.
- Under `--dry-run`, `dotfm add` and `dotfm remove` now say "would enable
  <tool>" and "would disable <tool>", instead of saying they enabled or
  disabled the tool as if the change had been made. Under `--dry-run`,
  `dotfm add` no longer prints the hint to run `dotfm apply`; without
  `--dry-run`, it still prints that hint. In both modes, exit codes and what
  is written are unchanged.
- `dotfm list` now shows the parse error, with the file and the line, and exits
  1 when the config has a syntax error, wherever it is run and with or without
  `--dotfiles`. Outside a dotfiles folder, only the message changes from "no
  config found" and the exit code stays 1. In the dotfiles folder, or with
  `--dotfiles <root>`, it no longer lists the tools as if none were enabled
  and the exit code changes from 0 to 1.
- `dotfm status`, `dotfm diff` and `dotfm doctor` mark a link `gone` when
  its source file is no longer in the dotfiles folder, name the missing
  source, and exit 1. They called such a link ok and in sync, and only
  `dotfm apply` said the source was missing. A script that reads the exit
  code of `status`, `diff` or `doctor` now sees 1 in that case. The source
  is looked at first, as `apply` does: a link that was never made, or a
  destination with a file in the way, is also marked `gone` and not
  `missing` or `!!` until the source is back.
- `dotfm remove` deletes a link whose source file is gone. On Windows
  always, and elsewhere when the dotfiles folder is reached through a
  symlink, it kept the link, said it "points outside dotfiles_root", and
  disabled the tool, so nothing managed the link any more.
- `dotfm remove` with several tools saves the config also when it stops
  with an error after a tool was removed. A tool whose links were already deleted is no longer left
  in `enabled`; the tool that failed stays enabled, so `remove` can be run
  again for it. When the config cannot be saved either, a warning says so
  beside the error.
- A write of the config that is cut short (a full disk, a crash, a power
  cut) no longer leaves the config cut short. `init`, `add` and `remove`
  write the new text to a second file in the same folder
  (`.config.toml.tmp-<pid>`) and move it over the config once it is
  complete. A config that is a symlink stays a symlink, a read-only config
  is still refused, and the permission bits and the owner are kept. Where
  the config cannot be replaced this way, it is written in place as before:
  its folder takes no new file, another program holds it open on Windows,
  it has a second name (a hard link), on Linux and macOS it belongs to
  another owner, or its permissions cannot be copied. What changes
  for an existing setup: access lists and extended attributes of the config
  are not carried over; the disk needs room for the old and the new config
  at once; and a run that is killed can leave the second file behind.
- `dotfm --dry-run init` no longer writes the config. It prints the file
  it would create or, with `--force`, replace, and leaves an existing
  config and its enabled list untouched.
- `dotfm apply --force` no longer overwrites an earlier backup. When
  `<dst>.bak` already exists it stops that link with an error naming the
  file, and leaves both `<dst>` and `<dst>.bak` untouched; move or delete
  the old `.bak`, then rerun.
- `dotfm --dry-run add <tool> --apply` previews the links of the tool it
  would enable, instead of failing with "not enabled on this machine".

## [0.0.6] – 2026-04-19

### Added
- `dotfm diff [tool...]` command, showing three drift layers in order:
  registry vs. enabled list, expected vs. actual symlink state, and
  (with `--content`) a unified diff when a destination is a plain file
  whose content differs from the source. Binary files are detected via
  a NUL-byte heuristic and skipped in content mode.
- `similar` dependency for unified-diff generation.
- Integration tests covering each layer of `diff` and the `--content` flag.

### Changed
- Renamed crate, binary, and config location from **dotup** to **dotfm**:
  `dotup` was already taken on crates.io. Along with the rename:
  - `~/.config/dotup/config.toml` → `~/.config/dotfm/config.toml`
  - `dotup.toml` registry filename → `dotfm.toml`
  - `DOTUP_CONFIG` test env var → `DOTFM_CONFIG`
- GitHub repository renamed `ShortArrow/dotup` → `ShortArrow/dotfm`.

### Infrastructure
- `Cargo.toml`: full `authors`, `homepage`, `documentation`, and `exclude`
  so `cargo publish --dry-run` passes cleanly.
- CI workflow: `fmt --check` + `clippy -D warnings` on Linux, plus
  `cargo test` on Linux / macOS / Windows.
- Release workflow: `v*` tag builds four targets (Linux x86_64, Windows
  MSVC, macOS Intel, macOS Apple Silicon) with SHA256SUMS and
  auto-generated notes. Termux (aarch64-linux-android) is intentionally
  not prebuilt — `cargo install dotfm` from source works on Termux.

## [0.0.5] – 2026-04-19

### Changed
- `dotfm doctor` now runs **generic environment checks only** by default;
  per-tool `doctor` scripts used to always run, which made the command
  slow (for example, a full Windows environment scan is ~3 s).
  - Pass explicit tool names to run those doctors: `dotfm doctor glazewm`.
  - Pass `--all` to run every enabled tool's doctor.
  - `--no-generic` remains available to skip the environment checks.

## [0.0.4] – 2026-04-19

### Added
- Polymorphic `src` in `dotfm.toml`. `src = "<path>"` keeps its prior
  meaning (link one file or directory). The new table form
  `src = { dir = "<dir>", include = ["a", "b"] }` links each named file
  inside `<dir>` individually under the destination directory, keeping
  its filename. Useful when the destination (e.g. VS Code's `User/`)
  also contains files you don't want to manage.
- Unit test covering the expand form.

### Changed
- Link-resolution logic now flows through `LinkSpec::resolve`, which all
  of `apply` / `remove` / `status` / `doctor` use.

## [0.0.3] – 2026-04-19

### Added
- `dotfm doctor [tool...]` command:
  - **Generic checks**: `HOME` / `USERPROFILE` / `XDG_CONFIG_HOME`
    resolve, `dotfiles_root` exists, every enabled tool's links are
    `CorrectLink`, and (on Windows) Developer Mode is enabled.
  - **Tool-specific** delegation: `[tools.<name>.doctor]` in `dotfm.toml`
    points at a script run under `pwsh` on Windows and `bash` on Linux.
- Exit codes: `0` healthy, `1` generic-check failure, `2` doctor script
  failure.
- `--no-generic` flag to skip environment checks.

## [0.0.2] – 2026-04-19

### Added
- Nerd Font output mode.
  - `NERD_FONT=1` environment variable switches `--icons=auto` (default)
    to Nerd Font glyphs.
  - `--icons nerd` / `--icons plain` override the env var.
  - A terminal cannot advertise which font it is rendering, so
    auto-detection is intentionally absent — selection is strictly opt-in.
- `src/style.rs` with `Icons` struct plumbed through every command.

## [0.0.1] – 2026-04-19

Initial MVP.

### Added
- `dotfm init [--dotfiles <path>]` to create `~/.config/dotfm/config.toml`.
- `dotfm add <tool>...` / `dotfm remove <tool>...` to manage the per-host
  enabled list; format-preserving via `toml_edit`.
- `dotfm apply [tool...]` with `--force` (back up conflicts to `.bak`)
  and `--dry-run`.
- `dotfm status` and `dotfm list`.
- `dotfm.toml` registry schema:
  - `[tools.<name>]` with optional `description`, `platforms`,
    `[[links]]`, `[[post_apply]]`, `script`, `unscript`.
  - Environment variable expansion in `dst`: `$HOME`, `$USERPROFILE`,
    `$APPDATA`, `$LOCALAPPDATA`, `$XDG_CONFIG_HOME` (fallback
    `$HOME/.config`), `~`.
- Windows symlink creation surfaces `ERROR_PRIVILEGE_NOT_HELD` (1314)
  with a Developer Mode / Admin hint.
- Script delegation: `[tools.<name>.script]` runs legacy
  `setup.ps1` / `setup.sh` via `pwsh` or `bash`.
- `DOTFM_CONFIG` environment variable to override the config path
  (used in tests).

Pre-0.0.6 releases were not tagged individually during the `dotup → dotfm`
transition; the single `v0.0.6` tag collects everything that shipped that day.
Future releases will have their own tags.

[Unreleased]: https://github.com/ShortArrow/dotfm/compare/v0.0.6...HEAD
[0.0.6]: https://github.com/ShortArrow/dotfm/releases/tag/v0.0.6
