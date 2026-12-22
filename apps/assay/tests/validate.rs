//! What `assay validate` finds in a catalogue, run as the person who edits one
//! runs it: in a temporary folder, with no codebase.
#![cfg(unix)]
#![expect(
    clippy::panic,
    clippy::unwrap_used,
    reason = "a helper of a test stops it by failing"
)]
use serde_json::{Value, json};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Output},
};
use tempfile::TempDir;

const ECOSYSTEMS: &str = "
[rust]
signatures = [{ file = 'Cargo.toml' }]
[elixir]
signatures = [{ file = 'mix.exs' }]
[phoenix]
implies = ['elixir']
signatures = [{ file = 'mix.exs', contains = ':phoenix' }, { glob = '*.heex' }]
";

const REVIEW: &str = "evidence = [{ type = 'review', description = 'Read it.', required = true }]";

const CHECKED: &str = "evidence = [
  { type = 'review', description = 'Read it.' },
  { type = 'static-check', description = 'Run it.', language = 'rust', run = 'checks/fine.sh' },
]";

/// A catalogue with nothing wrong in it, not yet in git.
struct Catalogue {
    folder: TempDir,
}

/// A record with everything it needs. Its id is its key.
fn record(key: &str, evidence: &str, more: &str) -> String {
    format!(
        "id = '{key}'
title = 'Say it plainly'
category = 'testing'
tags = ['words']
status = 'proposed'
capability = 'A reader can tell what went wrong.'
threat = 'Nobody can tell what went wrong.'
expectation = 'People will read the report.'
strategy = 'Say it plainly.'
tradeoff = 'It takes longer to write.'
{evidence}
{more}
"
    )
}

/// The path of a record in a pack.
fn in_pack(pack: &str, key: &str) -> String {
    format!("packs/{pack}/intents/{key}.toml")
}

fn isolated(program: &str) -> Command {
    let mut command = Command::new(program);
    command
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env_remove("ALLOY_CATALOGUE_DIR");
    for variable in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_PREFIX"] {
        command.env_remove(variable);
    }
    command
}

impl Catalogue {
    fn new() -> Self {
        let catalogue = Self {
            folder: tempfile::tempdir().unwrap(),
        };
        catalogue.write("ecosystems.toml", ECOSYSTEMS);
        catalogue.add("team/general", "");
        catalogue.add(
            "team/elixir/phoenix/streams",
            "relations = [
  { type = 'specializes', target = 'team/elixir/lists' },
  { type = 'related-to', target = 'team/rust/checked' },
]",
        );
        catalogue.add(
            "team/elixir/lists",
            "relations = [{ type = 'specializes', target = 'team/general' }]",
        );
        catalogue.write(
            "intents/team/rust/checked.toml",
            &record("team/rust/checked", CHECKED, "[examples.rust]\ngood = 'a'\nbad = 'b'"),
        );
        // It would leave a mark if it ever ran.
        catalogue.write("checks/fine.sh", "#!/bin/sh\ntouch \"$(dirname \"$0\")/ran\"\n");
        catalogue.mode("checks/fine.sh", 0o755);
        catalogue
    }

    fn root(&self) -> PathBuf {
        self.folder.path().join("catalogue")
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.root().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn mode(&self, path: &str, mode: u32) {
        fs::set_permissions(self.root().join(path), fs::Permissions::from_mode(mode)).unwrap();
    }

    /// A sound record, with more lines.
    fn add(&self, key: &str, more: &str) {
        self.write(&format!("intents/{key}.toml"), &record(key, REVIEW, more));
    }

    /// Put other text in place of some in a file.
    fn edit(&self, path: &str, from: &str, to: &str) {
        let text = fs::read_to_string(self.root().join(path)).unwrap();
        assert!(text.contains(from), "{path} has no {from}");
        self.write(path, &text.replace(from, to));
    }

    /// Move a record from the root to a pack. Its key stays the same.
    fn move_to_pack(&self, pack: &str, key: &str) {
        let from = self.root().join(format!("intents/{key}.toml"));
        self.write(&in_pack(pack, key), &fs::read_to_string(&from).unwrap());
        fs::remove_file(from).unwrap();
    }

    fn git(&self, arguments: &[&str]) -> String {
        let output = isolated("git")
            .arg("-C")
            .arg(self.root())
            .args([
                "-c",
                "user.name=Robin Example",
                "-c",
                "user.email=robin@example.com",
            ])
            .args(arguments)
            .output()
            .unwrap();
        assert!(output.status.success(), "{}", text(&output.stderr));
        text(&output.stdout).trim().to_owned()
    }

    fn commit(&self) -> String {
        self.git(&["init", "--quiet"]);
        self.git(&["add", "--all"]);
        self.git(&["commit", "--quiet", "--message", "Add it"]);
        self.git(&["rev-parse", "HEAD"])
    }

    fn run_in(&self, folder: &Path, arguments: &[&str]) -> Output {
        isolated(env!("CARGO_BIN_EXE_assay"))
            .current_dir(folder)
            .env("XDG_CACHE_HOME", self.folder.path().join("cache"))
            .arg("validate")
            .args(arguments)
            .output()
            .unwrap()
    }

    fn run(&self, arguments: &[&str]) -> Output {
        self.run_in(&self.root(), arguments)
    }

    fn report(&self, arguments: &[&str]) -> Value {
        let output = self.run(&[&["--json"], arguments].concat());
        let report: Value = serde_json::from_slice(&output.stdout)
            .unwrap_or_else(|error| panic!("{error}: {}", text(&output.stderr)));
        assert_eq!(report["exit_code"], output.status.code().unwrap());
        assert_eq!(report["valid"], output.status.code() == Some(0));
        report
    }

    /// Every problem, as "file field: problem". Each must say what to do.
    fn problems(&self) -> Vec<String> {
        listed(&self.report(&[]))
    }
}

