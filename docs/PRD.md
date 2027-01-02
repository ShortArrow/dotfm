# dotfm — Product Requirements Document

**Status:** Living document. Tracks the implementation as of v0.0.6.
**Current release:** 0.0.6 (pre-alpha). See [CHANGELOG.md](../CHANGELOG.md) for the
per-version history. Sections marked **(planned)** are not yet implemented.

---

## 1. Overview

`dotfm` is a command-line tool that lets a user declare, per machine, which tools
from a shared dotfiles repository are active on that machine, and materializes
them as symbolic links. It replaces hand-written `setup.sh` / `setup.ps1` scripts
scattered across a dotfiles repo with a single declarative TOML registry plus a
small stateful CLI.

## 2. Problem statement

A typical power-user dotfiles repository contains per-tool directories
(`alacritty/`, `nvim/`, `git/`, ...) and a `setup.sh` or `setup.ps1` in each. In
the motivating repo this amounts to **40 shell scripts** (19 PowerShell, 21 Bash)
with substantial duplication:

- Each script re-implements "remove target if it exists, create a symlink from
  dotfiles".
- Windows and Linux need separate scripts because of path and command differences.
- There is no mechanism to say "on this laptop I only want alacritty and git;
  on that desktop I want everything".
- Adding a new tool means writing two more scripts.

Existing managers do not solve all of the above simultaneously:

- **chezmoi** defaults to file copying rather than symlinking; enforces
  filename prefixes (`dot_`, `private_`, `executable_`, `run_`); models at the
  file level rather than the tool level; per-machine differences are expressed
  as Go templates rather than a declarative tool list.
- **GNU Stow** is symlink-first but Unix-only, has no per-host tool list, and
  does not cross platforms.
- **dotbot** is YAML-driven and cross-platform, but does not offer CLI-driven
  enable/disable of tools per machine; users split YAML files themselves.

`dotfm` targets the intersection these tools miss.

## 3. Goals

- **One registry.** Replace scattered `setup.sh` / `setup.ps1` files with one
  `dotfm.toml` registry.
- **Per-machine tool list.** Different machines check out the same repo and
  maintain independent enabled sets.
- **Symlinks by default.** Editing a file in the dotfiles repo takes effect
  immediately without running `apply`.
- **Tool-unit mental model.** `add`, `remove`, `apply` operate on tools, not
  on individual files.
- **Cross-platform.** Windows, Linux (WSL treated as Linux), and macOS are
  exercised in CI. Single Rust binary.
- **Idempotent `apply`.** Running it twice produces the same result.
  `--dry-run` previews changes without touching the filesystem.
- **Graceful degradation.** Tools with exotic setup logic (curl-downloaded
  installers, root-owned files) can still be delegated to an existing shell
  script from the registry entry.

## 4. Non-goals

- **No templating.** Go templates, handlebars, etc. If users need conditional
  file contents, they should split into separate files and enable the right
  tools per machine.
- **No encryption / secret management.** No password-manager integration.
- **No cloud sync.** No hosted state.
- **No management of unregistered files.** If it is not in `dotfm.toml`,
  `dotfm` does not touch it.
- **No package management.** `dotfm` configures; it does not install software.

## 5. Target users

- Developers who maintain one dotfiles repo across multiple machines (desktop,
  laptop, work laptop, WSL, home server, Termux).
- Users comfortable with a single declarative config file and a CLI — not a GUI.
- Users who use **different subsets of tools** on different machines and
  currently resolve this with per-machine branches, comments, or manual
  intervention.
- Users who prefer **symlink-based** dotfiles so the repo stays the single
  source of truth and edits require no apply step.

## 6. User stories

- Setting up a new machine: run
  `git clone <dotfiles> && dotfm init && dotfm add <tools> && dotfm apply`
  and have all config in place.
- On a minimal machine: enable only a subset of tools without editing shared
  repo files or branching.
- Add a new tool by adding one entry to `dotfm.toml` — no new shell script.
- `dotfm apply` is safe to run any number of times without producing duplicate
  entries, broken links, or surprise overwrites.
