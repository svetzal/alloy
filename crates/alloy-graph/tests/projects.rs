//! The projects of a codebase: what the catalogue recognizes in its folders, and
//! what a person said about them.
#![expect(
    clippy::panic,
    clippy::unwrap_used,
    reason = "a helper of a test stops it by failing"
)]
mod common;

use alloy_graph::{
    DomainModel, Error, GraphStore, Inputs, ecosystems,
    files::{DiskFiles, FileGateway, MemoryFiles},
};
use common::environment_on;
use std::{
    fs,
    path::{Path, PathBuf},
};

const DECLARED: &str = r#"
[elixir]
signatures = [{ file = "mix.exs" }]
[phoenix]
implies = ["elixir"]
signatures = [{ file = "mix.exs", contains = ":phoenix" }]
[rust]
signatures = [{ file = "Cargo.toml" }]
[csharp]
signatures = [{ glob = "*.sln" }]
[typescript]
signatures = [{ all = [{ file = "tsconfig.json" }, { holds = "*[!d].ts" }] }]
[bun-cli]
implies = ["typescript"]
signatures = [{ all = [{ file = "bun.lock" }, { file = "package.json", contains = '"bin"' }] }]
"#;

/// A codebase in `/world/code` with these files.
fn codebase(files: &[(&str, &str)]) -> MemoryFiles {
    let code = Path::new("/world/code");
    let codebase = MemoryFiles::new(files.iter().map(|(name, text)| (code.join(name), *text)));
    codebase.put_folder(code);
    codebase
}

/// The model of a catalogue that declares this and has a check for COBOL.
fn model(declared: &str) -> DomainModel {
    let check =
        "title = 'A'\nevidence = [{ type = 'check', language = 'cobol', run = 'checks/x' }]";
    let atlas = Path::new("/world/atlas");
    let files = MemoryFiles::new([
        (atlas.join("intents/team/a.toml"), check),
        (atlas.join(ecosystems::FILE), declared),
    ]);
    files.put_folder("/world/code");
    let inputs = Inputs {
        atlas: Some(atlas.into()),
        editable: false,
        repository: Some("/world/code".into()),
    };
    GraphStore::build(&inputs, environment_on(&files)).unwrap().domain().unwrap()
}

/// The projects of the codebase in `root`, for the catalogue in `atlas` that
/// declares this. Each is told as "folder: ecosystems", with those checked
/// elsewhere in brackets.
fn told_with(
    files: &dyn FileGateway,
    atlas: &Path,
    declared: &str,
    root: &Path,
) -> Result<Vec<String>, String> {
    let projects = ecosystems::of_codebase(files, atlas, root, &model(declared))
        .map_err(|error| error.to_string())?;
    Ok(projects
        .iter()
        .map(|project| {
            let names: Vec<String> = project
                .ecosystems
                .iter()
                .map(|name| {
                    if project.checked.contains(name) {
                        name.clone()
                    } else {
                        format!("({name})")
                    }
                })
                .collect();
            format!("{}: {}", project.place(), names.join(" "))
        })
        .collect())
}

/// The projects of the codebase in this folder of the files.
fn told_in(root: &str, declared: &str, files: &MemoryFiles) -> Result<Vec<String>, String> {
    let atlas = Path::new("/world/atlas");
    files.put(atlas.join(ecosystems::FILE), declared);
    told_with(files, atlas, declared, Path::new(root))
}

fn told(declared: &str, files: &MemoryFiles) -> Result<Vec<String>, String> {
    told_in("/world/code", declared, files)
}

/// The projects of a codebase with these files.
fn with(files: &[(&str, &str)]) -> Vec<String> {
    told(DECLARED, &codebase(files)).unwrap()
}

/// Write files in a folder on disk.
fn write(root: &Path, files: &[(&str, &str)]) {
    for (name, text) in files {
        let file = root.join(name);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }
}

/// The projects of a codebase on disk.
fn told_on_disk(root: &Path) -> Vec<String> {
    let atlas = tempfile::tempdir().unwrap();
    write(atlas.path(), &[(ecosystems::FILE, DECLARED)]);
    told_with(&DiskFiles, atlas.path(), DECLARED, root).unwrap()
}

/// The projects of a codebase on disk with these files.
fn with_on_disk(files: &[(&str, &str)]) -> Vec<String> {
    let root = tempfile::tempdir().unwrap();
    write(root.path(), files);
    told_on_disk(root.path())
}