fn listed(report: &Value) -> Vec<String> {
    report["problems"]
        .as_array()
        .unwrap()
        .iter()
        .map(|problem| {
            assert!(!problem["fix"].as_str().unwrap().is_empty(), "{problem}");
            let field = problem["field"].as_str().unwrap_or("-");
            let (file, what) = (&problem["file"], &problem["problem"]);
            format!("{} {field}: {}", file.as_str().unwrap(), what.as_str().unwrap())
        })
        .collect()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).unwrap()
}

/// The problems of a sound catalogue after one change.
fn after(change: impl FnOnce(&Catalogue)) -> Vec<String> {
    let catalogue = Catalogue::new();
    change(&catalogue);
    catalogue.problems()
}

#[test]
fn a_sound_catalogue_can_be_used_and_no_check_is_run() {
    let catalogue = Catalogue::new();
    let output = catalogue.run(&[]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(text(&output.stderr), "");
    let root = catalogue.root().canonicalize().unwrap();
    assert_eq!(
        text(&output.stdout),
        format!(
            "Read the files on disk in {}.\n\nThe catalogue can be used. It has 4 records, 1 check and 3 ecosystems.\n",
            root.display()
        )
    );
    assert!(!root.join("checks/ran").exists());
}

#[test]
fn the_json_has_the_shape_of_every_report() {
    let catalogue = Catalogue::new();
    catalogue.edit("intents/team/general.toml", "'proposed'", "'adopted'");
    assert_eq!(
        catalogue.report(&[]),
        json!({
            "report": "validate",
            "version": 1,
            "assay": env!("CARGO_PKG_VERSION"),
            "catalogue": {
                "folder": catalogue.root().canonicalize().unwrap(),
                "revision": null,
                "working_files": true,
            },
            "examined": {"records": 4, "checks": 1, "ecosystems": 3},
            "valid": false,
            "problems": [{
                "file": "intents/team/general.toml",
                "field": "status",
                "problem": "'adopted' is not a status.",
                "fix": "Use one of these: hypothesized, proposed, accepted, active, deprecated, contradicted, superseded.",
            }],
            "exit_code": 1,
        })
    );
}

#[test]
fn claim_files_are_counted_and_looked_at() {
    let catalogue = Catalogue::new();
    catalogue.write(
        "claims/telling/nobody-can-tell.toml",
        "kind = 'threat'\ntext = 'Nobody can tell what went wrong.'\n",
    );
    let own = "threat = 'Nobody can tell what went wrong.'";
    let shared = "threat = { claim = 'telling/nobody-can-tell' }";
    catalogue.edit("intents/team/general.toml", own, shared);
    let output = catalogue.run(&[]);
    assert!(
        text(&output.stdout).ends_with(
            "The catalogue can be used. It has 4 records, 1 claim file, 1 check and 3 ecosystems.\n"
        ),
        "{output:?}"
    );
    assert_eq!(
        catalogue.report(&[])["examined"],
        json!({"records": 4, "claims": 1, "checks": 1, "ecosystems": 3})
    );
    catalogue.write("claims/telling/nobody-can-tell.toml", "kind = 'reason'\ntext = 'A.'\n");
    assert_eq!(
        catalogue.problems(),
        [
            "claims/telling/nobody-can-tell.toml kind: 'reason' is not a kind of claim.",
            "intents/team/general.toml threat.claim: It names claims/telling/nobody-can-tell.toml, which cannot be used."
        ]
    );
}

#[test]
fn a_record_that_is_not_toml_is_reported_by_line_and_the_rest_are_still_looked_at() {
    let problems = after(|catalogue| {
        // Others specialize this one. They are not at fault.
        catalogue.write("intents/team/general.toml", "id = 'x'\ntitle = not a text\n");
        catalogue.edit("intents/team/rust/checked.toml", "'proposed'", "'done'");
    });
    assert_eq!(problems.len(), 2, "{problems:#?}");
    assert!(
        problems[0].starts_with("intents/team/general.toml -: Line 2 is not valid TOML: "),
        "{problems:#?}"
    );
    assert_eq!(problems[1], "intents/team/rust/checked.toml status: 'done' is not a status.");
}

#[test]
fn a_record_that_is_not_text_is_reported() {
    let problems = after(|catalogue| {
        fs::write(catalogue.root().join("intents/team/binary.toml"), [0xff, 0xfe]).unwrap();
    });
    assert_eq!(problems.len(), 1);
    assert!(problems[0].starts_with("intents/team/binary.toml -: It cannot be read: "));
}

#[test]
fn every_field_of_the_wrong_shape_is_reported_and_not_called_missing() {
    let problems = after(|catalogue| {
        let file = "intents/team/general.toml";
        catalogue.edit(file, "title = 'Say it plainly'", "title = 5");
        catalogue.edit(file, "tags = ['words']", "tags = ['words', 1, 2]");
        catalogue.edit(file, "required = true", "required = 'yes'");
        catalogue.edit(file, "category = 'testing'", "relations = [{ type = 'serves' }]");
    });
    let fields: Vec<&str> = problems.iter().map(|one| one.split(": ").next().unwrap()).collect();
    assert_eq!(
        fields,
        [
            "intents/team/general.toml evidence[1]",
            "intents/team/general.toml relations[1]",
            "intents/team/general.toml tags[2]",
            "intents/team/general.toml tags[3]",
            "intents/team/general.toml title",
            "intents/team/general.toml category",
        ]
    );
    assert!(problems[5].ends_with(": It is missing or empty."), "{problems:#?}");
}

#[test]
fn every_field_that_a_record_needs_is_asked_for() {
    let problems = after(|catalogue| {
        catalogue.write("intents/team/bare.toml", "title = ' '");
        catalogue.edit("intents/team/rust/checked.toml", "description = 'Read it.'", "");
        catalogue.edit("intents/team/rust/checked.toml", "type = 'review', ", "");
    });
    let mut expected: Vec<String> = [
        "id",
        "title",
        "category",
        "status",
        "capability",
        "threat",
        "expectation",
        "strategy",
        "tradeoff",
        "evidence",
    ]
    .map(|field| format!("intents/team/bare.toml {field}: It is missing or empty."))
    .into();
    expected.extend(["type", "description"].map(|field| {
        format!("intents/team/rust/checked.toml evidence[1].{field}: It is missing or empty.")
    }));
    assert_eq!(problems, expected);
}

#[test]
fn names_that_cannot_be_identifiers_are_all_reported() {
    let problems = after(|catalogue| {
        let file = "intents/team/general.toml";
        catalogue.edit(file, "'testing'", "'unit testing'");
        catalogue.edit(file, "['words']", "['words', 'two words']");
        catalogue.add("team/two words", "tags_of_old = 1");
        catalogue.edit("intents/team/two words.toml", "'testing'", "'a b'");
    });
    let cannot = |name: &str| {
        format!("'{name}' cannot be an identifier: use letters, digits, '_' and '-' only.")
    };
    assert_eq!(
        problems,
        [
            format!("intents/team/general.toml category: {}", cannot("category/unit testing")),
            format!("intents/team/general.toml tags[2]: {}", cannot("tag/two words")),
            format!("intents/team/two words.toml -: {}", cannot("team/two words")),
            format!("intents/team/two words.toml category: {}", cannot("category/a b")),
        ]
    );
}

#[test]
fn an_id_is_used_once_in_a_folder_and_can_recur_in_another() {
    let problems = after(|catalogue| {
        catalogue.add("team/other", "");
        catalogue.edit("intents/team/other.toml", "'team/other'", "'team/general'");
        catalogue.edit("intents/team/elixir/lists.toml", "'team/elixir/lists'", "'team/general'");
    });
    assert_eq!(
        problems,
        [
            "intents/team/general.toml id: 'team/general' is also the id of intents/team/other.toml.",
            "intents/team/other.toml id: 'team/general' is also the id of intents/team/general.toml.",
        ]
    );
}

#[test]
fn relations_have_a_known_type_and_a_target_that_exists() {
    let problems = after(|catalogue| {
        catalogue.add(
            "team/related",
            "relations = [
  { type = 'contradicts', target = 'team/general' },
  { type = 'related-to', target = 'team/gone' },
  { type = 'serves', target = 'team/general.toml' },
  { type = 'specializes', target = 'team/related' },
]",
        );
    });
    assert_eq!(
        problems,
        [
            "intents/team/related.toml relations[1].type: 'contradicts' is not a type of relation.",
            "intents/team/related.toml relations[3].target: 'team/general.toml' is not the key of a record.",
            "intents/team/related.toml relations[2].target: The catalogue has no intent 'team/gone'.",
            "intents/team/related.toml relations[4].target: The intent specializes itself.",
        ]
    );
}