- Stop using a tool on this machine: `dotfm remove <tool>` strips the
  symlinks declared for it in `dotfm.toml` and updates the enabled list.
- Keep awkward legacy setup (e.g. tmux theme downloader) as a plain `setup.sh`
  and have `dotfm apply` invoke it.
- Preview what `dotfm apply` would change before committing — including the
  unified diff between the source and a destination that is currently a plain
  file (`dotfm diff --content`).
- On Windows, symlink-permission errors are surfaced clearly (Developer Mode
  or Admin required), not silently swallowed.
- Run a quick health check before reporting "dotfiles broken" to a coworker:
  `dotfm doctor` for environment, `dotfm doctor <tool>` for a tool's own
  doctor script.

## 7. Functional requirements

### 7.1 `dotfm init`

- Creates `~/.config/dotfm/config.toml` if absent. Fails politely if present
  (suggest `--force`). An existing config is checked first: without `--force`,
  the error says that it exists, wherever `dotfm init` is run.
- Records `dotfiles_root` from `--dotfiles <path>` flag or from the current
  working directory if it looks like a dotfiles repo (contains `dotfm.toml`).
- When `--dotfiles` is not given and the current folder has no `dotfm.toml`, it
  stops with exit code 1 and writes nothing. The error names the current folder
  and the two ways that work: run it in the dotfiles folder, or pass
  `--dotfiles <path>`.
- Writes a starter file with empty `enabled = []`.
- When `dotfm init --force` replaces an existing config whose non-empty
  `enabled` list holds tools, it says that the list is now empty, names the
  tools it held, says that any links made for them stay on disk unmanaged, and
  explains that running `dotfm add <tool>...` puts them back in the enabled
  list, provided each tool is in the dotfiles folder's registry. With
  `--dry-run`, it says what would happen and leaves the config untouched. When
  the old list is empty, it prints nothing more about tools or links. If the
  old config file could not be read, it says that the tools cannot be named and
  that links made earlier stay on disk. Exit codes do not change.

### 7.2 `dotfm add <tool>...`

- Validates each tool exists in `dotfm.toml`. If unknown, exits non-zero and
  prints available tools.
- Adds tools to `enabled` in `config.toml`, preserving TOML formatting and
  existing comments (uses `toml_edit`).
- `add` does not apply automatically. Only when at least one newly enabled tool
  is for this OS and `--dry-run` is not used, it prints
  `run 'dotfm apply' to create symlinks`. Tools not for this OS are enabled
  too, with one note for each named tool not for this OS, whether newly or
  already enabled. With `--apply`, it prints neither notes nor the hint;
  `apply` says that it skips the tool.
- An `--apply` flag runs `apply` immediately after.

### 7.3 `dotfm remove <tool>...`

- For each tool: finds its declared links in `dotfm.toml`, removes each
  symlink only when it still points inside `dotfiles_root` and none of the
  exceptions in the next two items apply (safety: never delete a link the user
  has retargeted).
- A link is first checked on every OS, for working and broken links alike and
  whatever folder contains it. If it is the source itself or a nearby link with
  the same written target, it is kept and reported as such. On Windows, every
  other broken relative link whose folder is reached through a symlink or
  junction is kept and reported as a broken link that may point outside
  `dotfiles_root`, whether or not its path contains `..`, because Windows may
  count `..` differently through a symlink and a junction, and dotfm does not
  try to tell. Any other broken relative link is counted from the folder
  containing the link and is deleted only when the resulting place is inside
  `dotfiles_root`; otherwise it is kept and reported as pointing outside. A
  destination that is the source itself is never deleted, even when the source
  is itself a link.
- A link at a destination whose folder leads into the dotfiles folder, through a
  symlink or junction outside it, is part of the dotfiles folder (see section
  7.4). `remove` deletes it only when it is treated as made by dotfm. Otherwise
  it is kept and reported, also when it leads to the source; the tool is
  disabled and the exit code is 2.
