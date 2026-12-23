//! What every file gateway does. Each case runs on files in memory, and on purpose
//! on the file system too, so that what a test finds in memory is what happens on
//! disk.
#![expect(
    clippy::panic,
    clippy::unwrap_used,
    reason = "a helper of a test stops it by failing"
)]
mod common;

use alloy_graph::files::{DiskFiles, FileGateway, FileKind, MemoryFiles};
use std::{
    collections::BTreeSet,
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

/// Files to try a gateway on, and the ways to change them without it.
struct Bench {
    root: PathBuf,
    /// `None` when the files are on disk.
    memory: Option<MemoryFiles>,
    /// Keeps the folder on disk until the end of the test.
    _folder: Option<tempfile::TempDir>,
}

impl Bench {
    fn in_memory() -> Self {
        let memory = MemoryFiles::default();
        memory.put_folder("/bench");
        Self {
            root: "/bench".into(),
            memory: Some(memory),
            _folder: None,
        }
    }

    fn on_disk() -> Self {
        let folder = tempfile::tempdir().unwrap();
        Self {
            root: folder.path().canonicalize().unwrap(),
            memory: None,
            _folder: Some(folder),
        }
    }

    fn gateway(&self) -> &dyn FileGateway {
        match &self.memory {
            Some(memory) => memory,
            None => &DiskFiles,
        }
    }

    fn at(&self, path: &str) -> PathBuf {
        self.root.join(path)
    }

    fn put(&self, path: &str, content: impl Into<Vec<u8>>) {
        let path = self.at(path);
        if let Some(memory) = &self.memory {
            memory.put(path, content);
        } else {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content.into()).unwrap();
        }
    }

    fn put_folder(&self, path: &str) {
        match &self.memory {
            Some(memory) => memory.put_folder(self.at(path)),
            None => fs::create_dir_all(self.at(path)).unwrap(),
        }
    }

    fn put_link(&self, path: &str, target: impl AsRef<Path>) {
        match &self.memory {
            Some(memory) => memory.put_link(self.at(path), target.as_ref()),
            None => std::os::unix::fs::symlink(target, self.at(path)).unwrap(),
        }
    }

    /// Set what may be done with a file or folder on disk.
    fn set_mode(&self, path: &str, mode: u32) {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(self.at(path), fs::Permissions::from_mode(mode)).unwrap();
    }

    fn make_executable(&self, path: &str) {
        match &self.memory {
            Some(memory) => memory.set_executable(self.at(path), true),
            None => self.set_mode(path, 0o755),
        }
    }

    fn set_readable(&self, path: &str, readable: bool) {
        match &self.memory {
            Some(memory) => memory.set_readable(self.at(path), readable),
            None => self.set_mode(path, if readable { 0o755 } else { 0 }),
        }
    }

    fn set_writable(&self, folder: &str, writable: bool) {
        match &self.memory {
            Some(memory) => memory.set_writable(self.at(folder), writable),
            None => self.set_mode(folder, if writable { 0o755 } else { 0o555 }),
        }
    }

    fn read(&self, path: &str) -> Result<String, ErrorKind> {
        self.gateway().read(&self.at(path)).map_err(|error| error.kind())
    }

    fn kind(&self, path: &str) -> Option<FileKind> {
        self.gateway().kind(&self.at(path))
    }

    fn is_there(&self, path: &str) -> bool {
        self.gateway().is_there(&self.at(path))
    }

    fn replace(&self, path: &str, text: &str) -> Result<(), ErrorKind> {
        self.gateway().replace(&self.at(path), text).map_err(|error| error.kind())
    }

    fn remove(&self, path: &str) -> Result<(), ErrorKind> {
        self.gateway().remove(&self.at(path)).map_err(|error| error.kind())
    }

    /// A path in full, from the root of the bench.
    fn resolve(&self, path: &str) -> Result<PathBuf, ErrorKind> {
        let full = self.gateway().resolve(&self.at(path)).map_err(|error| error.kind())?;
        Ok(full.strip_prefix(&self.root).unwrap_or(&full).to_owned())
    }

    /// What is in a folder, in order.
    fn list(&self, folder: &str) -> Result<Vec<PathBuf>, ErrorKind> {
        let mut paths = self.gateway().list(&self.at(folder)).map_err(|error| error.kind())?;
        paths.sort();
        Ok(paths)
    }
}