#[test]
fn intents_that_specialize_in_a_circle_are_each_reported() {
    // The one for Phoenix specializes the circle and is not on it.
    let problems = after(|catalogue| {
        catalogue.add(
            "team/general",
            "relations = [{ type = 'specializes', target = 'team/elixir/lists' }]",
        );
    });
    assert_eq!(
        problems,
        [
            "intents/team/elixir/lists.toml relations[1].target: The intent specializes itself: team/elixir/lists, then team/general, then team/elixir/lists.",
            "intents/team/general.toml relations[1].target: The intent specializes itself: team/general, then team/elixir/lists, then team/general.",
        ]
    );
}

#[test]
fn a_record_in_a_folder_that_is_no_ecosystem_is_reported() {
    let problems = after(|catalogue| catalogue.add("team/fortran/loops", ""));
    assert_eq!(
        problems,
        [
            "intents/team/fortran/loops.toml -: It is in the folder 'fortran', and ecosystems.toml declares no ecosystem of that name."
        ]
    );
}

#[test]
fn an_example_for_no_ecosystem_is_reported() {
    let problems = after(|catalogue| {
        catalogue.edit("intents/team/rust/checked.toml", "[examples.rust]", "[examples.rs]");
    });
    assert_eq!(
        problems,
        [
            "intents/team/rust/checked.toml examples.rs: No ecosystem is called 'rs', so no codebase is given this example."
        ]
    );
}

