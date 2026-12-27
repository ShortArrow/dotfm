# Behaviour table

What a user can do with `dotfm`, in each state that changes the outcome, and what they expect to happen.
Each row is one Given / When / Then.
**Pinned** names the tests that fail if the row stops holding, or is `none`; a note in parentheses says where a test does not run (`unix`, `windows`) or which part of the row it covers.
**Today** says whether the current behaviour matches Then.
Rows that differ carry an id (`D2`…) and are listed again at the end.

## What keeps this table true

`tests/behaviour_table.rs` runs with `cargo test` and fails when:

- a Pinned cell names something that is not a test, or is neither `none` nor test names;
- a subcommand or a long flag in the clap definition (`src/cli.rs`) appears in no When cell (`help`, `--help` and `--version`, which clap adds, are not counted);
- a row id is used twice, or the list at the end and the ids in the Today column name different rows.

It does not check that a row's Then is what its pinned test asserts; a person reads the test for that.

A row whose Pinned is `none` is held by nothing.
Its Today is what one person saw on Windows 11, or read in the code where it says *read*, and it can be stale.
Each such row is to get a test of its own, the rows that differ first.

## States

| State | Meaning |
|---|---|
| no config | `config.toml` does not exist |
| fresh | config exists, `enabled` is empty |
| enabled | a tool is in `enabled`, its links not yet made |
| applied | the tool's links exist and are correct |
| occupied | a file or directory the user owns sits at a destination |
| damaged config | `config.toml` does not parse, or a key has the wrong type or is missing |
| damaged registry | `dotfm.toml` does not parse, is missing, or no longer names an enabled tool |
| source gone | a link's source was deleted from the dotfiles repository |
| unsupported | the tool's `platforms` excludes this OS |

Not applicable to this program: network (it uses none) and a second device (each machine has its own config; nothing is shared but the dotfiles repository itself).

## `init`

| # | Given | When | Then | Pinned | Today |
|---|---|---|---|---|---|
| I1 | no config, cwd holds `dotfm.toml` | `init` | config is created with this folder as root and an empty `enabled` | none | as Then |
| I2 | no config | `init --dotfiles <dir with dotfm.toml>` | config is created with that root | `init_add_apply_status_remove_flow` (unix) | as Then |
| I3 | no config, cwd has no `dotfm.toml` | `init` | error says to pass `--dotfiles` or to run from the dotfiles folder | none | **D4** the error says "run `dotfm init` first", which is the command just run |
| I4 | no config | `init --dotfiles <dir without dotfm.toml>` | error names the folder; nothing is written | none | as Then (*read*) |
| I5 | config exists | `init` | error; config untouched; `--force` is named | none | as Then |
| I6 | enabled or applied | `init --force` | config is replaced; the user is told that the enabled list is emptied and that existing links stay on disk unmanaged | none | **D8** the list is emptied and the links stay, with no word about either |
| I7 | no config | `--dry-run init` | prints what would be created; no file is written | `given_no_config_when_dry_run_init_then_no_config_is_written` | as Then |
| I8 | enabled | `--dry-run init --force` | prints what would be replaced; config untouched | `given_enabled_tools_when_dry_run_init_force_then_the_enabled_list_is_kept` | as Then |
| I9 | config with a syntax error | `init` | error says the file exists and how to replace it | none | as Then |

## `add`

