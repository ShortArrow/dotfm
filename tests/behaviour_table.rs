//! Ties `docs/BEHAVIOUR.md` to the code: the tests it names exist, every
//! subcommand and flag has a row, and its list of differing rows matches the
//! rows. It cannot tell whether a row's Then is what its pinned test asserts.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use clap::CommandFactory;

/// What the program defines, as the table has to cover it.
struct Program {
    /// Names of `#[test]` functions in `src/` and `tests/`.
    tests: BTreeSet<String>,
    subcommands: Vec<String>,
    /// Long flags accepted with every subcommand, with their dashes.
    global_flags: Vec<String>,
    /// (subcommand, long flag) for flags of one subcommand.
    subcommand_flags: Vec<(String, String)>,
}

struct Row {
    id: String,
    when: String,
    pinned: String,
    today: String,
}

/// Every way the table and the program disagree; empty when they agree.
fn check(table: &str, program: &Program) -> Vec<String> {
    let mut faults = Vec::new();
    let (rows, differing) = parse(table, &mut faults);

    let mut seen = BTreeSet::new();
    for row in &rows {
        if !seen.insert(row.id.as_str()) {
            faults.push(format!("row id {} is used twice", row.id));
        }
        match pinned_tests(&row.pinned) {
            Ok(names) => {
                for name in names {
                    if !program.tests.contains(&name) {
                        faults.push(format!(
                            "row {} is pinned by `{name}`, which is not a test",
                            row.id
                        ));
                    }
                }
            }
            Err(why) => faults.push(format!("row {}: Pinned cell {why}", row.id)),
        }
    }

    let invocations: Vec<Vec<&str>> = rows
        .iter()
        .flat_map(|row| code_spans(&row.when))
        .map(|span| span.split_whitespace().collect())
        .collect();
    let invoked = |words: &[&str]| {
        invocations
            .iter()
            .any(|inv| words.iter().all(|w| inv.contains(w)))
    };
    for sub in &program.subcommands {
        if !invoked(&[sub]) {
            faults.push(format!("subcommand `{sub}` has no row"));
        }
    }
    for flag in &program.global_flags {
        if !invoked(&[flag]) {
            faults.push(format!("global flag `{flag}` has no row"));
        }
    }
    for (sub, flag) in &program.subcommand_flags {
        if !invoked(&[sub, flag]) {
            faults.push(format!("`{sub} {flag}` has no row"));
        }
    }

    let mut carried: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for row in &rows {
        for d in differing_ids(&row.today) {
            carried.entry(d).or_default().insert(row.id.clone());
        }
    }
    for (d, row_ids) in &carried {
        match differing.get(d) {
            None => faults.push(format!(
                "{d} marks row(s) {row_ids:?} but is not in the final list"
            )),
            Some(listed) if listed != row_ids => faults.push(format!(
                "{d}: the final list names {listed:?}, the rows carrying it are {row_ids:?}"
            )),
            Some(_) => {}
        }
    }
    for d in differing.keys() {
        if !carried.contains_key(d) {
            faults.push(format!("{d} is in the final list but marks no row"));
        }
    }

    faults
}

/// The behaviour rows and the final list (differing id -> row ids).
fn parse(table: &str, faults: &mut Vec<String>) -> (Vec<Row>, BTreeMap<String, BTreeSet<String>>) {
    #[derive(PartialEq)]
    enum In {
        Prose,
        Rows,
        Differing,
        OtherTable,
    }
    let mut at = In::Prose;
    let mut rows = Vec::new();
    let mut differing = BTreeMap::new();

    for line in table.lines() {
        let line = line.trim();
        if !line.starts_with('|') {
            at = In::Prose;
            continue;
        }
        let cells: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
        if at == In::Prose {
            at = match cells[0] {
                "#" => In::Rows,
                "Id" => In::Differing,
                _ => In::OtherTable,
            };
            continue;
        }
        if cells[0].starts_with("---") {
            continue;
        }
        match at {
            In::Rows if cells.len() == 6 && is_id(cells[0]) => rows.push(Row {
                id: cells[0].to_string(),
                when: cells[2].to_string(),
                pinned: cells[4].to_string(),
                today: cells[5].to_string(),
            }),
            In::Differing if cells.len() == 3 && is_id(cells[0]) => {
                let ids = cells[1]
                    .split(',')
                    .map(|id| id.trim().to_string())
                    .collect();
                if differing.insert(cells[0].to_string(), ids).is_some() {
                    faults.push(format!("{} is listed twice in the final list", cells[0]));
                }
            }
            In::OtherTable => {}
            _ => faults.push(format!("cannot read table line: {line}")),
        }
    }
    if rows.is_empty() {
        faults.push("no behaviour rows were found".to_string());
    }
    if differing.is_empty() {
        faults.push("the final list of differing rows was not found".to_string());
    }
    (rows, differing)
}