#[test]
fn ecosystems_are_recognized_by_a_file_its_text_or_a_pattern() {
    assert_eq!(with(&[("mix.exs", "deps")]), [".: elixir"]);
    assert_eq!(with(&[("mix.exs", "{:phoenix}")]), [".: elixir phoenix"]);
    assert_eq!(with(&[("rate.sln", "")]), [".: csharp"]);
}

#[test]
fn a_project_can_be_in_any_folder() {
    assert_eq!(with(&[("apps/shop/mix.exs", ":phoenix")]), ["apps/shop: elixir phoenix"]);
    // Two beside each other are two, whatever they are written in.
    assert_eq!(
        with(&[("b/mix.exs", ""), ("a/mix.exs", ""), ("c/Cargo.toml", "")]),
        ["a: elixir", "b: elixir", "c: rust"]
    );
}

#[test]
fn the_outermost_folder_stands_for_an_ecosystem_in_everything_below_it() {
    assert_eq!(
        with(&[
            ("Cargo.toml", ""),
            ("crates/a/Cargo.toml", ""),
            ("web/mix.exs", ":phoenix"),
            ("web/native/nif/Cargo.toml", ""),
            ("web/client/mix.exs", ""),
        ]),
        [".: rust", "web: elixir phoenix"]
    );
}

#[test]
fn a_folder_that_adds_an_ecosystem_has_all_of_its_own_and_is_checked_for_the_new_one() {
    assert_eq!(
        with(&[("mix.exs", ""), ("web/mix.exs", ":phoenix")]),
        [".: elixir", "web: (elixir) phoenix"]
    );
}