/// Run each case on both sorts of files.
macro_rules! cases {
    ($($name:ident),* $(,)?) => {
        mod in_memory {
            $(#[test]
            fn $name() {
                super::$name(&super::Bench::in_memory());
            })*
        }

        mod on_disk {
            $(#[test]
            #[ignore = "integration: the file system"]
            fn $name() {
                super::$name(&super::Bench::on_disk());
            })*
        }
    };
}

cases![
    a_file_is_read_whole,
    a_file_that_is_not_text_is_read_as_bytes,
    a_folder_is_listed_by_what_is_directly_in_it,
    a_link_is_followed_wherever_it_leads,
    a_link_that_leads_nowhere_is_there_and_is_nothing,
    a_path_with_dots_is_resolved_from_what_is_there,
    a_file_can_be_marked_as_a_program,
    what_may_not_be_read_is_refused,
    a_file_is_replaced_whole_with_the_folders_it_needs,
    a_file_that_is_replaced_keeps_its_mark,
    a_link_is_replaced_and_not_followed,
    a_file_that_cannot_be_written_stays_as_it_was,
    a_file_is_removed_and_its_folder_stays,
    a_walk_enters_every_folder_that_is_not_closed,
    a_walk_says_which_folders_are_a_repository,
];

fn a_file_is_read_whole(bench: &Bench) {
    bench.put("notes/a.md", "One\nTwo\n");
    bench.put("odd", [b'a', 0xff]);
    assert_eq!(bench.read("notes/a.md").unwrap(), "One\nTwo\n");
    assert_eq!(bench.kind("notes/a.md"), Some(FileKind::File));
    assert_eq!(bench.read("notes/b.md"), Err(ErrorKind::NotFound));
    assert_eq!(bench.read("notes"), Err(ErrorKind::IsADirectory));
    assert_eq!(bench.read("notes/a.md/b"), Err(ErrorKind::NotADirectory));
    // People are shown these words.
    let error = bench.gateway().read(&bench.at("odd")).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::InvalidData);
    assert_eq!(error.to_string(), "stream did not contain valid UTF-8");
}

fn a_file_that_is_not_text_is_read_as_bytes(bench: &Bench) {
    bench.put("odd", [b'a', 0xff]);
    let read =
        |path: &str| bench.gateway().read_bytes(&bench.at(path)).map_err(|error| error.kind());
    assert_eq!(read("odd").unwrap(), [b'a', 0xff]);
    assert_eq!(read("even"), Err(ErrorKind::NotFound));
    assert_eq!(read(""), Err(ErrorKind::IsADirectory));
}

fn a_folder_is_listed_by_what_is_directly_in_it(bench: &Bench) {
    bench.put("a/b/deep", "");
    bench.put("a/c", "");
    bench.put("ab", "");
    bench.put_folder("a/empty");
    bench.put_link("a/link", "nowhere");
    assert_eq!(
        bench.list("a").unwrap(),
        ["a/b", "a/c", "a/empty", "a/link"].map(|path| bench.at(path))
    );
    assert_eq!(bench.list("a/empty").unwrap(), [""; 0].map(PathBuf::from));
    assert_eq!(bench.kind("a/empty"), Some(FileKind::Folder));
    assert!(bench.gateway().is_folder(&bench.at("a")));
    assert!(!bench.gateway().is_folder(&bench.at("a/c")));
    assert_eq!(bench.list("a/none"), Err(ErrorKind::NotFound));
    assert_eq!(bench.list("a/c"), Err(ErrorKind::NotADirectory));
}

fn a_link_is_followed_wherever_it_leads(bench: &Bench) {
    bench.put("away/x.toml", "x");
    bench.put("home/y.toml", "y");
    bench.put_link("home/x.toml", bench.at("away/x.toml"));
    bench.put_link("home/away", "../away");
    bench.put_link("home/twice", "away");
    assert_eq!(bench.read("home/x.toml").unwrap(), "x");
    assert_eq!(bench.kind("home/x.toml"), Some(FileKind::File));
    assert_eq!(bench.resolve("home/x.toml").unwrap(), Path::new("away/x.toml"));
    assert_eq!(bench.read("home/twice/x.toml").unwrap(), "x");
    assert_eq!(bench.kind("home/twice"), Some(FileKind::Folder));
    assert_eq!(bench.resolve("home/twice/x.toml").unwrap(), Path::new("away/x.toml"));
    // What is listed has the path that was asked for.
    assert_eq!(bench.list("home/away").unwrap(), [bench.at("home/away/x.toml")]);
}