#[test]
fn a_check_that_cannot_be_run_is_reported() {
    let file = "intents/team/rust/checked.toml";
    for (run, problem) in [
        ("checks/gone.sh", "run: The catalogue has no file checks/gone.sh."),
        (
            "../outside.sh",
            "run: The check ../outside.sh is not a path inside the catalogue.",
        ),
        ("/bin/sh", "run: The check /bin/sh is not a path inside the catalogue."),
        (
            "checks/link.sh",
            "run: The check checks/link.sh is not a file inside the catalogue.",
        ),
        ("checks", "run: The check checks is not a file inside the catalogue."),
        (
            "checks/plain.sh",
            "run: The file checks/plain.sh is not executable, so the check cannot be run.",
        ),
        ("", "run: The entry has a language and names no check to run."),
    ] {
        let problems = after(|catalogue| {
            fs::write(catalogue.folder.path().join("outside.sh"), "").unwrap();
            std::os::unix::fs::symlink("../../outside.sh", catalogue.root().join("checks/link.sh"))
                .unwrap();
            catalogue.write("checks/plain.sh", "");
            catalogue.edit(file, "checks/fine.sh", run);
        });
        assert_eq!(problems, [format!("{file} evidence[2].{problem}")]);
    }
}

#[test]
fn rules_of_a_linter_are_a_check_and_need_all_of_its_parts() {
    let file = "intents/team/rust/checked.toml";
    let lint = |to: &str| {
        let catalogue = Catalogue::new();
        catalogue.edit(file, "run = 'checks/fine.sh'", to);
        catalogue
    };
    let report = lint("tool = 'clippy', rules = ['panic', 'unwrap_used']").report(&[]);
    assert_eq!((listed(&report), &report["examined"]["checks"]), (vec![], &json!(1)));

    for (to, problems) in [
        (
            "tool = 'clippy'",
            &["rules: The entry names a linter and none of its rules."][..],
        ),
        (
            "tool = 'clippy', rules = []",
            &["rules: The entry names a linter and none of its rules."],
        ),
        (
            "rules = ['panic']",
            &["tool: The entry has rules and does not name the linter that has them."],
        ),
        (
            "tool = ' ', rules = ['panic']",
            &["tool: The entry has rules and does not name the linter that has them."],
        ),
        ("tool = 'clippy', rules = ['panic', '']", &["rules[2]: The rule has no name."]),
        (
            "tool = 'clippy', rules = ['panic'], run = 'checks/fine.sh'",
            &["run: The entry names a check to run and a linter too, and an entry is one check."],
        ),
    ] {
        let expected: Vec<String> =
            problems.iter().map(|problem| format!("{file} evidence[2].{problem}")).collect();
        assert_eq!(lint(to).problems(), expected, "{to}");
    }

    let catalogue = lint("tool = 'clippy', rules = ['panic']");
    catalogue.edit(file, "language = 'rust', ", "");
    assert_eq!(
        catalogue.problems(),
        [format!(
            "{file} evidence[2].language: The entry names a check and no language, so the check never runs."
        )]
    );
    let shape = lint("tool = 'clippy', rules = 'panic'").problems();
    assert_eq!(shape.len(), 1, "{shape:?}");
    assert!(
        shape[0].starts_with(&format!("{file} evidence[2]: It cannot be read: ")),
        "{shape:?}"
    );
}

#[test]
fn a_check_needs_a_language_that_is_an_ecosystem() {
    let file = "intents/team/rust/checked.toml";
    for (from, to, problem) in [
        (
            "language = 'rust', ",
            "",
            "language: The entry names a check and no language, so the check never runs.",
        ),
        (
            "language = 'rust'",
            "language = 'rest'",
            "language: No ecosystem is called 'rest', so the check never runs.",
        ),
        (
            ", run = 'checks/fine.sh'",
            "",
            "run: The entry has a language and names no check to run.",
        ),
    ] {
        let problems = after(|catalogue| catalogue.edit(file, from, to));
        assert_eq!(problems, [format!("{file} evidence[2].{problem}")]);
    }
}

#[test]
fn every_problem_of_the_ecosystems_is_reported() {
    let problems = after(|catalogue| {
        catalogue.write(
            "ecosystems.toml",
            "
[rust]
signatures = [{ folder = 'src' }, { file = '../Cargo.toml' }, { glob = '[' }]
[elixir]
implies = ['phoenix', 'erlang']
signatures = [{ contains = 'x' }, { file = 'mix.exs' }, { glob = '*', file = 'x' }, { glob = '' }]
[phoenix]
implies = ['elixir']
signatures = []
[cobol]
signature = []
[go]
signatures = [
  { holds = '' },
  { holds = 'src/*.go' },
  { holds = '[' },
  { holds = '*.go', contains = 'x' },
  { all = [] },
  { all = 'go.mod' },
  { all = [{ file = 'go.mod' }], file = 'x' },
  { all = [{ file = 'go.mod' }, { folder = 'src' }, { all = [{ glob = '' }] }] },
]
",
        );
    });
    let in_file: Vec<&str> = problems
        .iter()
        .map(|problem| problem.strip_prefix("ecosystems.toml ").unwrap())
        .collect();
    for (found, expected) in in_file.iter().zip([
        "cobol: It cannot be used: unknown field `signature`",
        "elixir.signatures[1]: It cannot be used: a signature is one of file, file with contains, glob, holds, and all.",
        "elixir.signatures[3]: It cannot be used: a signature is one of file, file with contains, glob, holds, and all.",
        "elixir.signatures[4]: It cannot be used: it looks for an empty text.",
        "go.signatures[1]: It cannot be used: it looks for an empty text.",
        "go.signatures[2]: It cannot be used: holds is the name of a file in any folder, and 'src/*.go' has a '/'.",
        "go.signatures[3]: It cannot be used: the holds '[' is not valid",
        "go.signatures[4]: It cannot be used: a signature is one of file, file with contains, glob, holds, and all.",
        "go.signatures[5].all: It is empty, so no codebase is recognized by it.",
        "go.signatures[6]: It cannot be used: invalid type: string \"go.mod\", expected a sequence.",
        "go.signatures[7]: It cannot be used: a signature is one of file, file with contains, glob, holds, and all.",
        "go.signatures[8].all[2]: It cannot be used: unknown field `folder`",
        "go.signatures[8].all[3].all[1]: It cannot be used: it looks for an empty text.",
        "phoenix.signatures: It is empty, so no codebase is recognized by it.",
        "rust.signatures[1]: It cannot be used: unknown field `folder`",
        "rust.signatures[2]: It cannot be used: the file '../Cargo.toml' is not a path inside a codebase.",
        "rust.signatures[3]: It cannot be used: the glob '[' is not valid",
        "elixir.implies: It implies 'erlang', which is not declared.",
        "elixir.implies: It implies itself: elixir, then phoenix, then elixir.",
        "phoenix.implies: It implies itself: phoenix, then elixir, then phoenix.",
        "cobol: No record is in a folder of this name, and no check is for it.",
        "go: No record is in a folder of this name, and no check is for it.",
    ]) {
        assert!(found.starts_with(expected), "{in_file:#?}");
    }
    assert_eq!(in_file.len(), 22, "{in_file:#?}");
}