| # | Given | When | Then | Pinned | Today |
|---|---|---|---|---|---|
| A1 | fresh | `add foo` | `foo` enters `enabled`; told to run `apply` | `init_add_apply_status_remove_flow` (unix) | as Then |
| A2 | enabled | `add foo` again | "already enabled"; config unchanged | none | as Then |
| A3 | fresh | `add foo foo` | enabled once | none | as Then |
| A4 | fresh | `add nosuch bar` | error lists the available tools; neither is enabled | `add_unknown_tool_errors` (unix, one name) | as Then |
| A5 | fresh | `add` with no name | usage error, exit 2 | none | as Then |
| A6 | fresh | `add foo --apply` | enabled, then its links are made | none | as Then (*read*) |
| A7 | fresh | `--dry-run add foo` | prints "enabled foo"; config untouched | `dry_run_does_not_touch_filesystem` (unix) | as Then |
| A8 | fresh | `--dry-run add foo --apply` | previews the links of `foo`; nothing written | `dry_run_add_apply_previews_the_newly_enabled_tool` | as Then |
| A9 | unsupported tool | `add lin` | refused, or enabled with a note that it does nothing on this OS | none | **D7** enabled without a note; `apply` skips it, and `status` then reports its link missing with exit 1 for good |
| A10 | config holds comments and unknown keys | `add bar` | comments and other keys survive | `enable_disable_preserves_format` (leading comment only) | as Then |
| A11 | `enabled = "foo"` (a string) | `add foo` | error naming the key and the type it must have; config untouched | none | **D2** the program panics (`enabled is array`, exit 101) |
| A12 | no config | `add foo` | error says to run `init` | none | as Then |
| A13 | config with a syntax error | `add foo` | error shows the line; config untouched | none | as Then |
| A14 | config without `enabled` | `add foo` | the key is created | none | as Then |
| A15 | the write of the config is interrupted | `add foo` | the old config survives whole | none | **D11** (*read*) the file is written in place, so an interrupted write can leave it cut short |

## `apply`

| # | Given | When | Then | Pinned | Today |
|---|---|---|---|---|---|
| P1 | fresh | `apply` | told nothing is enabled and how to enable; exit 0 | none | as Then |
| P2 | enabled | `apply` | each link is made and named | `init_add_apply_status_remove_flow` (unix) | as Then |
| P3 | applied | `apply` again | every link reported as already correct; nothing changes | `init_add_apply_status_remove_flow` (unix) | as Then |
| P4 | enabled `foo`, `bar` not enabled | `apply bar` | error: not enabled; nothing changes | none | as Then |
| P5 | enabled | `apply nosuch` | error says the tool is unknown | none | as Then in effect; the message says "not enabled", not "unknown" |
| P6 | occupied | `apply` | error names the file and `--force`; the file is untouched | none | as Then |
| P7 | occupied at the second of two links | `apply` | no link of the tool is made; every blocked link is named | `apply_creates_no_link_when_a_later_destination_is_occupied`, `apply_names_every_blocked_link` | as Then |
| P8 | occupied | `apply --force` | the file moves to `<dst>.bak`; the link is made | `ensure_force_backs_up_when_no_backup_exists` | as Then |
| P9 | occupied by a directory | `apply --force` | the directory moves to `<dst>.bak` with its contents | none | as Then |
| P10 | occupied, and `<dst>.bak` exists | `apply --force` | error names the `.bak`; both files untouched | `ensure_force_keeps_an_existing_backup` | as Then |
| P11 | a link points somewhere else | `apply` | the link is re-pointed | `ensure_replaces_wrong_dir_symlink` (windows, a directory link) | as Then (*read*) |
| P12 | source gone | `apply` | error names the missing source; exit 1 | none | as Then |
| P13 | a file sits where a parent folder of a destination is needed | `apply`, and `--dry-run apply` | error names that file; the dry run reports the same | `apply_creates_no_link_when_a_later_parent_cannot_be_created`, `dry_run_apply_reports_a_parent_that_cannot_be_created` | as Then |
| P14 | enabled | `--dry-run apply` | prints what would be linked; nothing changes | `dry_run_does_not_touch_filesystem` (unix) | as Then |
| P15 | applied | `apply --relink` | every correct link is made again | none | as Then for the dry run; the real run was not observed |
| P16 | tool with `post_apply` | `apply` / `--dry-run apply` | the hook runs after the links / is only named | `post_apply_hook_runs_and_respects_dry_run` (unix) | as Then (*read* on Windows) |
| P17 | a `post_apply` hook fails | `apply` | error names the hook; exit 1; links stay | `failing_post_apply_hook_surfaces_error` (unix) | as Then (*read* on Windows) |
| P18 | a hook limited to another OS | `apply` | the hook is skipped | `post_apply_os_filter_is_respected` (unix) | as Then (*read* on Windows) |
| P19 | unsupported tool enabled | `apply` | "skip" with the reason; exit 0 | none | as Then |
| P20 | enabled tool no longer in the registry | `apply` | warning names it; other tools still apply; exit 1 | none | as Then |
| P21 | registry does not parse | `apply` | error shows the file and line | none | as Then |
| P22 | registry missing, or root folder gone | `apply` | error names the root | none | as Then |
| P23 | no config / damaged config | `apply` | error says to run `init` / shows the line | none | as Then |
| P24 | two tools, one blocked | `apply` | the other tool is applied; exit 1 | none | as Then (*read*) |
| P25 | symlinks cannot be made (Windows without Developer Mode or elevation) | `apply` | error says why and what to turn on | none | not observed; `doctor` reports the mode, `apply` passes on the system's error (*read*) |