fn a_link_that_leads_nowhere_is_there_and_is_nothing(bench: &Bench) {
    bench.put_link("dead", "nowhere");
    bench.put_link("round", "about");
    bench.put_link("about", "round");
    for link in ["dead", "round"] {
        assert!(bench.is_there(link), "{link}");
        assert_eq!(bench.kind(link), None, "{link}");
        assert!(bench.resolve(link).is_err(), "{link}");
        assert!(bench.read(link).is_err(), "{link}");
    }
    assert_eq!(bench.read("dead"), Err(ErrorKind::NotFound));
    assert!(!bench.is_there("nowhere"));
    assert!(!bench.is_there("nowhere/x"));
}

fn a_path_with_dots_is_resolved_from_what_is_there(bench: &Bench) {
    bench.put("a/b/x", "");
    bench.put("far/off/y", "");
    bench.put_link("a/link", "../far/off");
    assert_eq!(bench.resolve("a/./b/../b/x").unwrap(), Path::new("a/b/x"));
    assert_eq!(bench.resolve("a/..").unwrap(), Path::new(""));
    // Up from where the link leads.
    assert_eq!(bench.resolve("a/link/..").unwrap(), Path::new("far"));
    assert_eq!(bench.resolve("a/none/.."), Err(ErrorKind::NotFound));
}

fn a_file_can_be_marked_as_a_program(bench: &Bench) {
    bench.put("run.sh", "");
    bench.put("notes.md", "");
    bench.make_executable("run.sh");
    bench.put_link("link", "run.sh");
    let runs = |path: &str| bench.gateway().is_executable(&bench.at(path));
    assert!(runs("run.sh"));
    assert!(runs("link"));
    assert!(!runs("notes.md"));
    assert!(!runs("none"));
}

fn what_may_not_be_read_is_refused(bench: &Bench) {
    bench.put("a.md", "A");
    bench.put("folder/b.md", "B");
    bench.set_readable("a.md", false);
    bench.set_readable("folder", false);
    assert_eq!(bench.read("a.md"), Err(ErrorKind::PermissionDenied));
    assert_eq!(bench.kind("a.md"), Some(FileKind::File));
    assert_eq!(bench.list("folder"), Err(ErrorKind::PermissionDenied));
    assert_eq!(bench.kind("folder"), Some(FileKind::Folder));
    assert_eq!(bench.read("folder/b.md"), Err(ErrorKind::PermissionDenied));
    assert!(!bench.is_there("folder/b.md"));
    assert_eq!(bench.replace("folder/b.md", "New"), Err(ErrorKind::PermissionDenied));
    assert_eq!(walked(bench, &[]), ["a.md", "folder/"]);
    bench.set_readable("a.md", true);
    bench.set_readable("folder", true);
    assert_eq!(bench.read("a.md").unwrap(), "A");
    assert_eq!(bench.read("folder/b.md").unwrap(), "B");
}

fn a_file_is_replaced_whole_with_the_folders_it_needs(bench: &Bench) {
    bench.put("a.md", "A long text");
    bench.replace("a.md", "Short").unwrap();
    assert_eq!(bench.read("a.md").unwrap(), "Short");
    bench.replace("new/folder/b.md", "B").unwrap();
    assert_eq!(bench.read("new/folder/b.md").unwrap(), "B");
    // Nothing else is left behind.
    assert_eq!(bench.list("").unwrap(), ["a.md", "new"].map(|path| bench.at(path)));
}

fn a_file_that_is_replaced_keeps_its_mark(bench: &Bench) {
    bench.put("run.sh", "old");
    bench.make_executable("run.sh");
    bench.replace("run.sh", "new").unwrap();
    bench.replace("other.sh", "new").unwrap();
    assert!(bench.gateway().is_executable(&bench.at("run.sh")));
    assert!(!bench.gateway().is_executable(&bench.at("other.sh")));
}

