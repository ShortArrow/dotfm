# Behaviour table

What a user can do with `dotfm`, in each state that changes the outcome, and what they expect to happen.
Each row is one Given / When / Then.
**Pinned** names the tests that fail if the row stops holding; a note in parentheses says where a test does not run (`unix`, `windows`) or which part of the row it covers.
**Today** says whether the current behaviour matches Then.
A row that differs carries an id (`D4`…), has `none (differs today)` as Pinned, and names the test that shows today's behaviour; the rows are listed again at the end.

## What keeps this table true

`tests/behaviour_table.rs` runs with `cargo test` and fails when:

- a Pinned cell names something that is not a test, or a row that holds names no test;
- a row that differs names no test that shows what happens today;
- a test in `tests/` named by a row does not run the subcommand and flags of the row's When;
- a subcommand or a long flag in the clap definition (`src/cli.rs`) appears in no When cell (`help`, `--help` and `--version`, which clap adds, are not counted);
- a row id is used twice, or the list at the end and the ids in the Today column name different rows.

It does not check that the assertions of a test are the row's Then; that is compared by reading the test beside its row.

Behaviour that no row describes shows as a change to the code that no test notices.
`cargo mutants -j 1` (cargo-mutants 27.1.0), run at the root of the repository, prints each such change as `MISSED`.
On Windows it prints sixteen, of 315 changes tried. Four change nothing a user can see, or are named by a row:

- `replace < with <= in Config::disable`: the extra turn of the loop finds no entry, so nothing a user can see changes;
- `replace init_tracing with ()`: the program writes no log line, which row X6 lists as a difference;
- `replace Config::set_dotfiles_root with ()`: no command calls that function;
- `replace match guard error.kind() == std::io::ErrorKind::NotFound with true in replace`: a config that cannot be opened for writing would count as absent. On Windows the move over a read-only file is refused as well, so the user sees the same error. On Linux and macOS the test of row A18 fails, and CI runs it there.

Twelve are in functions that Windows does not compile, so the run there cannot notice them. On Linux and macOS, or on macOS alone, a test fails for each, and CI runs them there:

- `replace create_symlink -> Result<()> with Ok(())` in the `create_symlink` for Unix: the tests that make a link fail;
- `replace has_other_names -> std::io::Result<bool> with Ok(true)`, `with Ok(false)`, and `replace > with ==`, `with <`, `with >=` in the `has_other_names` for Unix: when every config counts as having a second name the tests of row A15 fail, and when none does the test of row A23 fails;
- `replace name_on_disk -> Option<OsString> with None`, `with Some(Default::default())`, and twice `replace == with != in name_on_disk` in the `name_on_disk` for Unix: with the first two and the first `!=`, many tests of `apply` fail; with the second `!=`, the test of row P58 fails on macOS, where a folder ignores letter case;
- `replace keep_owner -> std::io::Result<()> with Ok(())` and `replace == with != in keep_owner`: the test of row A22 fails.

One change is printed as `TIMEOUT`, which counts as noticed: `replace += with *= in Config::disable` makes the loop endless.

Twelve rows are held by less than the event they describe; each says so in its Pinned cell.
A15: the interrupted write is fed in as a write that fails part-way, not provoked by stopping the program.
A22 and A24: the tests need `sudo` without a password; where that is missing they check nothing. The CI machines have it.
C1: the exit code of `doctor` follows the machine's Developer Mode on Windows, and the test expects the half the machine has.
C6, C8, C10 and C12: on a Windows machine with Developer Mode off, `doctor` exits 1 whatever else is wrong, so there only the marked lines show the row; elsewhere the exit code shows it too.
P25: the refusal to create a symlink is fed in as the system's error code, not provoked.
P30 and R12: the unreadable destination is a path with a NUL character, not a folder the user may not enter.
R16: Windows takes the `..` out of the path in a link without looking at the disk, so there the link simply points outside and the test cannot fail; Linux and macOS hold the row.

The config is written in place, so that row A15 does not hold, in five cases and no other:

- its folder takes no new file, or the name of the second file (`.config.toml.tmp-<pid>`) is held by something that cannot be deleted (row A20);
- the second file is not let into the config's place, as when another program holds the config open on Windows (row A21);
- the config has a second name (row A23);
- on Linux and macOS, the config belongs to another owner, whom the second file cannot be given (row A24);
- the permissions of the config cannot be copied to the second file. This case has no row and no test, because nothing here can provoke it.

In each of them nothing has been written when the choice is made, or, in the second, the complete new text exists. Once text has gone to the second file, a failure to write or to flush it is an error and the config is not touched.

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
| I1 | no config, cwd holds `dotfm.toml` | `init` | config is created with this folder as root and an empty `enabled` | `given_no_config_in_the_dotfiles_folder_when_init_then_the_config_names_that_folder` | as Then |
| I2 | no config | `init --dotfiles <dir with dotfm.toml>` | config is created with that root | `given_no_config_when_init_dotfiles_then_the_config_names_that_root`, `init_add_apply_status_remove_flow` (unix) | as Then |
| I3 | no config, cwd has no `dotfm.toml` | `init` | error says to pass `--dotfiles` or to run from the dotfiles folder | none (differs today) | **D4** the error says "run `dotfm init` first", which is the command just run; shown by `given_no_config_outside_a_dotfiles_folder_when_init_then_today_the_error_says_to_run_init` |
| I4 | no config | `init --dotfiles <dir without dotfm.toml>` | error names the folder; nothing is written | `given_a_folder_without_registry_when_init_dotfiles_then_the_folder_is_named_and_nothing_written` | as Then |
| I5 | config exists | `init` | error; config untouched; `--force` is named | `given_a_config_when_init_then_it_is_kept_and_force_is_named` | as Then |
| I6 | enabled with two tools, one applied | `init --force` | config is replaced with an empty enabled list; prints which tools the list held, that any links made for them stay on disk unmanaged, and the command that puts them back in the list; the links stay on disk; that command enables them again; exit 0 | `given_enabled_tools_when_init_force_then_the_tools_are_named_and_their_links_said_to_stay` | as Then |
| I7 | no config | `--dry-run init` | prints what would be created; no file is written | `given_no_config_when_dry_run_init_then_no_config_is_written` | as Then |
| I8 | enabled | `--dry-run init --force` | prints what would be replaced; config untouched; prints which tools the list holds and that any links made for them would stay on disk unmanaged | `given_enabled_tools_when_dry_run_init_force_then_the_enabled_list_is_kept`, `given_enabled_tools_when_dry_run_init_force_then_the_tools_are_named_and_nothing_changes` | as Then |
| I9 | config with a syntax error | `init` | error says the file exists and how to replace it | `given_a_config_that_does_not_parse_when_init_then_the_error_says_it_exists_and_names_force` | as Then |
| I10 | the config is a symlink to a file kept elsewhere | `init --force` | the link stays a link; the file it points to is replaced | `given_a_config_reached_through_a_link_when_init_force_then_the_link_stays_and_its_file_is_replaced` | as Then |
| I11 | the config is a symlink to a file that does not exist | `init` | the file is created where the link points; the link stays | `given_a_config_link_whose_file_is_gone_when_init_then_the_file_is_made_where_the_link_points` | as Then |
| I12 | config with an empty enabled list and a comment line | `init --force` | config is replaced (the comment is gone); nothing is printed about tools or links; exit 0 | `given_an_empty_enabled_list_when_init_force_then_nothing_is_said_about_tools_or_links` | as Then |
| I13 | config that cannot be read (a syntax error), links on disk | `init --force`, and `--dry-run init --force` | config is replaced (or, in the dry run, kept); prints that the old config could not be read so the tools that were enabled cannot be named, and that links made earlier stay on disk; exit 0 | `given_a_config_that_cannot_be_read_when_init_force_then_it_says_so_and_that_links_stay` | as Then |
| I14 | no config | `init --force`, and `--dry-run init --force` | the same lines as without --force; nothing is printed about tools or links; exit 0 | `given_no_config_when_init_force_then_only_the_usual_lines_are_printed` | as Then |