/// A letter followed by digits: `P7`, `D12`.
fn is_id(cell: &str) -> bool {
    let mut chars = cell.chars();
    chars.next().is_some_and(|c| c.is_ascii_uppercase())
        && !chars.as_str().is_empty()
        && chars.all(|c| c.is_ascii_digit())
}

/// The test names in a Pinned cell. The cell is `none`, or a comma-separated
/// list of backticked test names, each with an optional note in parentheses.
fn pinned_tests(cell: &str) -> Result<Vec<String>, String> {
    if cell == "none" {
        return Ok(Vec::new());
    }
    let mut without_notes = String::new();
    let mut depth = 0;
    for c in cell.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            '`' if depth > 0 => {
                return Err("has code inside a note; name tests outside parentheses".to_string());
            }
            _ if depth == 0 => without_notes.push(c),
            _ => {}
        }
    }
    without_notes
        .split(',')
        .map(|item| {
            let name = item
                .trim()
                .strip_prefix('`')
                .and_then(|s| s.strip_suffix('`'));
            match name {
                Some(n)
                    if !n.is_empty()
                        && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') =>
                {
                    Ok(n.to_string())
                }
                _ => Err(format!(
                    "must be `none` or backticked test names, found: {}",
                    item.trim()
                )),
            }
        })
        .collect()
}

fn code_spans(cell: &str) -> Vec<&str> {
    cell.split('`').skip(1).step_by(2).collect()
}

/// Ids written as `**D4**` in a Today cell.
fn differing_ids(today: &str) -> Vec<String> {
    today
        .split("**")
        .skip(1)
        .step_by(2)
        .filter(|bold| is_id(bold) && bold.starts_with('D'))
        .map(str::to_string)
        .collect()
}

fn the_table() -> String {
    std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/BEHAVIOUR.md"))
        .unwrap()
}

/// Read from the clap definition and the test sources of this crate.
/// `help`, `--help` and `--version` are added by clap, not defined here, and
/// are left out.
fn the_program() -> Program {
    let cli = dotfm::cli::Cli::command();
    let long = |arg: &clap::Arg| arg.get_long().map(|l| format!("--{l}"));
    let mut program = Program {
        tests: BTreeSet::new(),
        subcommands: Vec::new(),
        global_flags: cli.get_arguments().filter_map(long).collect(),
        subcommand_flags: Vec::new(),
    };
    for sub in cli.get_subcommands() {
        program.subcommands.push(sub.get_name().to_string());
        for flag in sub
            .get_arguments()
            .filter(|a| !a.is_global_set())
            .filter_map(long)
        {
            program
                .subcommand_flags
                .push((sub.get_name().to_string(), flag));
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    collect_tests(&root.join("src"), &mut program.tests);
    collect_tests(&root.join("tests"), &mut program.tests);
    program
}

fn collect_tests(dir: &Path, into: &mut BTreeSet<String>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            collect_tests(&path, into);
        } else if path.extension().is_some_and(|e| e == "rs") {
            let source = std::fs::read_to_string(&path).unwrap();
            let mut after_attribute = false;
            for line in source.lines().map(str::trim) {
                if line == "#[test]" {
                    after_attribute = true;
                } else if after_attribute && !line.starts_with("#[") {
                    if let Some(name) = line.strip_prefix("fn ").and_then(|l| l.split('(').next()) {
                        into.insert(name.to_string());
                    }
                    after_attribute = false;
                }
            }
        }
    }
}