- dotfm keeps no record of the links it made, so after a destination in
  dotfm.toml is changed, no command can name the link at the earlier
  destination; the user deletes it by hand.
- Removes the tool from `enabled` in `config.toml`.
- If a tool is listed as `script = ...` (legacy delegation) with no
  corresponding `unscript`, prints a warning that manual cleanup may be
  required but still updates `enabled`.
- If an enabled tool is no longer in `dotfm.toml`, dotfm cannot tell which
  links belong to it, so `remove` deletes no link for it and leaves its links
  on disk, takes the tool out of `enabled`, and prints that the links stay and
  how to have dotfm delete them (restore the registry entry with the same
  destinations, run `dotfm add <tool>`, then `dotfm remove <tool>`). Under
  `--dry-run`, nothing is written, the tool stays enabled, and the printed way
  is to restore the registry entry with the same destinations first and run
  `dotfm remove <tool>`.

### 7.4 `dotfm apply [tool...]`

- Default: apply all tools in `enabled`.
- Argument form: apply only the specified tools (each must appear in `enabled`).
- A name that is neither in `dotfm.toml` nor in `enabled` stops the command
  before any link is made, and the error lists the tools in `dotfm.toml`. A name
  that is in `dotfm.toml` but not in `enabled` stops it too, and the error says
  that the tool is not enabled. When several names are given, the first such
  name determines the error.
- For each tool, for each declared link:
  1. Inspect current state of the destination (missing / correct link / wrong
     link / existing file / existing directory).
  2. If `correct link`, do nothing.
  3. If `wrong link` or `missing`, create the link.
  4. If `existing file` or `existing directory`, abort that link with a clear
     error unless `--force` is given, in which case back up with a `.bak`
     suffix and replace. If the `.bak` path already exists, abort that link
     with an error and leave both files untouched.
- Relative link targets are judged by where the operating system follows
  them for `apply`, `status`, `diff` and `doctor`. For `remove`, this
  applies only while the link works. Broken relative links are handled by
  the rules in section 7.3.
- When the file or folder at the destination is the very one the source opens
  (the source itself, or what a source link leads to), and the destination
  opens, dotfm treats it as correct: `status`, `diff`, and `doctor` report no
  fault; `apply` leaves it, also with `--force` and `--relink`. A source link
  that does not lead to the same file from the folder of the destination,
  whether it is broken there or leads to another file, is reported as wrong,
  and `apply` refuses it with the error in the next item. A hard link to the
  source is not the same file here; it is a conflict like any other file.
  `--relink` also leaves a correct link that the source is reached through.
- When replacing the destination would take away the source (for example, the
  folder there contains the source, or the path to the source goes through the
  link there), `apply` stops that tool with an error naming the destination and
  source, and that destination stays as it was. Other tools are still applied;
  the exit code is 1. This is normally found before any link of the tool is
  changed, and `--dry-run` reports it. When this is found before any change, no
  link of that tool is made. In some cases it is found only after the old link
  or folder has been moved aside; it is then moved back. In other cases it is
  found only after an earlier link of the same tool has been made; links already
  made stay. `--dry-run` does not report these cases.
- A destination is the entry its path names, however it is written: with a
  slash at its end, with `..`, on Windows with a short name, and in other
  letter case where the system ignores letter case. This holds for `apply`,
  `status`, `diff`, `doctor` and `remove`. When something moved aside is moved
  back, it keeps the name it had. On any system, the name written in
  `dotfm.toml` is used instead when the folder can be entered but not listed.
  On macOS, it is also used when the name in `dotfm.toml` and the name stored
  on disk differ in more than letter case, such as in how an accent is stored.
- Two links of enabled tools may not have one destination and different sources.
  `apply` makes and changes no link of a tool that has such a link and does not
  run its script or hooks, also when only one of the two tools is named. The
  error names the destination, both sources and the tool of the other link; when
  dotfm cannot work out a destination of the tool, for example because a
  variable is not set, that error is shown instead. Destinations are compared as
  the folders stand when `apply` starts; on Windows and macOS, letter case does
  not count. Tools that are not for this OS do not count. Two links with one
  destination and the same source are allowed.