## `add`

| # | Given | When | Then | Pinned | Today |
|---|---|---|---|---|---|
| A1 | fresh | `add foo` | `foo` enters `enabled`; told to run `apply` | `given_a_fresh_config_when_add_then_the_tool_is_enabled_and_apply_is_named`, `init_add_apply_status_remove_flow` (unix) | as Then |
| A2 | enabled | `add foo` again | "already enabled"; config unchanged | `given_an_enabled_tool_when_add_again_then_it_says_already_enabled_and_keeps_the_config` | as Then |
| A3 | fresh | `add foo foo` | enabled once | `given_a_fresh_config_when_add_names_a_tool_twice_then_it_is_enabled_once` | as Then |
| A4 | fresh | `add nosuch bar` | error lists the available tools; neither is enabled | `given_a_fresh_config_when_add_names_an_unknown_tool_and_a_known_one_then_neither_is_enabled`, `add_unknown_tool_errors` (unix, one name) | as Then |
| A5 | fresh | `add` with no name | usage error, exit 2 | `given_a_fresh_config_when_add_without_a_name_then_it_is_a_usage_error` | as Then |
| A6 | fresh | `add foo --apply` | enabled, then its links are made | `given_a_fresh_config_when_add_apply_then_the_tool_is_enabled_and_linked` | as Then |
| A7 | fresh | `--dry-run add foo` | prints only "would enable foo"; no hint to run `dotfm apply`; config untouched | `given_a_fresh_config_when_dry_run_add_then_it_says_the_tool_would_be_enabled` | as Then |
| A8 | fresh | `--dry-run add foo --apply` | previews the links of `foo`; nothing written | `dry_run_add_apply_previews_the_newly_enabled_tool` | as Then |
| A9 | unsupported tool | `add elsewhere` | enabled, with a note that the tool is not for this OS and that `dotfm apply` skips it; no hint to run `apply`; exits 0 | `given_a_tool_not_for_this_os_when_add_then_it_is_enabled_with_a_note_and_no_apply_hint` | as Then |
| A10 | config holds comments and unknown keys | `add bar` | comments and other keys survive | `given_a_config_with_a_comment_and_an_unknown_key_when_add_then_both_survive`, `enable_disable_preserves_format` (leading comment only) | as Then |
| A11 | `enabled = "foo"` (a string) | `add foo` | error names the file and says `enabled` must be an array of strings, but it is a string; nothing is printed on stdout; exit 1; config untouched | `given_enabled_is_a_string_when_add_then_the_key_and_its_type_are_named_and_the_config_kept` | as Then |
| A12 | no config | `add foo` | error says to run `init` | `given_no_config_when_add_then_the_error_says_to_run_init` | as Then |
| A13 | config with a syntax error | `add foo` | error shows the line; config untouched | `given_a_config_that_does_not_parse_when_add_then_the_line_is_shown_and_the_config_kept` | as Then |
| A14 | config without `enabled` | `add foo` | the key is created | `given_a_config_without_enabled_when_add_then_the_key_is_created` | as Then |
| A15 | the write of the config is interrupted | `add foo` | the old config survives whole | `given_a_write_that_stops_part_way_when_the_config_is_written_then_the_old_file_is_whole_and_alone` (the interruption is fed in as a write that fails part-way, not provoked), `given_a_flush_that_fails_when_the_config_is_written_then_the_old_file_is_whole_and_alone` (a full disk reported when the file is flushed, fed in the same way), `given_a_config_when_add_then_it_is_replaced_in_one_step_and_no_other_file_is_left` | as Then, where the config can be replaced in one step; the five cases where it is written in place instead are listed under "What keeps this table true" |
| A16 | enabled `foo` | `add bar` | `enabled` lists both, in alphabetical order | `given_an_enabled_tool_when_add_another_then_the_enabled_list_is_in_alphabetical_order` | as Then |
| A17 | the config is a symlink to a file kept elsewhere (by a full path, by a relative path, or through a second link) | `add foo` | every link stays a link; the file they lead to lists `foo` | `given_a_config_reached_through_a_link_when_add_then_the_link_stays_and_its_file_is_updated`, `given_a_config_reached_through_a_relative_link_when_add_then_the_link_stays_and_its_file_is_updated`, `given_a_config_reached_through_two_links_when_add_then_both_stay_and_the_file_is_updated` | as Then |
| A18 | the config is read-only | `add foo` | error names the config; config untouched | `given_a_config_that_is_read_only_when_add_then_error_and_the_config_is_kept` | as Then |
| A19 | the config has permissions narrower or wider than a new file gets: only its owner may read it, or its group may write it (Linux and macOS) | `add foo` | the permissions are as they were | `given_a_config_only_its_owner_may_read_when_add_then_it_stays_so` (unix), `given_a_config_its_group_may_write_when_add_then_it_stays_so` (unix) | as Then |
| A20 | the folder of the config takes no new file (Linux and macOS) | `add foo` | `foo` enters `enabled`, as before the config was replaced in one step | `given_a_config_folder_that_takes_no_new_file_when_add_then_the_config_is_written_as_before` (unix) | as Then; the config is written in place here, so row A15 does not hold in such a folder |
| A21 | another program has the config open and lets others write it but not replace it (Windows) | `add foo` | `foo` enters `enabled` | `given_another_program_holds_the_config_open_when_add_then_the_tool_is_enabled` (windows) | as Then; the config is written in place here, so row A15 does not hold while it is held open |
| A22 | the config belongs to the user; the command is run as root (Linux and macOS) | `add foo` | the config still belongs to the user | `given_the_users_config_when_add_runs_as_root_then_the_user_still_owns_it` (unix; runs only where sudo asks for no password, as in CI) | as Then |
| A23 | the config has a second name (a hard link), as when it is hard-linked into the dotfiles repository | `add foo` | both names show the new list | `given_a_config_with_a_second_name_when_add_then_both_names_show_the_new_list` | as Then; the config is written in place, so row A15 does not hold for such a config |
| A24 | the config belongs to another owner, and the user may write it (Linux and macOS) | `add foo` | `foo` enters `enabled`; the owner stays | `given_a_config_of_another_owner_that_the_user_may_write_when_add_then_the_owner_stays` (unix; runs only where sudo asks for no password, as in CI) | as Then; the config is written in place here, so row A15 does not hold for such a config |
| A25 | fresh | `--dry-run add foo --apply` | prints "would enable foo" first, then previews foo's links; no link is made; config untouched | `given_a_fresh_config_when_dry_run_add_apply_then_would_enable_comes_before_the_preview` | as Then |
| A26 | `foo` is enabled | `--dry-run add foo bar` | says that `bar` would be enabled and that `foo` is already enabled; config untouched | `given_an_enabled_tool_when_dry_run_add_it_and_another_then_only_the_other_would_be_enabled` | as Then |
| A27 | `enabled = ["foo", 1]`, an entry that is not a string | `add bar` | error names the file and says `enabled` must be an array of strings, but entry 2 is an integer; exit 1; config untouched | `given_enabled_holds_a_number_when_add_then_the_entry_is_named_and_the_config_kept` | as Then |
| A28 | one unsupported tool and one supported tool, fresh | `add elsewhere foo` | both enabled; note only for the unsupported tool; hint printed | `given_a_tool_not_for_this_os_and_one_that_is_when_add_both_then_only_the_first_gets_a_note` | as Then |
| A29 | fresh config, with the tool `elsewhere` unsupported | `--dry-run add elsewhere` | would enable; note says it is not for this OS; config untouched | `given_a_tool_not_for_this_os_when_dry_run_add_then_the_note_is_printed_and_the_config_kept` | as Then |
| A30 | fresh config, with the tool `elsewhere` unsupported | `add elsewhere --apply` | enabled, then apply says it is skipped; no note besides; no link; exit 0 | `given_a_tool_not_for_this_os_when_add_apply_then_only_apply_says_it_is_skipped` | as Then |
| A31 | fresh config, with the tool `elsewhere` unsupported | `add elsewhere elsewhere` | enabled once, one note only | `given_a_tool_not_for_this_os_when_add_names_it_twice_then_the_note_is_printed_once` | as Then |