## `remove`

| # | Given | When | Then | Pinned | Today |
|---|---|---|---|---|---|
| R1 | applied | `remove foo` | its links are deleted; `foo` leaves `enabled` | `init_add_apply_status_remove_flow` (unix) | as Then |
| R2 | applied | `--dry-run remove foo` | names what would be deleted; links and config untouched | none | as Then; the last line reads "disabled foo" although nothing was disabled |
| R3 | enabled, links never made | `remove foo` | disabled; told there was nothing to delete | none | as Then; exit code is 2 |
| R4 | a destination was replaced by the user's own file | `remove foo` | that file is kept and named; the tool's other links are deleted; disabled | none | as Then; exit code is 2 |
| R5 | not enabled, or unknown name | `remove foo` | "not enabled"; nothing changes | none | as Then; an unknown name gets the same words |
| R6 | source gone | `remove foo` | the dangling link is deleted | none | **D6** on Windows the link is kept and the reason given is "points outside dotfiles_root", which is untrue; the tool is disabled, so nothing manages the link any more |
| R7 | enabled tool no longer in the registry | `remove bar` | disabled; told that its links cannot be found and stay on disk | none | **D9** disabled with "not in registry anymore"; no word that the links stay |
| R8 | registry missing or damaged | `remove foo` | error; config untouched | none | as Then |
| R9 | tool with `script` and no `unscript` | `remove foo` | warning that manual cleanup may be needed | none | as Then (*read*) |
| R10 | two tools named, the second fails part-way | `remove foo bar` | config matches what was really removed | none | **D10** (*read*) the config is saved only at the end, so after an error `foo` stays enabled though its links are gone |
| R11 | `enabled = "foo"` | `remove foo` | error naming the key and the type | none | **D2** says "not enabled: foo", exit 0 |

## `status`, `list`, `diff`, `doctor`