fn a_link_is_replaced_and_not_followed(bench: &Bench) {
    bench.put("target", "old");
    bench.put_link("link", "target");
    bench.replace("link", "new").unwrap();
    assert_eq!(bench.read("target").unwrap(), "old");
    assert_eq!(bench.read("link").unwrap(), "new");
    assert_eq!(bench.resolve("link").unwrap(), Path::new("link"));
    // A link in the path to it is followed.
    bench.put_folder("folder");
    bench.put_link("away", "folder");
    bench.replace("away/x", "x").unwrap();
    assert_eq!(bench.read("folder/x").unwrap(), "x");
}

fn a_file_that_cannot_be_written_stays_as_it_was(bench: &Bench) {
    bench.put("closed/a.md", "A");
    bench.put_folder("folder/in/the/way");
    bench.put_link("dead", "nowhere");
    bench.set_writable("closed", false);
    let denied = Err(ErrorKind::PermissionDenied);
    assert_eq!(bench.replace("closed/a.md", "New"), denied);
    assert_eq!(bench.replace("closed/b.md", "New"), denied);
    assert_eq!(bench.replace("closed/new/b.md", "New"), denied);
    assert_eq!(bench.remove("closed/a.md"), denied);
    assert_eq!(bench.replace("folder", "New"), Err(ErrorKind::IsADirectory));
    assert!(bench.replace("closed/a.md/b", "New").is_err());
    assert!(bench.replace("dead/b", "New").is_err());
    assert_eq!(bench.list("closed").unwrap(), [bench.at("closed/a.md")]);
    assert_eq!(bench.read("closed/a.md").unwrap(), "A");
    assert_eq!(bench.list("").unwrap().len(), 3);
    bench.set_writable("closed", true);
    bench.replace("closed/a.md", "New").unwrap();
    assert_eq!(bench.read("closed/a.md").unwrap(), "New");
}

fn a_file_is_removed_and_its_folder_stays(bench: &Bench) {
    bench.put("folder/a.md", "A");
    bench.put("b.md", "B");
    bench.put_link("link", "b.md");
    bench.remove("folder/a.md").unwrap();
    assert!(!bench.is_there("folder/a.md"));
    assert_eq!(bench.kind("folder"), Some(FileKind::Folder));
    bench.remove("link").unwrap();
    assert!(!bench.is_there("link"));
    assert_eq!(bench.read("b.md").unwrap(), "B");
    assert_eq!(bench.remove("folder/a.md"), Err(ErrorKind::NotFound));
    assert!(bench.remove("folder").is_err());
    assert_eq!(bench.kind("folder"), Some(FileKind::Folder));
}

/// What a walk of the bench finds when the folders with these names are closed, in
/// order. A folder has a "/" at its end.
fn walked(bench: &Bench, closed: &'static [&'static str]) -> Vec<String> {
    let is_closed = |folder: &Path, _| closed.iter().any(|name| folder.ends_with(name));
    let found = bench.gateway().walk(&bench.root, Box::new(is_closed));
    let mut shown: Vec<String> = found
        .iter()
        .map(|entry| {
            let path = entry.path.strip_prefix(&bench.root).unwrap().display();
            format!("{path}{}", if entry.is_folder { "/" } else { "" })
        })
        .collect();
    shown.sort();
    shown
}

fn a_walk_enters_every_folder_that_is_not_closed(bench: &Bench) {
    bench.put("a.md", "");
    bench.put(".hidden/b.md", "");
    bench.put("open/deep/c.md", "");
    bench.put("open/shut/d.md", "");
    bench.put("shut/deep/e.md", "");
    // A link is found, and is neither a folder nor followed.
    bench.put_link("open/link", "deep");
    assert_eq!(
        walked(bench, &["shut"]),
        [
            ".hidden/",
            ".hidden/b.md",
            "a.md",
            "open/",
            "open/deep/",
            "open/deep/c.md",
            "open/link",
            "open/shut/",
            "shut/",
        ]
    );
    let nowhere = bench.gateway().walk(&bench.at("nowhere"), Box::new(|_, _| false));
    assert!(nowhere.is_empty());
}