- A symlink or junction outside the dotfiles folder can itself lead into the
  dotfiles folder, and the folder of a destination can be reached through it. A
  file, folder or link at that destination is then part of the dotfiles folder.
  At such a destination, `apply` never replaces a file, a folder, or a link that
  is not treated as made by dotfm. It stops the tool with an error naming the
  destination, with or without `--force`, and exits 1. When the destination is a
  link, the error also says that a link made by dotfm can be deleted before
  running `apply` again. The other tools of the run are still applied. Two of
  these cause no error: the source itself, and a link that leads to the source
  and is not treated as made by dotfm; they are kept and reported as `ok`, also
  with `--relink`. A link with a relative path is never treated as made by
  dotfm. A link there is treated as made by dotfm when its path is absolute and
  it is broken, or when its path is absolute and a folder on that path holds
  `dotfm.toml`. `apply` updates it when it does not lead to the source, and
  `--relink` re-creates it. This rule also matches some links the user made by
  hand, and `apply` replaces those without `--force` and without a `.bak`. The
  path written in such a link is lost; the file it led to stays. When nothing is
  at the destination, the link is made. Links on the path to `dotfiles_root`,
  `$HOME`, or `$USERPROFILE` do not count. The rule does not stop a user whose
  home folder is the dotfiles folder. An earlier link in the same run, made by
  this tool or another, can make the folder a link. The error comes after that
  link was made, and the link stays. `--dry-run` does not report the error in
  that case.
- Before changing anything, every link of the tool is inspected. If any
  link would abort (missing source, occupied destination, occupied `.bak`
  path, a parent folder that cannot be created because a file is in its
  place), the tool stops with an error naming each such link before any of
  its links is created, replaced or backed up. `--dry-run` reports the same
  errors. The other tools of the run are still applied.
- When `apply` has moved what was at a destination out of the way and then
  cannot create the new link, it puts the old file, folder or link back at the
  destination and reports why the link could not be created. With `--force`, no
  `.bak` is left. If it cannot be put back either, the error names where it is.
- When a file sits where a parent folder of a destination is needed, nothing is
  at that destination: `status`, `diff` and `doctor` show the link as missing,
  `remove` skips it, and each goes on with the rest. `apply` names the file in
  the way and says to move or delete it. This is the same on every system.
- Then run any `post_apply` hooks (array of command tokens) for that tool.
- For tools declared with `script` only, run the platform-appropriate script
  (`pwsh` on Windows, `bash` on Linux).
- Continues to the next tool on failure, accumulates results, exits non-zero
  if any tool failed.
- Supports `--dry-run` and `--verbose`.

### 7.5 `dotfm status`

- Lists each enabled tool with a per-link state badge (`ok` / `missing` /
  `wrong` / `conflict` / `gone`).
- `gone` means the source is no longer in the dotfiles folder; the line
  names the missing source. It is checked before the destination, as
  `apply` cannot make such a link whatever is there.
- Tools whose `platforms` exclude this OS are shown as not for this OS instead
  of showing their links; their links are not checked.
- `status` exits zero only when every enabled tool is in the registry and all
  checked links are `ok`. A tool not for this OS does not count as a fault.

### 7.6 `dotfm list`

- Prints all tools from `dotfm.toml` plus a marker for those in `enabled`,
  and `(not on this OS)` for tools whose `platforms` excludes the current OS.

### 7.7 `dotfm diff [tool...]`

Three drift layers, printed in order:

1. **Registry drift**: enabled tools missing from the registry, or registry
   tools available on this OS but not in `enabled` (informational).
2. **Link drift**: per-link state for each enabled tool, or only the named
   tools, enabled or not, when names are given. Reports `expected ↔ actual` for
   `WrongLink`, marks file/directory `conflict`s. A link whose source is gone is
   marked `gone` with the missing source, whatever is at the destination. A tool
   not for this OS is named as such instead of having its links checked; it is
   no drift. When no tool was checked, nothing is said to be in sync.