#[test]
fn a_nested_ecosystem_implies_the_one_around_it() {
    let problems = after(|catalogue| {
        catalogue.edit("ecosystems.toml", "implies = ['elixir']", "");
    });
    assert_eq!(
        problems,
        [
            "ecosystems.toml phoenix.implies: The folder 'phoenix' is inside 'elixir', and the ecosystem does not imply it."
        ]
    );
}

#[test]
fn without_a_usable_declaration_only_that_is_reported() {
    let missing = after(|catalogue| {
        fs::remove_file(catalogue.root().join("ecosystems.toml")).unwrap();
    });
    assert_eq!(
        missing,
        [
            "ecosystems.toml -: The catalogue has no such file, and its records name ecosystems: elixir, phoenix, rust."
        ]
    );
    let broken = after(|catalogue| catalogue.write("ecosystems.toml", "[rust\n"));
    assert_eq!(broken.len(), 1);
    assert!(
        broken[0].starts_with("ecosystems.toml -: Line 1 is not valid TOML: "),
        "{broken:?}"
    );
}

#[test]
fn a_catalogue_of_general_intents_needs_no_ecosystems() {
    let problems = after(|catalogue| {
        fs::remove_file(catalogue.root().join("ecosystems.toml")).unwrap();
        for folder in ["elixir", "rust"] {
            fs::remove_dir_all(catalogue.root().join("intents/team").join(folder)).unwrap();
        }
    });
    assert!(problems.is_empty(), "{problems:?}");
}

#[test]
fn the_text_lists_every_file_once_with_what_to_do() {
    let catalogue = Catalogue::new();
    for file in ["general", "elixir/lists"] {
        catalogue.edit(&format!("intents/team/{file}.toml"), "'proposed'", "'done'");
    }
    catalogue.edit("intents/team/rust/checked.toml", "checks/fine.sh", "checks/gone.sh");
    let output = catalogue.run(&[]);
    assert_eq!(output.status.code(), Some(1));
    let said = text(&output.stdout);
    let (_, rest) = said.split_once("\n\n").unwrap();
    assert_eq!(
        rest,
        "\
intents/team/elixir/lists.toml
intents/team/general.toml
  status: 'done' is not a status.
    Use one of these: hypothesized, proposed, accepted, active, deprecated, contradicted, superseded.

intents/team/rust/checked.toml
  evidence[2].run: The catalogue has no file checks/gone.sh.
    Name a file of the catalogue by its path from the root, such as packs/rust/checks/name.sh.

Found 3 problems in 3 files. Looked at 4 records, 1 check and 3 ecosystems.
"
    );
    assert_eq!(text(&catalogue.run(&[]).stdout), said);
}

#[test]
fn files_on_disk_are_read_unless_a_commit_is_named() {
    let catalogue = Catalogue::new();
    let commit = catalogue.commit();
    let short = &commit[..7];
    let root = catalogue.root().canonicalize().unwrap();
    let first_line = |output: &Output| text(&output.stdout).lines().next().unwrap().to_owned();
    assert_eq!(
        first_line(&catalogue.run(&[])),
        format!(
            "Read the files on disk in {}. They are those of commit {short}.",
            root.display()
        )
    );

    catalogue.edit("intents/team/general.toml", "'proposed'", "'done'");
    let on_disk = catalogue.run(&[]);
    assert_eq!(on_disk.status.code(), Some(1));
    assert_eq!(
        first_line(&on_disk),
        format!(
            "Read the files on disk in {}, with changes that are not committed.",
            root.display()
        )
    );
    assert_eq!(
        catalogue.report(&["--working-files"])["catalogue"]["revision"],
        json!({"next_after": commit})
    );

    let committed = catalogue.run(&["--catalogue-revision", "HEAD"]);
    assert_eq!(committed.status.code(), Some(0));
    assert_eq!(first_line(&committed), format!("Read commit {short} of {}.", root.display()));
    assert!(text(&committed.stderr).contains("changes that are not committed"));
}

#[test]
fn a_commit_with_a_check_that_is_not_executable_is_reported() {
    let catalogue = Catalogue::new();
    catalogue.mode("checks/fine.sh", 0o644);
    catalogue.commit();
    catalogue.mode("checks/fine.sh", 0o755);
    assert!(catalogue.problems().is_empty());
    let report = catalogue.report(&["--catalogue-revision", "HEAD"]);
    assert_eq!(
        listed(&report),
        [
            "intents/team/rust/checked.toml evidence[2].run: The file checks/fine.sh is not executable, so the check cannot be run."
        ]
    );
}