## `apply`

| # | Given | When | Then | Pinned | Today |
|---|---|---|---|---|---|
| P1 | fresh | `apply` | told nothing is enabled and how to enable; exit 0 | `given_a_fresh_config_when_apply_then_it_says_nothing_is_enabled_and_how_to_enable` | as Then |
| P2 | enabled | `apply` | each link is made and named | `given_an_enabled_tool_when_apply_then_each_link_is_made_and_named`, `init_add_apply_status_remove_flow` (unix) | as Then |
| P3 | applied | `apply` again | every link reported as already correct; nothing changes | `given_applied_links_when_apply_again_then_each_is_reported_correct_and_nothing_changes`, `init_add_apply_status_remove_flow` (unix) | as Then |
| P4 | enabled `foo`, `bar` not enabled | `apply bar` | error: not enabled; nothing changes | `given_a_tool_that_is_not_enabled_when_apply_names_it_then_error_and_no_link` | as Then |
| P5 | enabled | `apply nosuch` | error says the tool is unknown | none (differs today) | **D15** the error says the tool is not enabled, the words a known tool gets; no link is made; shown by `given_an_unknown_name_when_apply_names_it_then_today_the_error_says_not_enabled` |
| P6 | occupied | `apply` | error names the file and `--force`; the file is untouched | `given_a_file_at_a_destination_when_apply_then_the_file_and_force_are_named_and_the_file_kept` | as Then |
| P7 | occupied at the second of two links | `apply` | no link of the tool is made; every blocked link is named | `apply_creates_no_link_when_a_later_destination_is_occupied`, `apply_names_every_blocked_link` | as Then |
| P8 | occupied | `apply --force` | the file moves to `<dst>.bak`; the link is made | `given_a_file_at_a_destination_when_apply_force_then_it_moves_to_bak_and_the_link_is_made`, `ensure_force_backs_up_when_no_backup_exists` (the move to the backup only) | as Then |
| P9 | occupied by a directory | `apply --force` | the directory moves to `<dst>.bak` with its contents | `given_a_directory_at_a_destination_when_apply_force_then_it_moves_to_bak_with_its_contents` | as Then |
| P10 | occupied, and `<dst>.bak` exists | `apply --force` | error names the `.bak`; both files untouched | `ensure_force_keeps_an_existing_backup` | as Then |
| P11 | a link points somewhere else | `apply` | the link is re-pointed | `given_a_link_that_points_somewhere_else_when_apply_then_it_is_pointed_at_the_source`, `ensure_replaces_wrong_dir_symlink` (windows, a directory link) | as Then |
| P12 | source gone | `apply` | error names the missing source; exit 1 | `given_a_source_that_is_gone_when_apply_then_the_source_is_named_and_exit_is_1` | as Then |
| P13 | a file sits where a parent folder of a destination is needed | `apply`, and `--dry-run apply` | error names that file; the dry run reports the same | none (differs today) | **D17** on Linux and macOS the error is the system's "Not a directory" for the destination and does not name the file in the way; no link is made; shown by `given_a_file_where_a_folder_is_needed_when_apply_then_today_the_blocking_file_is_not_named`; on Windows the row holds, by `given_a_file_where_a_folder_is_needed_when_apply_or_dry_run_apply_then_that_file_is_named`; that no link is made is also held by `apply_creates_no_link_when_a_later_parent_cannot_be_created` and `dry_run_apply_reports_a_parent_that_cannot_be_created` |
| P14 | enabled | `--dry-run apply` | prints what would be linked; nothing changes | `given_an_enabled_tool_when_dry_run_apply_then_the_links_are_named_and_none_is_made` | as Then |
| P15 | applied | `apply --relink` | every correct link is made again and still points at its source | `given_applied_links_when_apply_relink_then_each_link_is_made_again_and_still_correct` | as Then |
| P16 | tool with `post_apply` | `apply` / `--dry-run apply` | the hook runs after the links / is only named | `given_a_tool_with_a_hook_when_apply_then_it_runs_and_when_dry_run_apply_it_is_only_named`, `post_apply_hook_runs_and_respects_dry_run` (unix) | as Then |
| P17 | a `post_apply` hook fails | `apply` | error names the hook; exit 1; links stay | `given_a_hook_that_fails_when_apply_then_the_hook_is_named_exit_is_1_and_the_links_stay`, `failing_post_apply_hook_surfaces_error` (unix) | as Then |
| P18 | a hook limited to another OS | `apply` | the hook is skipped | `given_a_hook_for_another_os_when_apply_then_the_hook_is_skipped`, `post_apply_os_filter_is_respected` (unix) | as Then |
| P19 | unsupported tool enabled | `apply` | "skip" with the reason; exit 0 | `given_an_enabled_tool_not_for_this_os_when_apply_then_it_is_skipped_with_the_reason` | as Then |
| P20 | enabled tool no longer in the registry | `apply` | warning names it; other tools still apply; exit 1 | `given_an_enabled_tool_gone_from_the_registry_when_apply_then_it_is_named_and_others_applied` | as Then |
| P21 | registry does not parse | `apply` | error shows the file and line | `given_a_registry_that_does_not_parse_when_apply_then_the_file_and_line_are_shown` | as Then |
| P22 | registry missing, or root folder gone | `apply` | error names the root | `given_no_registry_or_no_root_folder_when_apply_then_the_root_is_named` | as Then |
| P23 | no config / damaged config | `apply` | error says to run `init` / shows the line | `given_no_config_or_one_that_does_not_parse_when_apply_then_init_or_the_line_is_named` | as Then |
| P24 | two tools, one blocked | `apply` | the other tool is applied; exit 1 | `given_two_tools_and_one_blocked_when_apply_then_the_other_is_applied_and_exit_is_1` | as Then |
| P25 | symlinks cannot be made (Windows without Developer Mode or elevation) | `apply` | error says why and what to turn on | `given_windows_refuses_the_privilege_when_a_link_is_made_then_the_error_names_what_to_turn_on` (windows; the refusal is fed in as the system's error code 1314, not provoked) | as Then |
| P26 | tool with `script` | `apply` / `--dry-run apply` | the script runs / is only named | `given_a_tool_with_a_script_when_apply_then_it_runs_and_when_dry_run_apply_it_is_only_named` | as Then |
| P27 | the `script` of a tool fails | `apply` | error names the script; exit 1 | `given_a_script_that_fails_when_apply_then_the_script_is_named_and_exit_is_1` | as Then |
| P28 | a tool whose `platforms`, and a hook whose `os`, name this OS | `apply` | the tool is linked and the hook runs; `list` adds no OS note | `given_a_tool_and_a_hook_that_name_this_os_when_apply_then_the_tool_is_linked_and_the_hook_runs` | as Then |
| P29 | a destination written with `$HOME` where only `USERPROFILE` is set (Windows), or with `$USERPROFILE` where only `HOME` is set | `apply` | both names mean the home folder | `given_only_one_of_home_and_userprofile_is_set_when_apply_then_the_other_name_means_the_same` | as Then |
| P30 | a destination whose state cannot be read (for a reason other than its absence) | `apply`, `--dry-run apply` | error names the destination; it is not taken for absent | `given_a_destination_that_cannot_be_examined_when_ensured_then_it_is_an_error_not_absent` (the unreadable path is one with a NUL character, which every system refuses; a folder the user may not enter is not built) | as Then |
| P31 | `enabled = "foo"` | `apply` | the same error as A11; no link is made; exit 1 | `given_enabled_is_a_string_when_apply_then_the_key_and_its_type_are_named_and_no_link_made` | as Then |
| P32 | a hand-made relative link to the source, including through a linked folder | `apply` | the link is already correct and stays as written; exit 0 | `given_a_link_made_by_hand_with_a_relative_target_when_apply_then_it_is_left_as_it_is`, `given_a_relative_link_in_a_folder_that_is_a_link_when_status_diff_or_apply_then_it_is_ok` | as Then |
| P33 | a hand-made broken relative link whose path would lead to the source from the dotfiles folder | `apply`, started inside the dotfiles folder | the link is pointed at the source; exit 0 | `given_a_broken_relative_link_when_apply_in_the_dotfiles_folder_then_it_is_pointed_at_the_source` | as Then |
| P34 | Windows only: same Given as S18 | `apply` | the link is pointed at the source; exit 0 | `given_a_relative_link_written_with_forward_slashes_when_status_or_apply_then_wrong_and_repaired` (windows) | as Then |
| P35 | destination is the source file or folder itself | `apply`, `apply --force`, `apply --relink`, `--dry-run apply --force` | report it as already correct; the source is unchanged; no `.bak` is made; exit 0 | `given_the_destination_is_the_source_file_itself_when_apply_then_it_is_ok_and_kept`, `given_the_destination_is_the_source_folder_itself_when_apply_then_it_is_ok_and_kept` | as Then |
| P36 | destination is the source itself and the source is a link | `apply --relink` | reports it as already correct; the link stays as it is; exit 0 | `given_the_destination_is_the_source_and_a_link_when_apply_relink_then_it_is_ok_and_kept` | as Then |
| P37 | Windows only; the source is a relative link; its folder is reached through a junction, so the destination is the source itself; the link does not work from there | `apply` | error names the destination and the source; nothing changes; exit 1 | `given_the_destination_is_the_source_link_behind_a_junction_when_apply_then_error_and_it_is_kept` (windows) | as Then |
| P38 | the source is a link to the ordinary file at the destination | `apply --force` | reports it as already correct; the file and link stay; exit 0 | `given_the_source_is_a_link_to_the_file_at_the_destination_when_apply_force_then_it_is_kept` | as Then |
| P39 | the source is a link to the link at the destination, which leads to a file elsewhere | `apply --relink` | reports it as already correct; both links stay; exit 0 | `given_the_source_is_a_link_to_the_link_at_the_destination_when_apply_relink_then_it_is_kept` | as Then |
| P40 | the folder at the destination contains the source | `apply --force`, `--dry-run apply --force` | report an error naming the destination and source; nothing moves; exit 1 | `given_the_destination_folder_holds_the_dotfiles_when_apply_force_then_error_and_it_is_kept` | as Then |
| P41 | a tool lists a folder first and then a file inside that folder | `apply` | links the folder, then reports the file as already correct; exit 0 | `given_a_tool_that_links_a_folder_and_a_file_in_it_when_apply_then_both_are_ok` | as Then |
| P42 | the destination is a link on the path through which the dotfiles folder is reached | `apply`, `--dry-run apply` | error names the destination and source; the link stays unchanged; exit 1 | `given_the_destination_is_a_link_the_dotfiles_are_reached_through_when_apply_then_it_is_kept` | as Then |
| P43 | the destination folder contains the dotfiles, and `dotfiles_root` reaches them through a link elsewhere | `apply --force` | error names the destination and source; nothing moves; exit 1 | `given_a_destination_folder_holding_the_dotfiles_through_a_link_when_apply_force_then_it_is_kept` | as Then |
| P44 | the destination is a second link beside the link used to reach the dotfiles, and leads to the same folder | `apply` | the link is pointed at the source; exit 0 | `given_a_second_link_to_the_dotfiles_at_the_destination_when_apply_then_it_is_pointed_at_the_source` | as Then |
| P45 | Windows only: the source is a relative link inside a junction and leads to the destination link | `apply --relink` | reports it as already correct; the link stays unchanged; exit 0 | `given_a_source_link_in_a_junction_leads_to_the_destination_when_apply_relink_then_it_is_kept` (windows) | as Then |
| P46 | Windows only: the destination path ends with a slash, the source is a folder, and an old link to another folder is at the destination, which may no longer exist | `apply` | the link points to the source; the old link is gone; nothing is put in the other folder; exit 0 | `given_a_destination_that_ends_in_a_slash_when_apply_then_the_old_link_is_replaced_and_gone` (windows) | as Then |
| P47 | Windows only: a link to another folder is at the destination, and Windows does not allow the link to be deleted because it is read-only | `apply` | error; the old link is back in its place and nothing else is left beside it; exit 1 | `given_an_old_link_that_cannot_be_deleted_when_apply_then_error_and_the_old_link_is_back` (windows) | as Then |
| P48 | Windows only: the path given with `--dotfiles` names a link and leaves it again with `..` (such as `lnk/../real`), and the destination is that link, which leads to another folder | `apply` | the link points to the source because Windows does not go through the link to reach the source; exit 0 | `given_a_dotfiles_path_that_names_a_link_and_leaves_it_when_apply_then_that_link_is_replaced` (windows) | as Then |
| P49 | Windows only: the destination is written with its short name, such as `DOTFIL~1`, and is a link on the path through which the dotfiles folder is reached | `apply`, `--dry-run apply` | error names the destination and source; the link stays under its long name; exit 1 | `given_a_destination_written_with_its_short_name_when_apply_then_error_and_the_link_is_kept` (windows) | as Then |
| P50 | the destination ends in `/..` and that place is the dotfiles folder or, on Windows, the link the dotfiles folder is reached through | `apply --force`, `apply --relink`, `--dry-run apply --force` | error; nothing moves; exit 1 | `given_a_destination_that_ends_in_two_dots_when_apply_then_error_and_nothing_is_moved` | as Then |
| P51 | Windows only: the destination ends in a name and `/..` after a link to another folder | `apply` | the link is pointed at the source; nothing is put into the other folder; exit 0 | `given_a_link_in_front_of_two_dots_when_apply_then_that_link_is_pointed_at_the_source` (windows) | as Then |
| P52 | the folder at the destination holds a link on the path through which the dotfiles folder is reached | `apply --force`, `--dry-run apply --force` | error names the destination and source; nothing moves; exit 1 | `given_a_destination_folder_with_the_link_to_the_dotfiles_when_apply_force_then_it_is_kept` | as Then |
| P53 | the destination is a relative path and is a link on the path through which the dotfiles folder is reached | `apply`, `--dry-run apply` | error names the destination and source; the link stays unchanged; exit 1 | `given_a_relative_destination_the_dotfiles_are_reached_through_when_dry_run_then_error` | as Then |
| P54 | the destination is written with a slash at its end, and a folder is there | `apply --force` | the folder is moved to `.bak` beside it, with its contents, and the link is made; exit 0 | `given_a_folder_at_a_destination_that_ends_in_a_slash_when_apply_force_then_it_is_backed_up` | as Then |
| P55 | Windows only: at the destination is an old link that cannot be deleted, stored in other letter case than the destination is written | `apply` | the old link is back under its stored name; exit 1 | `given_an_old_link_in_other_letter_case_that_cannot_be_deleted_when_apply_then_its_name_is_kept` (windows) | as Then |
| P56 | Windows only: the last name of the destination has a colon after one letter, such as `sub/c:s`, and an unrelated file `s` is in the folder where dotfm is started | `apply --force` | the file stays as it is and no link is made in its place | `given_a_destination_name_with_a_colon_when_apply_force_then_no_file_elsewhere_is_touched` (windows) | as Then |
| P57 | Windows only: the destination path is longer than 260 characters, ends in a short name, and is a link on the path through which the dotfiles folder is reached | `apply`, `--dry-run apply` | error names the destination and source; the link stays under its long name; exit 1 | `given_a_very_long_destination_with_a_short_name_when_apply_then_error_and_the_link_is_kept` (windows) | as Then |
| P58 | Windows and macOS only: the destination is written in other letter case than the folder stores it, and is a link on the path through which the dotfiles folder is reached | `apply`, `--dry-run apply` | error names the destination and source; the link stays under its stored name; exit 1 | `given_a_destination_in_other_letter_case_when_apply_then_error_and_the_link_is_kept` (windows, macos) | as Then |
| P59 | macOS only: the destination is written in other letter case than the folder stores it, and other files in the folder are hard links to the file there | `apply --force` | the file the destination names is moved to `.bak` and the link is made in its place; the other files stay; exit 0 | `given_hard_links_and_other_letter_case_when_apply_force_then_only_the_named_file_is_moved` (macos) | as Then |
| P60 | Linux only: the destination is written in other letter case than a file in its folder, and Linux keeps the two names apart | `apply --force` | the link is made under the written name; the file stays as it is; exit 0 | `given_a_file_whose_name_differs_only_in_letter_case_when_apply_force_then_it_is_not_touched` (linux) | as Then |
| P61 | the destination folder is a symlink or junction from outside into the dotfiles folder, and another file is there | `apply`, `apply --force`, `--dry-run apply --force` | error names the destination; the file stays; exit 1 | `given_the_destination_is_another_dotfiles_file_when_apply_force_then_error_and_it_is_kept` | as Then |
| P62 | the destination folder is a symlink or junction from outside into the dotfiles folder, and a relative link to another file is there | `apply`, `apply --force`, `--dry-run apply` | error names the destination; the link stays; exit 1 | `given_the_destination_is_another_dotfiles_link_when_apply_then_error_and_it_is_kept` | as Then |
| P63 | the destination folder is a symlink or junction from outside into the dotfiles folder, and a relative link that leads to the source is there | `apply --relink` | already correct; the link stays; exit 0 | `given_another_dotfiles_link_that_leads_to_the_source_when_apply_relink_then_it_is_kept` | as Then |
| P64 | the destination folder is a symlink or junction from outside into the dotfiles folder, and a link made there by an earlier `apply` has a source that then got another name in the dotfiles folder and in `dotfm.toml` | `apply` | the link is updated; exit 0 | `given_a_link_apply_made_in_a_linked_dotfiles_folder_when_its_source_moves_then_it_is_updated` | as Then |
| P65 | a tool lists a folder first and then a different source for a file inside it | `apply --force` | the folder link is made and stays; error names the destination; the file stays; exit 1 | `given_a_tool_that_links_a_folder_and_another_file_into_it_when_apply_force_then_it_is_kept` | as Then |
| P66 | The home folder (`$HOME` or `$USERPROFILE`) is the dotfiles folder, the path to it goes through a link, and a file is at the destination | `apply --force` | the file is moved to `.bak`, the link is made, exit 0 | `given_the_home_folder_is_the_dotfiles_folder_when_apply_force_then_the_file_is_backed_up`, `given_the_home_folder_is_a_link_to_the_dotfiles_folder_when_apply_force_then_it_is_backed_up`, `given_userprofile_is_a_link_to_the_dotfiles_folder_when_apply_force_then_it_is_backed_up` | as Then |
| P67 | Windows only: the destination folder is a relative link with `..` inside a junction, and leads to a folder of the dotfiles folder with another file | `apply --force` | error names the destination; file stays; exit 1 | `given_a_link_in_a_junction_leads_to_another_dotfiles_file_when_apply_force_then_it_is_kept` (windows) | as Then |
| P68 | The destination folder is a symlink or junction from outside into the dotfiles folder, and a link made there by an earlier `apply` is there | `apply --relink` | the link is made again, exit 0 | `given_a_link_apply_made_in_a_linked_dotfiles_folder_when_apply_relink_then_it_is_made_again` | as Then |
| P69 | destination folder is a symlink or junction from outside into the dotfiles folder, and a link made there by an earlier `apply` is there; then the dotfiles folder got another name, and the user pointed the folder link at the new name | `apply` | the broken link is updated; exit 0 | `given_the_dotfiles_folder_got_another_name_when_apply_then_its_own_link_in_it_is_updated` | as Then |
| P70 | the `dotfiles_root` reaches the dotfiles folder through a link, a second link beside the first or with the same name in another folder leads to the same dotfiles folder, and the destination goes through the second link with another file there | `apply --force` | error names the destination; the file stays; exit 1 | `given_a_second_link_to_the_dotfiles_beside_the_first_when_apply_force_then_its_file_is_kept` | as Then |

## `remove`

| # | Given | When | Then | Pinned | Today |
|---|---|---|---|---|---|
| R1 | applied | `remove foo` | its links are deleted; `foo` leaves `enabled` | `given_applied_links_when_remove_then_the_links_are_deleted_and_the_tool_is_disabled`, `init_add_apply_status_remove_flow` (unix) | as Then |
| R2 | applied | `--dry-run remove foo` | names each link that would be deleted, then prints "would disable foo"; links and config untouched | `given_applied_links_when_dry_run_remove_then_it_says_the_tool_would_be_disabled` | as Then |
| R3 | enabled, links never made | `remove foo` | disabled; each link is named as absent; exit 2 | `given_an_enabled_tool_never_linked_when_remove_then_it_is_disabled_and_each_link_named_absent` | as Then |
| R4 | a destination was replaced by the user's own file | `remove foo` | that file is kept and named; the tool's other links are deleted; disabled; exit 2 | `given_a_destination_replaced_by_the_users_file_when_remove_then_the_file_is_kept_and_named` | as Then |
| R5 | not enabled, or unknown name | `remove foo` | "not enabled" for each name; nothing changes | `given_a_name_that_is_not_enabled_or_unknown_when_remove_then_it_says_so_and_changes_nothing` | as Then |
| R6 | source gone | `remove foo` | the dangling link is deleted | `given_a_source_that_is_gone_when_remove_then_the_dangling_link_is_deleted` (on Linux and macOS the path of the dotfiles root goes through a symlink), `given_a_source_that_is_gone_and_a_plain_root_path_when_remove_then_the_link_is_deleted` | as Then |
| R15 | a destination is a link the user pointed outside the dotfiles folder, and its target is gone | `remove foo` | that link is kept and named as pointing outside; the tool's other links are deleted; exit 2 | `given_a_dangling_link_to_outside_the_dotfiles_folder_when_remove_then_it_is_kept_and_named` | as Then |
| R16 | a destination is a link whose path begins with the dotfiles folder and leaves it again through a folder that does not exist | `remove foo` | that link is kept and named as pointing outside; exit 2 | `given_a_dangling_link_that_leaves_the_dotfiles_folder_again_when_remove_then_it_is_kept` (held on Linux and macOS only) | as Then |
| R17 | a destination is a link of the user's own with a relative path whose target is gone; counted from the folder `dotfm` is started in, the path would lead into the dotfiles folder | `remove foo`, started inside the dotfiles folder | that link is kept and named as pointing outside; exit 2 | `given_a_dangling_relative_link_of_the_users_when_remove_inside_the_dotfiles_folder_then_it_is_kept` | as Then |
| R18 | a destination is a broken relative link that leads from its own folder into the dotfiles folder, to a file that is gone; on Windows, the folder of the link is not reached through a symlink or a junction | `remove foo`, started in another folder | the link is deleted | `given_a_dangling_relative_link_into_the_dotfiles_folder_when_remove_then_it_is_deleted` | as Then |
| R7 | enabled tool no longer in the registry, with its link on disk | `remove bar` | prints that bar is not in the registry anymore, that no link is deleted and links made for bar earlier stay on disk, and how to have dotfm delete them, then "disabled bar"; bar is out of the enabled list; its link stays on disk; exit 0 | `given_an_enabled_tool_gone_from_the_registry_when_remove_then_it_is_disabled_and_told_its_links_stay` | as Then |
| R19 | enabled tool no longer in the registry, with its link on disk | `--dry-run remove bar` | prints that bar is not in the registry anymore, that no link would be deleted and links made for bar earlier would stay on disk, and how to have dotfm delete them, then "would disable bar"; config and link untouched; exit 0 | `given_an_enabled_tool_gone_from_the_registry_when_dry_run_remove_then_it_would_be_disabled_and_nothing_changes` | as Then |
| R20 | two tools enabled and applied, bar is the tool the registry no longer has, and foo is still there | `remove bar foo` | for bar, prints the same note as in R7, with the way to have its links deleted, deletes none of bar's links, and disables bar; foo's links are deleted and foo is disabled; exit 0 | `given_one_of_two_tools_gone_from_the_registry_when_remove_both_then_the_other_is_removed_as_usual` | as Then |
| R21 | bar was removed while the registry lacked it, its link stays on disk; its entry is then put back with another destination, and the tool is added again | `remove bar` | the old link does not stay on disk unreported: it is named as left on disk, or deleted; bar is disabled | none (differs today) | **D19** the new destination is named as absent; the old link stays on disk and no dotfm command reports it; bar is disabled; exit 2; shown by `given_a_tool_removed_without_registry_entry_and_put_back_elsewhere_when_remove_then_today_the_old_link_stays` |
| R8 | registry missing or damaged | `remove foo` | error; config untouched | `given_no_registry_when_remove_then_error_and_the_config_is_kept` | as Then |
| R9 | tool with `script` and no `unscript` | `remove foo` | warning that manual cleanup may be needed; a tool without `script` gets no warning | `given_a_tool_with_script_and_no_unscript_when_remove_then_manual_cleanup_is_warned` | as Then |
| R10 | two tools named, the second fails part-way | `remove foo bar` | config matches what was really removed: `foo` is disabled, and `bar`, whose link could not be deleted, stays enabled; exit 1 | `given_the_second_tool_fails_when_remove_two_then_only_the_first_is_disabled` | as Then |
| R13 | two tools named, the second fails part-way, and the config cannot be written | `remove foo bar` | the error names the link that could not be deleted, and a warning says the config was not saved and why; exit 1 | `given_the_second_tool_fails_and_the_config_is_read_only_when_remove_two_then_both_are_told` | as Then |
| R14 | two tools named, the first fails | `remove bar foo` | error; nothing was removed, so the config is not written | `given_the_first_tool_fails_when_remove_two_then_the_config_is_not_written` | as Then |
| R11 | `enabled = "foo"` | `remove foo` | the same error as A11; exit 1; config untouched | `given_enabled_is_a_string_when_remove_then_the_key_and_its_type_are_named` | as Then |
| R12 | a destination whose state cannot be read (for a reason other than its absence) | `remove foo` | error names the destination; it is not reported as absent | `given_a_destination_that_cannot_be_examined_when_removed_then_it_is_an_error_not_absent` (a path with a NUL character, as in P30) | as Then |
| R22 | the tool was applied, then its `platforms` was changed to leave out this OS | `remove elsewhere` | its link is deleted, tool disabled, exit 0 | `given_an_applied_tool_no_longer_for_this_os_when_remove_then_its_link_is_deleted` | as Then |
| R23 | a hand-made broken relative link in a linked folder whose path would reach the source from the folder name as written, but not from where the folder leads | `remove bar` | the link is kept and reported as pointing outside, or on Windows as one that may point outside; exit 2 | `given_a_broken_relative_link_in_a_folder_that_is_a_link_when_remove_then_it_is_kept` | as Then |
| R24 | a hand-made relative link in a linked folder that works and leads outside dotfiles_root; its path would reach the source only from the folder name as written | `remove bar` | the link is kept and named as pointing outside; exit 2 | `given_a_working_relative_link_to_the_users_file_in_a_folder_that_is_a_link_when_remove_then_it_is_kept` | as Then |
| R25 | Windows only: same Given as S16 | `remove bar` | the link is deleted; exit 0 | `given_a_relative_link_in_a_junction_when_status_or_remove_then_it_is_ok_and_deleted` (windows) | as Then |
| R26 | Windows only, a hand-made broken relative link whose folder is reached through a symlink or junction, wherever its path leads | `remove bar` | the link is kept and reported as a broken link that may point outside, unless it is reported as the source itself or a nearby link with the same target; exit 2 | `given_a_broken_relative_link_in_a_junction_when_status_or_remove_then_it_is_wrong_and_kept` (windows), `given_a_relative_link_in_a_junction_whose_source_is_gone_when_remove_then_it_is_kept` (windows), `given_a_broken_relative_link_in_a_junction_behind_a_linked_folder_when_remove_then_it_is_kept` (windows), `given_a_broken_relative_link_in_a_folder_linked_to_a_junction_when_remove_then_it_is_kept` (windows) | as Then |
| R27 | the folder of the destination is a link into the dotfiles folder, so the destination is the source itself, including another spelling Windows treats as the same, such as `c.` for `c`; that source is itself a link to another file in the dotfiles folder | `remove bar` | the source is kept and reported as the source itself or a nearby link with the same target; exit 2 | `given_a_relative_link_that_is_the_source_itself_when_remove_then_the_source_is_kept`, `given_a_relative_link_that_is_the_source_under_another_name_when_remove_then_the_source_is_kept` (windows) | as Then |
| R28 | `apply` made a link at a destination that is written with a slash at its end | `remove bar` | the link is deleted, the source stays; exit 0 | `given_a_link_made_at_a_destination_that_ends_in_a_slash_when_remove_then_it_is_deleted` | as Then |

## `status`, `list`, `diff`, `doctor`

| # | Given | When | Then | Pinned | Today |
|---|---|---|---|---|---|
| S1 | fresh | `status` | "no tools enabled"; exit 0 | `given_a_fresh_config_when_status_then_it_says_no_tools_are_enabled` | as Then |
| S2 | applied | `status` | every link ok; exit 0 | `given_applied_links_when_status_then_every_link_is_ok_and_exit_is_0`, `init_add_apply_status_remove_flow` (unix) | as Then |
| S3 | enabled, or occupied | `status` | each link missing / in conflict; exit 1 | `given_a_missing_link_and_an_occupied_one_when_status_then_each_is_marked_and_exit_is_1` | as Then |
| S4 | source gone | `status`, `diff` | the link is marked gone, with the destination and the missing source named; the other link stays ok; `diff` calls nothing in sync; exit 1 | `given_a_source_that_is_gone_when_status_then_the_link_is_marked_gone_and_exit_is_1`, `given_a_source_that_is_gone_when_diff_then_the_link_is_named_and_nothing_is_called_in_sync` | as Then |
| S11 | enabled, links never made, and one source was deleted | `status`, `diff` | that link is marked gone, not missing, as `apply` could not make it; the other link is missing; exit 1 | `given_a_source_that_is_gone_and_no_link_when_status_or_diff_then_it_is_gone_not_missing` | as Then |
| S12 | `enabled = ["foo", 1]` | `status` | the same error as A27; exit 1 | `given_enabled_holds_a_number_when_status_then_the_entry_is_named` | as Then |
| S5 | unsupported tool enabled, whether or not it has a destination for this OS, including when its link is already on disk | `status` | tool name followed by “not for this OS”; links are not examined; exit 0 | `given_an_enabled_tool_not_for_this_os_when_status_then_it_says_so_and_exit_is_0` | as Then |
| S13 | unsupported tool enabled, and another tool's link missing | `status` | only the missing link counts; exit 1 | `given_a_tool_not_for_this_os_and_a_missing_link_when_status_then_only_the_link_counts` | as Then |
| S6 | enabled tool no longer in the registry | `status`, `diff` | named as missing from the registry; exit 1 | `given_an_enabled_tool_gone_from_the_registry_when_status_or_diff_then_it_is_named_and_exit_is_1` | as Then |
| S7 | `enabled = "foo"` | `status` | the same error as A11; exit 1 | `given_enabled_is_a_string_when_status_then_the_key_and_its_type_are_named` | as Then |
| S8 | config without `dotfiles_root` | `status` | error says the key is missing | none (differs today) | **D4** the error says to pass `--dotfiles` or run `init`, and `init` then refuses because the config exists; shown by `given_a_config_without_dotfiles_root_when_status_then_today_the_error_says_to_run_init` |
| S9 | a link made by hand that reaches the source through another spelling of its path (`bar/../bar/c`; on Windows, which resolves `..` when it stores a link, `BAR\c`) | `status` | the link is ok; exit 0 | `given_a_link_made_by_hand_through_another_spelling_of_the_source_when_status_then_it_is_ok` | as Then |
| S10 | a hand-made relative link to the source, including through a linked folder | `status`, `diff` | the link is ok and in sync; exit 0 | `given_a_link_made_by_hand_with_a_relative_target_when_status_or_diff_then_it_is_ok`, `given_a_relative_link_in_a_folder_that_is_a_link_when_status_diff_or_apply_then_it_is_ok` | as Then |
| S14 | a hand-made broken relative link whose path would lead to the source from the dotfiles folder | `status`, started inside the dotfiles folder | the link is wrong; exit 1 | `given_a_broken_relative_link_when_status_in_the_dotfiles_folder_then_it_is_wrong` | as Then |
| S15 | a hand-made broken relative link in a linked folder whose path would reach the source from the folder name as written, but not from where the folder leads | `status` | the link is wrong; exit 1 | `given_a_broken_relative_link_in_a_folder_that_is_a_link_when_status_then_it_is_wrong` | as Then |
| S16 | Windows only: a hand-made relative link in a junction that the system follows to the source | `status` | the link is ok; exit 0 | `given_a_relative_link_in_a_junction_when_status_or_remove_then_it_is_ok_and_deleted` (windows) | as Then |
| S17 | Windows only: a hand-made relative link in a junction; the path leads to the source from the folder the junction leads to, but Windows counts from the junction itself, so the link is broken | `status` | the link is wrong; exit 1 | `given_a_broken_relative_link_in_a_junction_when_status_or_remove_then_it_is_wrong_and_kept` (windows) | as Then |
| S18 | Windows only: a hand-made relative link whose target uses `/`, which Windows does not follow | `status` | the link is wrong; exit 1 | `given_a_relative_link_written_with_forward_slashes_when_status_or_apply_then_wrong_and_repaired` (windows) | as Then |
| S19 | destination is the source file itself because its folder is a link into the dotfiles folder | `status`, `diff`, `doctor` | `status` and `diff` report it as ok and in sync; `doctor` reports it as not faulty; `status` and `diff` exit 0 | `given_the_destination_is_the_source_file_itself_when_status_diff_or_doctor_then_it_is_ok` | as Then |
| L1 | any config | `list` | every tool with an enabled mark, its description, and an OS note | `given_a_config_when_list_then_each_tool_has_its_mark_description_and_os_note` | as Then |
| L2 | no config, cwd holds `dotfm.toml` | `list` | the tools, none marked | `given_no_config_in_the_dotfiles_folder_when_list_then_the_tools_are_shown_unmarked` | as Then |
| L3 | no config, elsewhere | `list` | error says how to point at a root | `given_no_config_outside_a_dotfiles_folder_when_list_then_the_error_names_the_dotfiles_flag` | as Then |
| L4 | config with a syntax error | `list` | error shows the file and line; no tool is listed; exit 1 | `given_a_config_that_does_not_parse_when_list_then_the_file_and_line_are_shown` | as Then |
| L5 | config with a syntax error | `list --dotfiles <root>` | the same error; the tools are not listed as if none were enabled; exit 1 | `given_a_config_that_does_not_parse_when_list_with_a_dotfiles_flag_then_no_tool_is_listed` | as Then |
| L6 | config with a syntax error, cwd holds `dotfm.toml` | `list` | the same error as L4; the tools are not listed as if none were enabled; exit 1 | `given_a_config_that_does_not_parse_when_list_in_the_dotfiles_folder_then_no_tool_is_listed` | as Then |
| L7 | `enabled = "foo"` | `list` | the same error as A11; no tool is listed; exit 1 | `given_enabled_is_a_string_when_list_then_the_key_and_its_type_are_named` | as Then |
| F1 | applied, and every tool of the registry is enabled | `diff` | registry drift and link drift, each said to be in sync; exit 0 | `given_applied_links_when_diff_then_both_layers_are_shown_in_sync_and_exit_is_0`, `diff_reports_each_layer` (unix) | as Then |
| F2 | occupied by a file | `diff --content` | the difference between the file and the source | `given_a_file_at_a_destination_when_diff_content_then_the_difference_to_the_source_is_shown`, `given_text_files_when_diff_content_then_nothing_is_called_binary_and_no_conflict_means_no_diff`, `diff_content_flag_shows_unified_diff` (unix) | as Then |
| F3 | applied | `diff nosuch` | error: unknown tool | none (differs today) | **D13** prints what `diff` prints without the line that says the links are in sync, and no word about `nosuch`; exit 0; shown by `given_applied_links_when_diff_names_an_unknown_tool_then_today_nothing_is_said_about_it` |
| F4 | `bar` not enabled | `diff bar` | shows the links enabling it would need as missing; exit 1 | `given_a_tool_that_is_not_enabled_when_diff_names_it_then_the_links_it_would_need_are_shown` | as Then |
| F5 | applied `foo`; other tools of the registry are not enabled | `diff` | each tool that is for this OS and not enabled is named as available; that is no drift; exit 0 | `given_a_tool_that_is_not_enabled_when_diff_then_it_is_named_as_available_and_exit_is_0` | as Then |
| F6 | enabled, links never made | `diff` | each link is named as missing; nothing is said to be in sync; exit 1 | `given_links_never_made_when_diff_then_each_is_named_missing_and_nothing_is_called_in_sync` | as Then |
| F7 | fresh | `diff` | says there are no tools to check; exit 0 | `given_a_fresh_config_when_diff_then_it_says_there_is_nothing_to_check_and_exit_is_0` | as Then |
| F8 | occupied by a file | `diff` | the conflict is named; a note says `--content` shows the difference; exit 1 | `given_a_file_at_a_destination_when_diff_then_the_conflict_is_named_and_content_is_offered` | as Then |
| F9 | occupied by a binary file | `diff --content` | says the files are binary and shows no diff | `given_a_binary_file_at_a_destination_when_diff_content_then_it_says_the_diff_is_suppressed` | as Then |
| F10 | applied | `diff --content` | says there is no file conflict to diff; exit 0 | `given_text_files_when_diff_content_then_nothing_is_called_binary_and_no_conflict_means_no_diff` | as Then |
| F11 | occupied by a file, and the source was deleted | `diff --content` | the link is marked gone and not as a conflict; no diff is tried against the missing source; nothing on stderr; exit 1 | `given_a_source_that_is_gone_and_a_file_in_the_way_when_diff_content_then_no_diff_is_tried` | as Then |
| F12 | `enabled = "foo"` | `diff` | the same error as A11; exit 1 | `given_enabled_is_a_string_when_diff_then_the_key_and_its_type_are_named` | as Then |
| F13 | only an unsupported tool enabled | `diff` | says that the tool is not for this OS, does not examine its links, and does not call them in sync | none (differs today) | **D20** says all enabled links are in sync and exits 0; shown by `given_only_a_tool_not_for_this_os_when_diff_then_today_its_links_are_called_in_sync` |
| C1 | applied | `doctor` | home, config folder and root, one line each, all ok; on Windows also Developer Mode, on or off as the machine has it; exit 0, or 1 on Windows with Developer Mode off | `given_applied_links_when_doctor_then_the_environment_and_the_root_are_reported` (the test reads the machine's setting and expects the half that applies; it does not switch the setting) | as Then |
| C2 | tool without a doctor script | `doctor foo` | says the tool has no doctor script | none (differs today) | **D13** prints exactly what plain `doctor` prints, with the same exit code, and no word about `foo`; shown by `given_a_tool_without_doctor_script_when_doctor_names_it_then_today_nothing_is_said_about_it` |
| C3 | unknown tool | `doctor nosuch` | "not in registry"; exit 1 | `given_an_unknown_tool_when_doctor_names_it_then_it_says_not_in_registry_and_exit_is_1` | as Then |
| C4 | a doctor script fails | `doctor foo` | says so; exit 2 | `given_a_doctor_script_that_fails_when_doctor_names_the_tool_then_it_says_so_and_exit_is_2` | as Then |
| C5 | enabled `foo` with a link missing; `checked` has a doctor script | `doctor --no-generic checked` | only the doctor script of `checked` runs; the generic checks are skipped, so the missing link is not reported; exit 0 | `given_a_tool_with_doctor_script_when_doctor_no_generic_then_only_the_script_runs` | as Then |
| C6 | a link missing, a file in the way of another | `doctor` | each is named with its tool and its mark; exit 1 | `given_a_link_missing_and_a_file_in_the_way_when_doctor_then_each_is_named_and_exit_is_1` (on Windows with Developer Mode off the exit code is 1 for that reason as well) | as Then |
| C7 | fresh | `doctor` | says no tools are enabled | `given_a_fresh_config_when_doctor_then_it_says_no_tools_are_enabled` | as Then |
| C8 | `XDG_CONFIG_HOME` names a folder that does not exist | `doctor` | that line is marked wrong, the others stay ok; exit 1 | `given_a_config_folder_that_does_not_exist_when_doctor_then_it_is_marked_and_exit_is_1` (on Windows with Developer Mode off the exit code is 1 for that reason as well) | as Then |
| C9 | Windows; the registry query for Developer Mode fails, or answers 0 | `doctor` | Developer Mode is reported as off | `given_the_registry_answers_when_developer_mode_is_read_then_only_a_found_value_of_1_is_on` (windows; the answers are fed to the function that reads them) | as Then |
| C10 | source gone | `doctor` | the link is marked gone, with its tool, the destination and the missing source named; exit 1 | `given_a_source_that_is_gone_when_doctor_then_the_link_is_named_with_its_tool` (on Windows with Developer Mode off the exit code is 1 for that reason as well) | as Then |
| C11 | `enabled = "foo"` | `doctor` | the same error as A11; exit 1 | `given_enabled_is_a_string_when_doctor_then_the_key_and_its_type_are_named` | as Then |
| C12 | unsupported tool enabled | `doctor` | named as not for this OS; its links are not examined; not a fault | `given_an_enabled_tool_not_for_this_os_when_doctor_then_it_says_so_and_it_is_no_fault` (on Windows with Developer Mode off the exit code is 1 for that reason as well) | as Then |
| C13 | unsupported tool with a doctor script for this OS, enabled | `doctor --all`, `doctor sick` | says the tool is not for this OS and does not run its doctor script | none (differs today) | **D21** it says that the tool is not for this OS and then runs its doctor script anyway; exit 2 if the script fails; shown by `given_a_tool_not_for_this_os_when_doctor_all_or_named_then_today_its_script_runs` |
| C14 | a hand-made relative link to the source in an ordinary folder | `doctor` | the link is not reported as a fault | `given_a_link_made_by_hand_with_a_relative_target_when_doctor_then_it_is_not_reported` | as Then |

## Command line

| # | Given | When | Then | Pinned | Today |
|---|---|---|---|---|---|
| X1 | any | no subcommand, an unknown one, or an unknown flag | usage error naming the mistake; exit 2 | `given_no_or_an_unknown_subcommand_or_flag_then_the_mistake_is_named_and_exit_is_2` | as Then |
| X2 | any | `--help`, `--version` | the subcommands / the version of the build | `given_any_config_when_help_then_every_subcommand_has_a_line`, `help_lists_subcommands`, `version_is_printed` | as Then |
| X3 | any | `doctor --all foo` | error: the two cannot be combined | `given_doctor_all_with_a_tool_name_then_the_error_says_they_cannot_be_combined` | as Then |
| X4 | config points at root A | `--dotfiles B <command>` | root B is used for this run only | `given_a_config_for_one_root_when_dotfiles_names_another_then_that_one_is_used_for_this_run` | as Then |
| X5 | any | the run is interrupted (Ctrl+C) during `apply` | links made so far stay; a rerun makes the rest | `given_one_link_of_two_made_when_apply_then_the_made_one_stays_and_the_rest_is_made` (the state an interruption leaves, not the signal) | as Then |
| X6 | any | `--verbose <command>` | more detail about what the command does is printed | none (differs today) | **D14** nothing more is printed: the program writes no log line at any level; shown by `given_any_command_when_verbose_then_today_nothing_more_is_printed` |
| X7 | any | `--icons plain <command>`, `--icons nerd <command>` | the marks in the output are ASCII / Nerd Font glyphs, whatever `NERD_FONT` says | `given_nerd_font_says_otherwise_when_icons_plain_or_nerd_then_the_flag_decides_the_marks`, `icon_resolution` | as Then |
| X8 | any | `--help`, `remove --help` | removes the tool's registry-declared symlinks | `given_any_config_when_help_then_remove_says_which_symlinks_it_deletes` | as Then |

## Rows that differ from what the user expects

Ordered with loss of the user's data first, then untrue statements, then the rest.

| Id | Rows | What the user meets |
|---|---|---|
| D4 | I3, S8 | the error tells the user to run `init` when `init` is what failed or cannot help |
| D15 | P5 | `apply` with an unknown name says "not enabled", where `add` says the tool is unknown and lists the tools |
| D17 | P13 | on Linux and macOS, a file where a folder is needed gives "Not a directory" for the destination, not the name of the file in the way |
| D19 | R21 | a tool's old link stays unreported when its registry entry returns with another destination |
| D20 | F13 | an enabled tool not for this OS is omitted from `diff`, which, when nothing else differs, says all enabled links are in sync and exits 0 |
| D21 | C13 | the tool is said to be not for this OS, but its doctor script still runs; exit 2 if the script fails |
| D13 | F3, C2 | `diff nosuch` and `doctor <tool without script>` print nothing and exit 0 |
| D14 | X6 | `--verbose` prints nothing more than a run without it |