3. **Content drift** (with `--content`): for each `ExistingFile` conflict,
   prints a unified diff between the source file and the destination.
   Binary files are detected via NUL-byte heuristic and skipped.

A name that is neither in `dotfm.toml` nor in `enabled` stops the command before
anything is compared. The error names it and lists the tools of `dotfm.toml`,
and the exit code is 1. A name that is in `enabled` but no longer in
`dotfm.toml` is reported as registry drift instead, and the exit code is 1.

Exit code: 0 if every enabled tool is in the registry and there is no drift in
layers 2/3, 1 otherwise. Layer 1 "available, not enabled" is **informational**,
not drift.

### 7.8 `dotfm doctor [tool...] [--all] [--no-generic]`

- **Generic checks** (always, unless `--no-generic`):
  - `HOME` / `USERPROFILE` / `XDG_CONFIG_HOME` resolve to existing paths.
  - `dotfiles_root` is a directory.
  - Every enabled tool for this OS has links that are `CorrectLink`; tools not
    for this OS are named as such and their links are not checked.
  - On Windows: Developer Mode is enabled
    (`AllowDevelopmentWithoutDevLicense` registry value).
- **Per-tool doctor scripts** (opt-in):
  - With no positional args, **no** tool scripts run (fast default).
  - With `<tool>...`, runs those tools' `doctor` scripts.
  - With `--all`, runs every enabled tool's `doctor` script.
  - For a tool given by name that has no `doctor` script for this OS, a line
    says so. This is no fault, and the exit code does not change. With `--all`,
    such tools are left out without a line.
  - The `doctor` script of a tool whose `platforms` exclude this OS does not
    run. For such a tool given by name, a line says that it is not for this OS.
    This is no fault, and the exit code does not change. With `--all`, the
    per-tool part leaves it out without a line.
  - Scripts are run via `pwsh -NoLogo -NoProfile -File` on Windows and `bash`
    on Linux, the same convention as `script`.
- Exit code: 0 healthy, 1 generic-check failed, 2 doctor script failed.

### 7.9 `dotfm.toml` schema

```toml
[tools.<name>]
description = "..."                       # optional, shown by `list`
platforms = ["windows", "linux"]          # optional; defaults to both

# String form: link one file or directory at <src> to <dst>.
[[tools.<name>.links]]
src = "<path relative to dotfiles_root>"
dst.windows = "$APPDATA/..."              # env vars expanded at apply time
dst.linux   = "$XDG_CONFIG_HOME/..."

# Table form: link multiple files individually under <dst>.
[[tools.<name>.links]]
src = { dir = "<subdir>", include = ["a.json", "b.json"] }
dst.windows = "$APPDATA/SomeApp/User"
dst.linux   = "$XDG_CONFIG_HOME/SomeApp/User"

[[tools.<name>.post_apply]]
run = ["cmd", "arg1", "arg2"]
os  = ["linux"]                           # optional OS filter

[tools.<name>.script]                     # legacy-script delegation
windows = "<path to .ps1>"                # executed with pwsh
linux   = "<path to .sh>"                 # executed with bash

[tools.<name>.unscript]                   # planned: optional cleanup script
windows = "<path to .ps1>"
linux   = "<path to .sh>"

[tools.<name>.doctor]                     # tool-specific health check
windows = "<path to .ps1>"
linux   = "<path to .sh>"
```

Environment variables supported in `dst`: `$HOME`, `$USERPROFILE`, `$APPDATA`,
`$LOCALAPPDATA`, `$XDG_CONFIG_HOME` (with fallback to `$HOME/.config` on
Linux or `$USERPROFILE/.config` on Windows), `~`.