#[test]
fn the_catalogue_is_the_one_named_or_the_one_around_the_current_folder() {
    let (here, other) = (Catalogue::new(), Catalogue::new());
    here.edit("intents/team/general.toml", "'proposed'", "'done'");
    let inside = here.root().join("intents/team/rust");
    assert_eq!(here.run_in(&inside, &[]).status.code(), Some(1));
    // The folder of a pack has records too, and is no catalogue of its own.
    here.move_to_pack("rust", "team/rust/checked");
    let inside = here.root().join("packs/rust");
    assert_eq!(here.run_in(&inside, &[]).status.code(), Some(1));
    let named = other.root();
    let named = named.to_str().unwrap();
    assert_eq!(here.run_in(&inside, &["--catalogue", named]).status.code(), Some(0));
}

#[test]
fn a_catalogue_that_cannot_be_looked_at_ends_with_2() {
    let catalogue = Catalogue::new();
    let refused = |folder: &Path, arguments: &[&str]| {
        let output = catalogue.run_in(folder, arguments);
        assert_eq!(output.status.code(), Some(2), "{arguments:?}");
        assert_eq!(text(&output.stdout), "");
        text(&output.stderr)
    };
    // A repository inside a catalogue is not a part of it.
    let apart = catalogue.root().join("apart");
    fs::create_dir_all(apart.join(".git")).unwrap();
    assert!(refused(&apart, &[]).contains("--catalogue DIR"));

    let empty = tempfile::tempdir().unwrap();
    let empty_folder = empty.path().to_str().unwrap();
    assert!(refused(&apart, &["--catalogue", empty_folder]).contains("has no intents folder"));
    fs::create_dir(empty.path().join("intents")).unwrap();
    assert!(refused(&apart, &["--catalogue", empty_folder]).contains("has no records"));
    assert!(refused(&apart, &["--catalogue", "nowhere"]).contains("cannot be read"));
}

/// An entry of a pack, sound unless `more` makes it something else.
fn entry(intent: &str, more: &str) -> String {
    format!(
        "[[checks]]\nintent = '{intent}'\ntype = 'static-check'\ndescription = 'Run it.'\n{more}\n"
    )
}

const RUST_PACK: &str = "packs/rust/pack.toml";

/// The problems of a sound catalogue with this pack for Rust.
fn with_pack(text: &str) -> Vec<String> {
    after(|catalogue| catalogue.write(RUST_PACK, text))
}

#[test]
fn packs_are_counted_and_their_checks_are_checks() {
    let catalogue = Catalogue::new();
    let sound = entry("team/general", "run = 'checks/fine.sh'")
        + &entry("team/general", "tool = 'clippy'\nrules = ['panic']\nrequired = true");
    catalogue.write(RUST_PACK, &sound);
    // Nothing reads the other files of a pack.
    catalogue.write("packs/rust/notes.toml", "not toml");
    catalogue.write("packs/README.md", "Words.");
    let output = catalogue.run(&[]);
    assert!(
        text(&output.stdout).ends_with(
            "The catalogue can be used. It has 4 records, 1 language pack, 3 checks and 3 ecosystems.\n"
        ),
        "{output:?}"
    );
    assert_eq!(
        catalogue.report(&[])["examined"],
        json!({"records": 4, "packs": 1, "checks": 3, "ecosystems": 3})
    );
    assert!(!catalogue.root().join("checks/ran").exists());
}

#[test]
fn a_pack_that_cannot_be_read_is_reported_and_the_rest_is_looked_at() {
    let problems = after(|catalogue| {
        catalogue.write(RUST_PACK, "a = 1\nchecks = what\n");
        catalogue.write("packs/elixir/pack.toml", "version = 1\nchecks = 'none'\n");
        fs::create_dir_all(catalogue.root().join("packs/phoenix")).unwrap();
        fs::write(catalogue.root().join("packs/phoenix/pack.toml"), [0xff, 0xfe]).unwrap();
        catalogue.edit("intents/team/general.toml", "'proposed'", "'done'");
    });
    assert_eq!(problems.len(), 5, "{problems:#?}");
    assert_eq!(problems[0], "intents/team/general.toml status: 'done' is not a status.");
    assert_eq!(
        problems[1..3],
        [
            "packs/elixir/pack.toml checks: It is not a list of checks.",
            "packs/elixir/pack.toml version: A pack has no such field.",
        ]
    );
    assert!(problems[3].starts_with("packs/phoenix/pack.toml -: It cannot be read: "));
    assert!(problems[4].starts_with("packs/rust/pack.toml -: Line 2 is not valid TOML: "));
}

#[test]
fn a_pack_is_for_an_ecosystem_that_is_declared() {
    let problems = after(|catalogue| {
        catalogue
            .write("packs/fortran/pack.toml", &entry("team/general", "run = 'checks/fine.sh'"));
        // A folder with no pack in it is no better.
        catalogue.write("packs/cobol/notes.md", "Words.");
        catalogue.write("packs/elixir/notes.md", "Words.");
    });
    let undeclared = |pack: &str| {
        format!(
            "The pack is in the folder '{pack}', and ecosystems.toml declares no ecosystem of that name."
        )
    };
    assert_eq!(
        problems,
        [
            format!("packs/cobol -: {}", undeclared("cobol")),
            format!("packs/fortran/pack.toml -: {}", undeclared("fortran")),
        ]
    );
    // Nothing else names Go, and its pack does.
    let used = after(|catalogue| {
        let declared = format!("{ECOSYSTEMS}\n[go]\nsignatures = [{{ file = 'go.mod' }}]\n");
        catalogue.write("ecosystems.toml", &declared);
        catalogue.write("packs/go/pack.toml", &entry("team/general", "run = 'checks/fine.sh'"));
    });
    assert!(used.is_empty(), "{used:?}");
}

