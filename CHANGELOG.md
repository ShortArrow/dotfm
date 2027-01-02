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
- Fixed `dotfm apply` exiting with 0 when two links of enabled tools had one
  destination and different sources; each run made the first link and
  replaced it with the second, so only the second source stayed linked. Now
  each tool with such a link fails, none of its links is changed, and the
  error names both sources and the tool of the other link.
- A key in `dotfm.toml` that dotfm does not know now gives a warning on
  stderr that names the key and the file. Before, a tool with
  `[[tools.app.link]]` instead of `links`, or `includes` instead of
  `include`, got no links, and `dotfm apply` did not say why and exited with
  0. Exit codes do not change.
- Fixed a variable that is set to an empty value being used as it is. With
  `HOME` empty, `dotfm apply` read the destination `~/.config/app` as
  `/.config/app`, at the top of the disk. With `XDG_CONFIG_HOME` empty,
  dotfm looked for its own config in `/dotfm`, and `dotfm init` wrote it
  there. An empty variable now counts as not set: its fallback or default is
  used, and without one the path is an error that names the variable. An
  empty `DOTFM_CONFIG` counts as not set too. Where an empty value is meant,
  write `${NAME:-}`. This does not work for `HOME`, `USERPROFILE` and
  `XDG_CONFIG_HOME`, because their fallback comes before the default. When a
  destination changes this way, the link at the old place stays; delete it
  by hand. Move a config from `/dotfm` to `.config/dotfm` in the home
  folder. With `HOME` empty and `DOTFM_CONFIG` and `XDG_CONFIG_HOME` not
  set, dotfm kept its config in `.config/dotfm` in the current folder. Now
  it uses `.config/dotfm` in the home folder that `USERPROFILE` names, and
  when `USERPROFILE` has no value, `dotfm init`, `dotfm status` and `dotfm
  apply` stop with an error. Give `HOME` a value, and move that config too.
- Fixed a variable inside a default not being expanded.
  `${XDG_DATA_HOME:-$HOME/.local/share}/app` was refused as not a full path
  when `XDG_DATA_HOME` was not set. With `$HOME/${NAME:-${OTHER}}/app`,
  `dotfm apply` used a folder named `${OTHER}`, or `work}` when `NAME` was
  `work`, and reported success. A default that is used is now expanded as
  the rest of the path is: a variable in it that is not set is an error, and
  `$$` in it gives one `$`. A `${` without its `}` is an error too. Delete
  by hand a link made there earlier.
- Fixed a variable that is not set staying in a path as written. With the
  destination `/home/$USER/.config/app` and no `USER`, `dotfm apply` used a
  folder named `$USER` and reported success where it could make the link. A
  destination with such a variable is now an error that names the variable.
  In a `dotfiles_root` that begins with `~/` or a variable, a variable that
  is not set is an error too. `${USER:-me}` gives a default, and `$$` stands
  for a `$` in a name. Delete by hand a link made there earlier.
- Fixed `~` being replaced by the home path without a `/` after it. With the
  home folder `/home/me`, the destination `~.config/app` became
  `/home/me.config/app` and `~name/app` became `/home/mename/app`, both
  outside the home folder, and `dotfm apply` reported success where it could
  make the link. Such a destination or `dotfiles_root` is now refused as not
  a full path. Delete by hand a link made there earlier.
- Fixed `dotfm apply` making a link in the folder it was started in, and
  reporting success, when a destination in `dotfm.toml` was not a full path:
  for example `$XDG_DATA_HOME/app` where that variable is not set, or
  `.config/app` without `$HOME/`. Such a destination is now an error that
  names the file and the value, with exit code 1, and no link of that tool
  is made. `status`, `diff` and `doctor` report it too. `dotfm remove` names
  it, says that a link made there earlier is not deleted, deletes the tool's
  other links, and disables the tool with exit code 2. Delete such a link by
  hand.
- Fixed `dotfm remove` deleting a link of your own inside the dotfiles
  folder when the folder of the destination is a link into it, for example
  when `~/.config` is a link to a folder of your dotfiles. `remove` now
  keeps a link that `dotfm apply` already refused to replace there, says so,
  and exits with 2. This also holds for a relative link that leads to the
  source. Links made by dotfm are deleted as before. So is a link of your
  own that leads into the dotfiles folder by an absolute path, when it is
  broken or its path goes through a folder that holds `dotfm.toml`, because
  dotfm takes it for its own.
- Fixed `dotfm apply --force` leaving nothing at the destination when the
  new link could not be created, for example on Windows without Developer
  Mode. The old file or folder had already been moved to `.bak`, and the
  error did not say so. It is now put back, and no `.bak` is left.
- Fixed `--verbose` printing nothing more than a run without it. It now
  prints one line on stderr for every link that `apply`, `add --apply`,
  `remove`, `status`, `diff` or `doctor` looks at: the destination, the
  source, and what was found at the destination. What goes to stdout and the
  exit codes stay the same. A `RUST_LOG` value that turns on debug lines for
  every program, such as `RUST_LOG=debug`, now makes dotfm print these lines
  without `--verbose` too.
- Fixed `dotfm doctor <tool>` and `dotfm doctor --all` running the doctor
  script of a tool whose `platforms` exclude this OS. The script no longer
  runs, so its failure no longer makes the exit code 2. For a tool given by
  name, a line says that it is not for this OS.
- Fixed `dotfm status`, `diff` and `remove` stopping halfway with "Not a
  directory" on Linux and macOS when a file sits where a parent folder of a
  destination is needed. `status`, `diff` and `doctor` now show that link as
  missing, and `remove` skips it and goes on, so its exit code there is 2
  instead of 1. `dotfm apply` now names the file that is in the way. Windows
  already did all this.