- `~` stands for the home folder only when it is the whole value or is followed
  by `/`, on Windows also by `\`. Otherwise it stays as written: `~.config/app`
  and `~name/app` are not full paths and are refused. The home folder of another
  user has to be written as a full path.
- Every variable that is used in `dst` must be set, or have a fallback or a
  default, and after `~` and variables are expanded, `dst` must be a full path,
  as `dotfiles_root` must be (section 7.10). When one of the two does not hold,
  the destination is refused. `apply` reports an error that names the file, the
  value and the variable that is not set, makes no link of that tool, goes on
  with the other tools, and exits with code 1. `status`, `diff` and `doctor`
  report it as a fault and go on with the other links. `remove` reports it as a
  link it did not delete, deletes the other links of the tool, disables the
  tool, and exits with code 2.
- A key that dotfm does not know has no effect. Every command that reads
  `dotfm.toml` prints a warning on stderr that names the file and the key with
  the tables it is in, such as `tools.app.links.dest`. Such a key gives one
  warning, also when several links of a tool have it. The tool need not be
  enabled. The warning is also printed when the file is valid TOML but then
  gives an error, as when a link has `dest` instead of `dst`. The exit code does
  not change, so a key added for a newer dotfm does not stop an older one.
- `${NAME:-value}` gives the default `value` when `NAME` is not set and has no
  fallback. An environment variable that is set to an empty value counts as not
  set. The default is expanded in the same way, and only when it is used, so a
  variable in a default that is not used need not be set. A default ends at the
  first `}` that closes no `${` inside it, so a default cannot have a `}` as a
  plain character. The default may be empty, as in `${NAME:-}`, for a part of
  the path that may be missing. `$$` stands for one `$` in a name. A `${`
  without a name or without its `}` is refused. Any other `$` stays as written.

### 7.10 `config.toml` schema

```toml
dotfiles_root = "~/dotfiles"
enabled = ["tool1", "tool2"]
```

Lives at `$XDG_CONFIG_HOME/dotfm/config.toml` (falling back to
`$HOME/.config/dotfm/config.toml`). The `DOTFM_CONFIG` environment variable
overrides this path, primarily for tests. An environment variable that is set to
an empty value counts as not set.

- `dotfiles_root` is a full path, `~` alone, or a path that begins with `~/` or
  with a variable and is a full path after expansion; `~` and variables are
  expanded as in `dst`, while a full path is used as written without expansion;
  on Windows, a path beginning with `\` or `/` counts as a full path; any other
  path stops the command with an error naming the config file and value, changes
  nothing, and exits with code 1. Where variables are expanded, each one that is
  used must be set, or have a fallback or a default; a variable with none of
  these is named in the error.
- When the key is absent or is not a string, and `--dotfiles` is not given, the
  command stops with an error that names the config file and the key, changes
  nothing, and exits with code 1.

### 7.11 Output styling: Nerd Font icons

- `dotfm` ships ASCII glyphs by default and Nerd Font glyphs as opt-in.
- `--icons auto|nerd|plain` (global flag, default `auto`).
- `auto` honors the `NERD_FONT` environment variable; any non-empty,
  non-falsy value (`1`, `true`, etc.) selects Nerd Font output.
- A terminal cannot advertise which font is rendering, so auto-detection is
  intentionally absent; selection is strictly opt-in.

## 8. Non-functional requirements

- **Idempotency.** Running `dotfm apply` N times has the same effect as
  running it once.
- **Dry-run.** `--dry-run` never touches the filesystem; output is a plan.
- **Safety.** `remove` only deletes links that point inside `dotfiles_root`;
  it never `rm -rf`s files owned by the user.
- **Single binary.** Distributed as one Rust binary per target. No runtime
  dependencies beyond the OS itself.
- **Startup time.** `dotfm status` and `dotfm list` under 100 ms on a warm
  cache with a registry of ~50 tools.
- **Error messages.** Every failure names the tool, the link (src/dst), and
  the cause. No bare `io::Error` at the CLI boundary.
- **Windows symlink privilege.** If symlink creation fails because Developer
  Mode is not enabled and the process is not elevated, the error explains
  both options explicitly.
- **Logging.** `--verbose` prints one line on stderr for every link a command
  looks at: the destination, the source, and what is found at the destination
  before the command changes it. What goes to stdout and the exit code stay the
  same. `RUST_LOG=dotfm=debug` prints the same lines. Another value of
  `RUST_LOG` does not turn off `--verbose`.

## 9. Distribution and platform support

- **Pre-built binaries** are produced by the `release` workflow on every
  `v*` git tag, for: `x86_64-unknown-linux-gnu`, `x86_64-pc-windows-msvc`,
  `x86_64-apple-darwin`, `aarch64-apple-darwin`. Archives include README and
  both license files; `SHA256SUMS` accompanies the release.
- **Termux (aarch64-linux-android)** is **not** prebuilt. The `cross` 0.2.x
  Android NDK image fails to link `libunwind`, and a custom NDK pipeline
  costs more than it saves. Termux users build from source:
  `pkg install rust && cargo install dotfm`.
- **macOS** is now a first-class CI platform (`cargo test` runs on
  `macos-latest`). Binaries are released for both Intel and Apple Silicon.

## 10. Out of scope (reiteration)

- Templating engines.
- Encryption / secret managers.
- Cloud / online state.
- Installing binaries / package management.
- Backup beyond `--force` producing `.bak` files.
- Removing `.bak` files automatically.

## 11. Success metrics

- The motivating `dotfiles` repo's `setup.sh` + `setup.ps1` count drops from
  **40 to under 10** (only true edge cases retained via delegation).
- New tool onboarding requires **≤ 1 commit to dotfm.toml** (no new shell
  script in the common case).
- First-time machine setup: `git clone` → `dotfm init` → `dotfm add ...` →
  `dotfm apply` completes under 30 seconds on a representative machine.
- `dotfm apply` exit code 0 on a freshly applied machine and again immediately
  after (proves idempotency in practice).

## 12. Open questions

- **`dotfm add --all`.** Enable everything in the registry — useful shortcut
  or footgun? Currently not implemented.
- **`unscript` for `script`-delegated tools.** Schema slot is reserved but
  there is no execution code yet; tools using `script` print a manual-cleanup
  warning on `remove` instead.
- **`status <tool>`.** `dotfm status` does not currently accept positional
  arguments; should it, mirroring `diff <tool>`?
- **`fm` short binary alias.** Considered (`[[bin]] name = "fm"`) but
  deferred until 0.0.x stabilizes.
- **Glob in `include`.** The `Expand` form requires explicit filenames;
  glob (`*.json`) would be ergonomic but adds a dependency. Deferred.

### Resolved

- ~~**Registry file name.**~~ `dotfm.toml` at repo root.
- ~~**`.bak` cleanup.**~~ Leave them; document.
- ~~**Hook timing.**~~ Always run `post_apply` on every `apply`.
- ~~**License.**~~ MIT OR Apache-2.0 (Rust ecosystem convention).
- ~~**Crate name.**~~ Originally `dotup` (taken on crates.io), now `dotfm`.
  GitHub repo and binary follow.

## 13. Appendix: comparison matrix

| Requirement                                  | chezmoi               | Stow | dotbot       | dotfm              |
| -------------------------------------------- | --------------------- | ---- | ------------ | ------------------ |
| Symlink by default                           | No                    | Yes  | Yes          | **Yes**            |
| No filename prefix rules                     | No (`dot_`, `private_`) | Yes  | Yes          | **Yes**            |
| Declarative per-host tool list               | Templates             | No   | Split YAMLs  | **Yes (TOML list)** |
| Tool-unit `add` / `remove`                   | No                    | No   | No           | **Yes**            |
| Cross-platform (Win + Linux + macOS)         | Yes                   | No   | Yes          | **Yes**            |
| Single binary                                | Yes                   | No   | Python       | **Yes**            |
| Built-in `diff` with content unified-diff    | `chezmoi diff`        | No   | No           | **Yes**            |
| Tool-specific `doctor` script delegation     | No                    | No   | No           | **Yes**            |