/// The table with one piece of text replaced, which must be there.
fn table_with(old: &str, new: &str) -> String {
    let table = the_table();
    assert_eq!(
        table.matches(old).count(),
        1,
        "expected exactly one `{old}` in the table"
    );
    table.replace(old, new)
}

fn assert_fault(faults: &[String], expected: &str) {
    assert!(
        faults.iter().any(|f| f.contains(expected)),
        "no fault containing `{expected}` in {faults:#?}"
    );
}

#[test]
fn given_the_table_and_the_program_when_checked_then_they_agree() {
    let program = the_program();
    assert!(program.subcommands.contains(&"apply".to_string()));
    assert!(program.global_flags.contains(&"--dry-run".to_string()));
    assert!(
        program
            .subcommand_flags
            .contains(&("apply".to_string(), "--force".to_string()))
    );

    let faults = check(&the_table(), &program);

    assert!(
        faults.is_empty(),
        "docs/BEHAVIOUR.md and the code disagree:\n{}",
        faults.join("\n")
    );
}

#[test]
fn given_a_row_pinned_by_a_name_no_test_has_when_checked_then_the_row_is_reported() {
    let table = table_with(
        "`given_no_config_when_dry_run_init_then_no_config_is_written`",
        "`given_no_config_when_dry_run_init_then_renamed`",
    );

    assert_fault(
        &check(&table, &the_program()),
        "row I7 is pinned by `given_no_config_when_dry_run_init_then_renamed`",
    );
}

#[test]
fn given_a_pinned_cell_that_is_neither_none_nor_test_names_when_checked_then_the_row_is_reported() {
    let table = table_with(
        "| `help_lists_subcommands`, `version_is_printed` |",
        "| covered elsewhere |",
    );

    assert_fault(
        &check(&table, &the_program()),
        "row X2: Pinned cell must be `none` or backticked test names",
    );
}

#[test]
fn given_a_subcommand_without_a_row_when_checked_then_the_subcommand_is_reported() {
    let mut program = the_program();
    program.subcommands.push("sync".to_string());

    assert_fault(
        &check(&the_table(), &program),
        "subcommand `sync` has no row",
    );
}

#[test]
fn given_a_global_flag_without_a_row_when_checked_then_the_flag_is_reported() {
    let mut program = the_program();
    program.global_flags.push("--quiet".to_string());

    assert_fault(
        &check(&the_table(), &program),
        "global flag `--quiet` has no row",
    );
}

#[test]
fn given_a_subcommand_flag_without_a_row_when_checked_then_the_pair_is_reported() {
    let mut program = the_program();
    program
        .subcommand_flags
        .push(("status".to_string(), "--force".to_string()));

    assert_fault(
        &check(&the_table(), &program),
        "`status --force` has no row",
    );
}

#[test]
fn given_a_row_id_used_twice_when_checked_then_the_id_is_reported() {
    let table = table_with("| I9 |", "| I5 |");

    assert_fault(&check(&table, &the_program()), "row id I5 is used twice");
}

#[test]
fn given_a_differing_row_missing_from_the_final_list_when_checked_then_its_id_is_reported() {
    let table = table_with("**D3** says", "**D99** says");

    let faults = check(&table, &the_program());

    assert_fault(
        &faults,
        "D99 marks row(s) {\"L4\"} but is not in the final list",
    );
    assert_fault(&faults, "D3 is in the final list but marks no row");
}

#[test]
fn given_a_final_list_naming_other_rows_than_carry_the_id_when_checked_then_both_are_reported() {
    let table = table_with("| D5 | S4 |", "| D5 | S3 |");

    assert_fault(
        &check(&table, &the_program()),
        "D5: the final list names {\"S3\"}, the rows carrying it are {\"S4\"}",
    );
}