- Fixed errors that said to run `dotfm init` when that could not help.
  `dotfm init` outside the dotfiles folder now says that the folder has no
  `dotfm.toml`, and to run it in the dotfiles folder or pass
  `--dotfiles <path>`. With a config that does not name the dotfiles folder,
  commands now say to set `dotfiles_root` in that file. When a config already
  exists and `--force` is not given, `dotfm init` says so first, wherever it
  is run. Exit codes do not change.
- Fixed `dotfm apply` saying that a tool is not enabled when its name is not
  in `dotfm.toml` at all, for example after a typing mistake. The error now
  says that the tool is unknown and lists the tools in `dotfm.toml`, as
  `dotfm add` does. The exit code does not change.
- Fixed `dotfm diff` leaving out enabled tools that are not for this OS, and
  saying "all enabled links in sync" when it had checked no tool. It now
  names each such tool as not for this OS, as `dotfm status` does. The exit
  code does not change.
- Fixed `dotfm doctor <tool>` saying nothing when the tool has no doctor
  script for this OS. It now prints a line that says so. The exit code does
  not change.
- Fixed `dotfm diff <tool>` with an unknown name, such as a misspelled one:
  it said nothing about the name and exited 0. It now stops with an error
  that lists the tools of `dotfm.toml`, exits 1, and does so even when other
  names are known.
- Fixed `dotfiles_root = "~/dotfiles"` (the form shown in the README) and
  `$HOME/dotfiles` in config.toml being refused with "does not contain
  dotfm.toml"; they are now expanded as in `dst`.
- A `dotfiles_root` that is still a relative path is now an error, with exit
  code 1; previously, `apply` could write links that did not open and report
  success; to repair them, write the full path, or one that begins with `~/`
  or `$HOME`, and run `dotfm apply` again; if `apply` refuses such a link,
  delete it and run `dotfm apply` once more.
- Fixed `apply` replacing other files in the dotfiles folder. This happened
  when the folder of a destination was a link into the dotfiles folder.
  `apply --force` moved the file or folder there to `.bak`, and plain
  `apply` replaced a link there without a backup, both with exit code 0. Now
  `apply` keeps a file, a folder, or a link that is not treated as made by
  dotfm, and stops with an error naming the destination, with or without
  `--force`, with exit code 1. The other tools of the run are still applied.
  The source itself, or a link that leads to the source and is not treated
  as made by dotfm, is also kept, without an error. A link on the path to
  `$HOME`, `$USERPROFILE` or `dotfiles_root` does not count. A link there is
  treated as made by dotfm when its path is absolute and it is broken, or
  when its path is absolute and a folder on that path holds `dotfm.toml`.
  This rule also matches some links the user made by hand, and `apply`
  replaces those without `--force` and without a `.bak`. The path written in
  such a link is lost; the file it led to stays.
- Fixed `apply` losing the source file when a destination folder was a link into
  the dotfiles folder. The destination was the source file itself, so `status`
  called it a conflict and `apply` suggested `--force`.
  `apply --force` moved the source to `.bak`, put a link to itself in its place,
  and exited 0.
  `apply --relink` replaced a source that was itself a link with a link to
  itself, or made a loop when the source was a link to the destination.
  On Windows, plain `apply` did the same to a relative source link reached
  through a junction where that link did not work.
  Plain `apply` also replaced a link at the destination that was on the path to
  the dotfiles folder, so the source could no longer be reached.
  On Windows, `apply` also replaced the link in the same way when the
  destination was written with a short name such as `DOTFIL~1`; when it ended
  in `/..`, it deleted the link and then failed. Both are covered too.
  When the folder at the destination contained the source, `apply --force`
  moved the whole folder to `.bak` and left a broken link.
  A tool that listed a folder first and then a file inside it stopped part-way
  through its first `apply`.
  A destination that already is the file or folder the source opens counts as
  correct in `status`, `diff`, `doctor`, and `apply`, and is left as it is with
  `--force` and `--relink`.
  `--relink` also leaves a correct link as it is when the source is reached
  through that link.
  Any other replacement that would take away the source stops that tool with an
  error naming the destination and source. The destination stays as it was, and
  no link of that tool is made when this is found before any change.
  Other tools are still applied, and the exit code is 1.
  This is normally found before any link of the tool is changed, and `--dry-run`
  reports it.
  Some cases are found only after the old link or folder has been moved aside;
  it is then moved back. Others are found only after an earlier link of the
  same tool was made; links already made stay. `--dry-run` does not report
  these cases.
  When a destination was written with a slash at its end, `apply` failed for a
  source that is a file, and `apply --force` failed when a file or folder was
  there; on Windows an old link to a folder there was deleted before the
  failure. Both now work, and `remove` deletes such a link.
- Fixed `status`, `diff` and `doctor` calling working relative links wrong,
  exiting 1, and `apply` replacing them with full-path links.
  `status` could call a broken relative link ok and `apply` leave it broken,
  for example when started in the dotfiles folder.
  On Windows, `remove` could delete a relative link leading outside
  `dotfiles_root` when its folder was itself a link.
  `remove` could delete the source itself when the destination folder linked
  into `dotfiles_root` and the source was itself a link.
  Relative links are now judged by where the operating system follows them.
  Without `--relink`, `apply` leaves links already leading to the source as
  written; it points others at the source unless the replacement would take
  away the source, in which case it is refused as described in the item above.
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