| # | Given | When | Then | Pinned | Today |
|---|---|---|---|---|---|
| S1 | fresh | `status` | "no tools enabled"; exit 0 | none | as Then |
| S2 | applied | `status` | every link ok; exit 0 | `init_add_apply_status_remove_flow` (unix) | as Then |
| S3 | enabled, or occupied | `status` | each link missing / in conflict; exit 1 | none | as Then |
| S4 | source gone | `status`, `diff` | the link is reported as broken | none | **D5** both report it ok and in sync, exit 0; only `apply` says the source is missing |
| S5 | unsupported tool enabled | `status` | shown as not for this OS; not counted as a fault | none | **D7** its link is reported missing, exit 1 |
| S6 | enabled tool no longer in the registry | `status`, `diff` | named as missing from the registry; exit 1 | `diff_reports_each_layer` (unix, diff only) | as Then |
| S7 | `enabled = "foo"` | `status` | error naming the key and the type | none | **D2** "no tools enabled", exit 0 |
| S8 | config without `dotfiles_root` | `status` | error says the key is missing | none | **D4** the error says to pass `--dotfiles` or run `init`, and `init` then refuses because the config exists |
| L1 | any config | `list` | every tool with an enabled mark, its description, and an OS note | none | as Then (*read*) |
| L2 | no config, cwd holds `dotfm.toml` | `list` | the tools, none marked | none | as Then |
| L3 | no config, elsewhere | `list` | error says how to point at a root | none | as Then |
| L4 | config with a syntax error | `list` | error shows the file and line | none | **D3** says "no config found", which is untrue |
| F1 | applied | `diff` | registry drift and link drift, all in sync; exit 0 | `diff_reports_each_layer` (unix) | as Then |
| F2 | occupied by a file | `diff --content` | the difference between the file and the source | `diff_content_flag_shows_unified_diff` (unix) | as Then (*read* on Windows) |
| F3 | applied | `diff nosuch` | error: unknown tool | none | **D13** prints the headings and nothing else, exit 0 |
| F4 | `bar` not enabled | `diff bar` | says it is not enabled, or shows what enabling would link | none | shows its link as missing, exit 1, under the heading for enabled tools |
| C1 | applied | `doctor` | environment, links and (Windows) Developer Mode, one line each | none | as Then (*read*) |
| C2 | tool without a doctor script | `doctor foo` | says the tool has no doctor script | none | **D13** prints nothing, exit 0 |
| C3 | unknown tool | `doctor nosuch` | "not in registry"; exit 1 | none | as Then |
| C4 | a doctor script fails | `doctor foo` | says so; exit 2 | none | as Then (*read*) |
| C5 | applied | `doctor --no-generic foo` | only the doctor script of `foo` runs; the generic checks are skipped | none | as Then (*read*) |

## Command line

| # | Given | When | Then | Pinned | Today |
|---|---|---|---|---|---|
| X1 | any | no subcommand, an unknown one, or an unknown flag | usage error naming the mistake; exit 2 | none | as Then |
| X2 | any | `--help`, `--version` | the subcommands / the version of the build | `help_lists_subcommands`, `version_is_printed` | as Then |
| X3 | any | `doctor --all foo` | error: the two cannot be combined | none | as Then |
| X4 | config points at root A | `--dotfiles B <command>` | root B is used for this run only | none | as Then |
| X5 | any | the run is interrupted (Ctrl+C) during `apply` | links made so far stay; a rerun finishes the rest | none | as Then (*read*: each link is one step and `apply` is safe to repeat) |
| X6 | any | `--verbose <command>` | more detail about what the command does is printed | none | **D14** (*read*) nothing more is printed: the program writes no log line at any level |
| X7 | any | `--icons plain <command>`, `--icons nerd <command>` | the marks in the output are ASCII / Nerd Font glyphs, whatever `NERD_FONT` says | `icon_resolution` | as Then (*read*) |

## Rows that differ from what the user expects

Ordered with loss of the user's data first, then untrue statements, then the rest.

| Id | Rows | What the user meets |
|---|---|---|
| D11 | A15 | the config is written in place; an interrupted write can cut it short (*read*) |
| D10 | R10 | after an error part-way through `remove`, the config still lists a tool whose links are gone (*read*) |
| D6 | R6 | on Windows `remove` leaves a dangling link, gives an untrue reason, and disables the tool anyway |
| D5 | S4 | `status` and `diff` call a link ok whose source no longer exists |
| D3 | L4 | `list` says no config was found when the config exists and does not parse |
| D2 | A11, R11, S7 | `enabled` of the wrong type: `add` panics; `status` and `remove` act as if nothing were enabled |
| D9 | R7 | `remove` of a tool dropped from the registry leaves its links without saying so |
| D8 | I6 | `init --force` empties the enabled list and leaves the links, without saying so |
| D7 | A9, S5 | a tool not for this OS can be enabled, and `status` then fails for good |
| D4 | I3, S8 | the error tells the user to run `init` when `init` is what failed or cannot help |
| D13 | F3, C2 | `diff nosuch` and `doctor <tool without script>` print nothing and exit 0 |
| D14 | X6 | `--verbose` prints nothing more than a run without it (*read*) |