fn a_walk_says_which_folders_are_a_repository(bench: &Bench) {
    // The root is entered whatever it is.
    bench.put(".git/HEAD", "");
    bench.put("module/.git", "gitdir: elsewhere");
    bench.put("module/a.md", "");
    bench.put("clone/.git/HEAD", "");
    bench.put("clone/b.md", "");
    bench.put("own/c.md", "");
    let closed = |folder: &Path, is_repository| is_repository || folder.ends_with(".git");
    let found: BTreeSet<PathBuf> = bench
        .gateway()
        .walk(&bench.root, Box::new(closed))
        .into_iter()
        .map(|entry| entry.path)
        .collect();
    let expected = [".git", "clone", "module", "own", "own/c.md"];
    assert_eq!(found, expected.map(|path| bench.at(path)).into());
}

#[test]
fn one_file_of_several_can_be_closed_to_writing_in_memory() {
    let files = MemoryFiles::new([("/a/x", "x"), ("/a/y", "y")]);
    files.set_writable("/a/y", false);
    files.set_writable("/a/z", false);
    let write = |path: &str| files.replace(Path::new(path), "new").map_err(|e| e.kind());
    assert_eq!(write("/a/x"), Ok(()));
    assert_eq!(write("/a/y"), Err(ErrorKind::PermissionDenied));
    assert_eq!(write("/a/z"), Err(ErrorKind::PermissionDenied));
    assert_eq!(files.remove(Path::new("/a/y")).unwrap_err().kind(), ErrorKind::PermissionDenied);
    assert_eq!(files.read(Path::new("/a/y")).unwrap(), "y");
}

#[test]
fn what_a_person_puts_in_memory_takes_the_place_of_what_is_there() {
    let files = MemoryFiles::new([("/a", "a file"), ("/b/c", "c")]);
    files.put_link("/dead", "nowhere");
    files.put("/a/b", "in a folder now");
    files.put("/b", "a file now");
    files.put("/dead/x", "x");
    let read = |path: &str| files.read(Path::new(path)).map_err(|e| e.kind());
    assert_eq!(read("/a/b").unwrap(), "in a folder now");
    assert_eq!(read("/b").unwrap(), "a file now");
    assert_eq!(read("/dead/x").unwrap(), "x");
    // A path that does not start at the root is taken from there.
    assert_eq!(read("a/b").unwrap(), "in a folder now");
}

#[test]
#[ignore = "integration: the file system"]
fn a_file_on_disk_keeps_all_its_permissions() {
    use std::os::unix::fs::PermissionsExt;
    let bench = Bench::on_disk();
    bench.put("a.md", "A");
    bench.set_mode("a.md", 0o640);
    bench.replace("a.md", "New").unwrap();
    let mode = fs::metadata(bench.at("a.md")).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o640);
}

#[test]
#[ignore = "integration: the file system"]
fn what_a_write_that_stopped_left_behind_is_not_in_the_way() {
    let bench = Bench::on_disk();
    bench.put("a.md", "A");
    bench.put("a.md.writing", "Half");
    bench.replace("a.md", "New").unwrap();
    assert_eq!(bench.read("a.md").unwrap(), "New");
    assert_eq!(bench.list("").unwrap(), [bench.at("a.md")]);
}

#[test]
#[ignore = "integration: the file system"]
fn a_walk_on_disk_leaves_out_what_the_folder_itself_ignores() {
    let bench = Bench::on_disk();
    bench.put("around/.gitignore", "kept\n");
    bench.put("around/code/.gitignore", "scratch\n");
    bench.put("around/code/.ignore", "kept\n");
    bench.put("around/code/kept/a.md", "");
    bench.put("around/code/scratch/b.md", "");
    let root = bench.at("around/code");
    let mut found: Vec<PathBuf> = DiskFiles
        .walk(&root, Box::new(|_, _| false))
        .into_iter()
        .map(|entry| entry.path.strip_prefix(&root).unwrap().to_owned())
        .collect();
    found.sort();
    assert_eq!(found, [".gitignore", ".ignore", "kept", "kept/a.md"].map(PathBuf::from));
}

#[test]
#[ignore = "integration: the file system"]
fn the_fixtures_in_memory_are_those_on_disk() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let on_disk: BTreeSet<PathBuf> = DiskFiles
        .walk(&root, Box::new(|_, _| false))
        .into_iter()
        .filter(|entry| !entry.is_folder)
        .map(|entry| entry.path)
        .collect();
    let in_memory: BTreeSet<PathBuf> =
        common::FIXTURES.iter().map(|(path, _)| root.join(path)).collect();
    assert_eq!(in_memory, on_disk);
}