#[test]
fn a_signature_can_need_several_things_and_files_anywhere_below() {
    let web = [("mix.exs", ""), ("assets/tsconfig.json", "")];
    assert_eq!(with(&web), [".: elixir"]);
    assert_eq!(with(&[&web[..], &[("assets/js/types/index.d.ts", "")]].concat()), [".: elixir"]);
    assert_eq!(
        with(&[&web[..], &[("assets/js/app.ts", "")]].concat()),
        [".: elixir", "assets: typescript"]
    );
    // Files that are not looked at do not count.
    assert_eq!(with(&[&web[..], &[("assets/vendor/lib.ts", "")]].concat()), [".: elixir"]);
    // Nor does one beside the folder.
    assert_eq!(with(&[&web[..], &[("assets-old/lib.ts", "")]].concat()), [".: elixir"]);

    let site = [("Cargo.toml", ""), ("bun.lock", "")];
    assert_eq!(with(&[&site[..], &[("package.json", "{}")]].concat()), [".: rust"]);
    assert_eq!(
        with(&[&site[..], &[("package.json", r#"{"bin": {}}"#)]].concat()),
        [".: bun-cli rust typescript"]
    );
}

#[test]
fn a_signature_with_a_path_starts_from_the_folder_that_is_tried() {
    let files = codebase(&[
        ("apps/a/config/app.toml", ""),
        ("apps/b/.tool/version", ""),
        ("apps/c/fixtures/x", ""),
    ]);
    // What is in a folder that is not entered can still be named.
    let declared = "
[a]
signatures = [{ file = 'config/app.toml' }]
[b]
signatures = [{ file = '.tool/version' }]
[c]
signatures = [{ file = './fixtures' }]";
    assert_eq!(told(declared, &files).unwrap(), ["apps/a: a", "apps/b: b", "apps/c: c"]);
}

#[test]
fn folders_whose_code_is_not_the_codebases_own_are_not_entered() {
    for folder in [
        "node_modules/x",
        "vendor/x",
        "third_party/x",
        "deps/x",
        "target/package",
        "_build/dev",
        "test/fixtures/app",
        "testdata",
        ".tools/x",
    ] {
        let manifest = format!("{folder}/Cargo.toml");
        assert_eq!(with(&[("mix.exs", ""), (&manifest, "")]), [".: elixir"], "{folder}");
    }
    assert_eq!(with(&[("mix.exs", ""), ("targets/Cargo.toml", "")]).len(), 2);

    // The codebase itself can be in such a folder.
    for root in ["/world/vendor", "/world/.hidden"] {
        let files = MemoryFiles::new([
            (format!("{root}/Cargo.toml"), ""),
            (format!("{root}/web/mix.exs"), ""),
        ]);
        assert_eq!(told_in(root, DECLARED, &files).unwrap(), [".: rust", "web: elixir"]);
    }
}

#[test]
fn a_repository_inside_the_codebase_is_not_entered() {
    // A submodule has a file called .git, and a clone has a folder.
    for git in ["tools/.git", "tools/.git/HEAD"] {
        assert_eq!(
            with(&[
                (".git/HEAD", ""),
                ("mix.exs", ""),
                ("tools/Cargo.toml", ""),
                (git, "")
            ]),
            [".: elixir"]
        );
    }
}

#[test]
#[ignore = "integration: the file system"]
fn what_the_codebase_ignores_says_nothing_with_or_without_git() {
    let files = [
        (".gitignore", "/scratch/\n*.sln\n"),
        ("mix.exs", ""),
        ("scratch/Cargo.toml", ""),
        ("made.sln", ""),
        ("apps/.gitignore", "generated\n"),
        ("apps/generated/Cargo.toml", ""),
    ];
    assert_eq!(with_on_disk(&files), [".: elixir"]);
    assert_eq!(with_on_disk(&[&files[..], &[(".git/HEAD", "")]].concat()), [".: elixir"]);
    // What one person told their own git to ignore changes nothing.
    assert_eq!(
        with_on_disk(&[
            (".git/info/exclude", "tools\n"),
            (".ignore", "tools\n"),
            ("tools/Cargo.toml", ""),
        ]),
        ["tools: rust"]
    );

    // Nor does what is ignored around the codebase.
    let around = tempfile::tempdir().unwrap();
    write(around.path(), &[(".gitignore", "web\n"), ("code/web/mix.exs", "")]);
    assert_eq!(told_on_disk(&around.path().join("code")), ["web: elixir"]);
}

/// The files of a codebase with this name.
fn named(files: &dyn FileGateway, root: &Path, name: &str) -> Vec<PathBuf> {
    ecosystems::files_named(files, root, name).unwrap()
}

#[test]
fn files_of_a_name_are_found_in_the_folders_that_are_entered() {
    let files = codebase(&[
        ("Cargo.toml", ""),
        ("crates/b/Cargo.toml", ""),
        ("crates/a/Cargo.toml", ""),
        ("crates/a/Cargo.toml.orig", ""),
        // A folder can have the name.
        ("odd/Cargo.toml/x", ""),
        ("target/package/x/Cargo.toml", ""),
        ("tests/fixtures/app/Cargo.toml", ""),
        // This keeps projects from being looked for, and hides no file.
        (ecosystems::SETTINGS, "leave_out = ['prototypes']"),
        ("prototypes/Cargo.toml", ""),
        // A file can be hidden, and a hidden folder is not entered.
        (".credo.exs", ""),
        ("config/.credo.exs", ""),
        (".cache/.credo.exs", ""),
    ]);
    let root = Path::new("/world/code");
    let expected = [
        "Cargo.toml",
        "crates/a/Cargo.toml",
        "crates/b/Cargo.toml",
        "prototypes/Cargo.toml",
    ];
    assert_eq!(named(&files, root, "Cargo.toml"), expected.map(PathBuf::from));
    let expected = [".credo.exs", "config/.credo.exs"];
    assert_eq!(named(&files, root, ".credo.exs"), expected.map(PathBuf::from));
    assert!(matches!(
        ecosystems::files_named(&files, &root.join("nowhere"), "x"),
        Err(Error::Io { .. })
    ));
}

#[test]
#[ignore = "integration: the file system"]
fn files_of_a_name_are_not_found_in_a_folder_that_the_codebase_ignores() {
    let root = tempfile::tempdir().unwrap();
    write(
        root.path(),
        &[
            ("Cargo.toml", ""),
            ("crates/a/Cargo.toml", ""),
            (".gitignore", "scratch\n"),
            ("scratch/Cargo.toml", ""),
        ],
    );
    assert_eq!(
        named(&DiskFiles, root.path(), "Cargo.toml"),
        ["Cargo.toml", "crates/a/Cargo.toml"].map(PathBuf::from)
    );
}

/// The projects of one codebase with these settings.
fn settled(settings: &str) -> Result<Vec<String>, String> {
    let files = codebase(&[
        ("mix.exs", ""),
        ("prototypes/a/Cargo.toml", ""),
        ("prototypes-kept/Cargo.toml", ""),
        ("tools/old/Cargo.toml", ""),
        (ecosystems::SETTINGS, settings),
    ]);
    told(DECLARED, &files)
}

#[test]
fn no_project_is_looked_for_in_a_folder_that_a_person_left_out() {
    assert_eq!(
        settled("").unwrap(),
        [
            ".: elixir",
            "prototypes/a: rust",
            "prototypes-kept: rust",
            "tools/old: rust"
        ]
    );
    assert_eq!(
        settled("leave_out = ['prototypes', './tools/old/']").unwrap(),
        [".: elixir", "prototypes-kept: rust"]
    );
}

#[test]
fn a_folder_that_cannot_be_left_out_is_named() {
    for (name, why) in [
        ("prototype", "which does not exist"),
        ("..", "which is not inside the codebase"),
        ("tools/../..", "which is not inside the codebase"),
        (".", "which is the root itself"),
        ("", "which is the root itself"),
        ("tools/..", "which is the root itself"),
        ("mix.exs", "which is not a folder"),
        ("/", "which is not a path from the root of the codebase"),
    ] {
        let error = settled(&format!("leave_out = ['tools', '{name}']")).unwrap_err();
        let said = format!("assay.toml cannot be used: leave_out names '{name}', {why}. ");
        assert!(error.starts_with(&said), "{error}");
    }
    let error = settled("ecosystems = ['rust']\nleave_out = ['tools']").unwrap_err();
    assert!(error.contains("it has both ecosystems and leave_out"), "{error}");
}

#[test]
fn ecosystems_a_person_named_are_one_project_at_the_root() {
    let named = settled;
    assert_eq!(named("ecosystems = ['phoenix']").unwrap(), [".: elixir phoenix"]);
    // One that only a check names is known too.
    assert_eq!(named("ecosystems = ['cobol']").unwrap(), [".: cobol"]);
    assert_eq!(
        named("ecosystems = ['perl']").unwrap_err(),
        "assay.toml names the ecosystem 'perl', which the catalogue does not have. It has: bun-cli, cobol, csharp, elixir, phoenix, rust, typescript"
    );
    assert!(named("ecosystems = 3").unwrap_err().starts_with("assay.toml cannot be used: "));
}

#[test]
fn a_person_can_say_that_a_codebase_has_no_ecosystems() {
    // Nothing is looked for, although the catalogue would recognize some here.
    assert_eq!(settled("ecosystems = []").unwrap(), [".: "]);

    let atlas = Path::new("/world/atlas");
    let files = MemoryFiles::new([
        (atlas.join("intents/team/general.toml"), "title = 'General'"),
        (atlas.join("intents/team/rust/narrow.toml"), "title = 'Narrow'"),
        (atlas.join(ecosystems::FILE), DECLARED),
        ("/world/code/Cargo.toml".into(), ""),
        ("/world/code/assay.toml".into(), "ecosystems = []"),
    ]);
    let inputs = Inputs {
        atlas: Some(atlas.into()),
        editable: false,
        repository: Some("/world/code".into()),
    };
    let model = GraphStore::build(&inputs, environment_on(&files)).unwrap().domain().unwrap();
    let projects =
        ecosystems::of_codebase(&files, atlas, Path::new("/world/code"), &model).unwrap();
    let titles: Vec<&str> =
        model.intents_for(&projects).iter().map(|row| row.title.as_str()).collect();
    assert_eq!(titles, ["General"]);
}

#[test]
fn ecosystems_that_cannot_be_known_say_why() {
    for (declared, why) in [
        (
            DECLARED,
            "does not recognize what this codebase is written in, at its root or in a folder below it",
        ),
        ("[a]\nimplies = ['b']\nsignatures = []", "a implies b, which is not declared"),
        (
            "[a]\nsignatures = [{ file = '../x' }]",
            "a: the file '../x' is not a path inside",
        ),
        ("[a]\nsignatures = [{ glob = '[' }]", "a: the glob '[' is not valid"),
        ("[a]\nsignatures = [{ contains = 'x' }]", "a: a signature is one of file"),
        ("[a]\nsignatures = [{ all = [] }]", "a: all is empty"),
        (
            "[a]\nsignatures = [{ all = [{ holds = 'src/*.ts' }] }]",
            "a: holds is the name of a file in any folder, and 'src/*.ts' has a '/'",
        ),
        ("not toml", "ecosystems.toml of the catalogue cannot be used: "),
    ] {
        let error = told(declared, &codebase(&[])).unwrap_err();
        assert!(error.contains(why), "{error}");
    }
}