#[test]
fn without_a_declaration_a_pack_counts_as_naming_its_language() {
    let problems = after(|catalogue| {
        fs::remove_file(catalogue.root().join("ecosystems.toml")).unwrap();
        catalogue.write("packs/go/pack.toml", &entry("team/general", "run = 'checks/fine.sh'"));
    });
    assert_eq!(
        problems,
        [
            "ecosystems.toml -: The catalogue has no such file, and its records and packs name ecosystems: elixir, go, phoenix, rust."
        ]
    );
}

#[test]
fn each_fault_of_an_entry_of_a_pack_is_reported_at_its_field() {
    let fine = "run = 'checks/fine.sh'";
    for (text, problem) in [
        (
            format!("[[checks]]\ntype = 'a'\ndescription = 'b'\n{fine}\n"),
            "intent: It is missing or empty.",
        ),
        (entry("team/gone", fine), "intent: The catalogue has no intent 'team/gone'."),
        (entry("team/a b", fine), "intent: 'team/a b' is not the key of a record."),
        (
            entry("team/rust/checked", fine),
            "intent: 'team/rust/checked' is not general: it is in the folder 'rust'. A pack checks general intents.",
        ),
        (
            entry("team/general", &format!("{fine}\nlanguage = 'rust'")),
            "language: The folder of the pack says the language.",
        ),
        (entry("team/general", ""), "run: The entry names no check."),
        (entry("team/general", "run = ' '"), "run: The entry names no check."),
        (
            entry("team/general", "run = 'checks/gone.sh'"),
            "run: The catalogue has no file checks/gone.sh.",
        ),
        (
            format!("[[checks]]\nintent = 'team/general'\ndescription = 'b'\n{fine}\n"),
            "type: It is missing or empty.",
        ),
        (
            format!("[[checks]]\nintent = 'team/general'\ntype = 'a'\n{fine}\n"),
            "description: It is missing or empty.",
        ),
    ] {
        assert_eq!(with_pack(&text), [format!("{RUST_PACK} checks[1].{problem}")], "{text}");
    }
    // The same as in the evidence of a record.
    for (more, fields) in [
        ("run = 'checks/plain.sh'", vec!["run"]),
        ("run = 'checks/fine.sh'\ntool = 'clippy'\nrules = ['panic']", vec!["run"]),
        ("tool = 'clippy'", vec!["rules"]),
        ("rules = ['panic']", vec!["tool"]),
        ("tool = 'clippy'\nrules = ['panic', ' ']", vec!["rules[2]"]),
    ] {
        let in_the_pack = after(|catalogue| {
            catalogue.write("checks/plain.sh", "echo\n");
            catalogue.write(RUST_PACK, &entry("team/general", more));
        });
        let in_the_record = after(|catalogue| {
            catalogue.write("checks/plain.sh", "echo\n");
            let more = more.replace('\n', ", ");
            let from = "language = 'rust', run = 'checks/fine.sh'";
            catalogue.edit(
                "intents/team/rust/checked.toml",
                from,
                &format!("language = 'rust', {more}"),
            );
        });
        let expected: Vec<String> = in_the_record
            .iter()
            .map(|problem| {
                problem.replace(
                    "intents/team/rust/checked.toml evidence[2]",
                    &format!("{RUST_PACK} checks[1]"),
                )
            })
            .collect();
        assert_eq!(in_the_pack, expected, "{more}");
        for (problem, field) in in_the_pack.iter().zip(&fields) {
            assert!(problem.starts_with(&format!("{RUST_PACK} checks[1].{field}: ")), "{problem}");
        }
        assert_eq!(in_the_pack.len(), fields.len(), "{in_the_pack:?}");
    }
}

#[test]
fn an_entry_of_the_wrong_shape_does_not_hide_the_next() {
    let problems = with_pack(
        &(entry("team/general", "run = 5")
            + &entry("team/general", "run = 'checks/fine.sh'\nweight = 1")
            + &entry("team/gone", "run = 'checks/fine.sh'")),
    );
    assert_eq!(problems.len(), 3, "{problems:#?}");
    assert!(problems[0].starts_with(&format!("{RUST_PACK} checks[1]: It cannot be read: ")));
    assert!(problems[1].starts_with(&format!("{RUST_PACK} checks[2]: It cannot be read: ")));
    assert!(problems[1].contains("weight"), "{problems:#?}");
    assert_eq!(
        problems[2],
        format!("{RUST_PACK} checks[3].intent: The catalogue has no intent 'team/gone'.")
    );
}

#[test]
fn a_general_intent_leaves_the_languages_to_the_packs() {
    let checked = |more: &str| {
        let catalogue = Catalogue::new();
        catalogue.edit(
            "intents/team/general.toml",
            "required = true }]",
            &format!("required = true }}, {{ type = 'lint', description = 'Run it.', {more} }}]"),
        );
        catalogue
    };
    let catalogue = checked("language = 'rust', run = 'checks/fine.sh'");
    let report = catalogue.report(&[]);
    assert_eq!(
        report["problems"],
        json!([{
            "file": "intents/team/general.toml",
            "field": "evidence[2].language",
            "problem": "The intent is general, and how a language is checked for it is said in the pack of that language.",
            "fix": "Move the entry to packs/rust/pack.toml, under [[checks]], with intent = \"team/general\" and without language.",
        }])
    );
    // A name that is not declared is reported as that and nothing more.
    let problems = checked("language = 'fortran', run = 'checks/fine.sh'").problems();
    assert_eq!(
        problems,
        [
            "intents/team/general.toml evidence[2].language: No ecosystem is called 'fortran', so the check never runs."
        ]
    );
    // Without a declaration, nobody can say that there is a pack to move it to.
    let catalogue = checked("language = 'rust', run = 'checks/fine.sh'");
    fs::remove_file(catalogue.root().join("ecosystems.toml")).unwrap();
    assert_eq!(catalogue.problems().len(), 1);
    // The fix makes the catalogue sound.
    let catalogue = Catalogue::new();
    catalogue.write(RUST_PACK, &entry("team/general", "run = 'checks/fine.sh'"));
    assert!(catalogue.problems().is_empty());
}

#[test]
fn records_in_packs_are_looked_at_like_any_other() {
    let catalogue = Catalogue::new();
    catalogue.move_to_pack("rust", "team/rust/checked");
    // Phoenix is in the pack of Elixir, and what others name keeps its name.
    catalogue.move_to_pack("elixir", "team/elixir/lists");
    catalogue.move_to_pack("elixir", "team/elixir/phoenix/streams");
    let report = catalogue.report(&[]);
    assert_eq!(listed(&report), Vec::<String>::new());
    // A pack with records alone is a pack.
    assert_eq!(
        report["examined"],
        json!({"records": 4, "packs": 2, "checks": 1, "ecosystems": 3})
    );
    // What is wrong in one is said at its own path.
    let checked = in_pack("rust", "team/rust/checked");
    catalogue.edit(&checked, "'proposed'", "'done'");
    catalogue
        .write(&in_pack("elixir", "team/elixir/maps"), &record("team/elixir/lists", REVIEW, ""));
    let lists = in_pack("elixir", "team/elixir/lists");
    let maps = in_pack("elixir", "team/elixir/maps");
    assert_eq!(
        catalogue.problems(),
        [
            format!("{lists} id: 'team/elixir/lists' is also the id of {maps}."),
            format!("{maps} id: 'team/elixir/lists' is also the id of {lists}."),
            format!("{checked} status: 'done' is not a status."),
        ]
    );
    // The place for a check of an intent in a pack is the record there.
    let catalogue = Catalogue::new();
    catalogue.move_to_pack("rust", "team/rust/checked");
    catalogue.write(RUST_PACK, &entry("team/rust/checked", "run = 'checks/fine.sh'"));
    assert_eq!(
        catalogue.report(&[])["problems"][0]["fix"],
        format!("Put the check in the evidence of {checked}, with its language.")
    );
}

#[test]
fn a_record_is_in_the_folder_where_it_belongs() {
    let catalogue = Catalogue::new();
    let told = |catalogue: &Catalogue| -> Vec<(String, String)> {
        let report = catalogue.report(&[]);
        let text = |value: &Value| value.as_str().unwrap().to_owned();
        report["problems"]
            .as_array()
            .unwrap()
            .iter()
            .map(|problem| (text(&problem["file"]), text(&problem["fix"])))
            .collect()
    };
    let (lists, streams) = ("team/elixir/lists", "team/elixir/phoenix/streams");
    let move_it =
        |from: String, to: String| (from, format!("Move it to {to}. Its key stays the same."));
    // A pack with checks and no folder of records asks for nothing.
    catalogue.write("packs/elixir/pack.toml", "");
    assert!(told(&catalogue).is_empty());
    // An empty one does, for what is nested in it too.
    fs::create_dir(catalogue.root().join("packs/elixir/intents")).unwrap();
    assert_eq!(
        told(&catalogue),
        [lists, streams].map(|key| move_it(format!("intents/{key}.toml"), in_pack("elixir", key)))
    );
    assert_eq!(
        catalogue.problems()[0],
        "intents/team/elixir/lists.toml -: It is under intents, and the elixir pack has a folder for its records."
    );
    catalogue.move_to_pack("elixir", lists);
    catalogue.move_to_pack("elixir", streams);
    assert!(told(&catalogue).is_empty());

    // A record in a pack is of that pack.
    catalogue.move_to_pack("elixir", "team/general");
    catalogue.move_to_pack("elixir", "team/rust/checked");
    assert_eq!(
        told(&catalogue),
        ["team/general", "team/rust/checked"]
            .map(|key| move_it(in_pack("elixir", key), format!("intents/{key}.toml")))
    );
    assert_eq!(
        catalogue.problems()[0],
        "packs/elixir/intents/team/general.toml -: It is in the pack 'elixir', and 'team/general' is not in a folder of that name, so it is not of that pack."
    );
}

#[test]
fn a_second_record_of_an_intent_is_reported_and_not_looked_at() {
    let problems = after(|catalogue| {
        catalogue.write(&in_pack("rust", "team/rust/checked"), "not toml");
    });
    assert_eq!(
        problems,
        [
            "intents/team/rust/checked.toml -: It is under intents, and the rust pack has a folder for its records.",
            "packs/rust/intents/team/rust/checked.toml -: intents/team/rust/checked.toml is the record of the same intent, 'team/rust/checked'. That one is used, and this one is not.",
        ]
    );
}
