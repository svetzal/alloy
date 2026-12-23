//! The files of a commit, from what git printed about them.
use std::{
    collections::BTreeMap,
    path::{Component, PathBuf},
};

/// What a file is, apart from what it holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Sort {
    Plain,
    Program,
    Link,
}

impl Sort {
    /// What git means by the mode of a file.
    fn of(mode: &str) -> Self {
        match mode {
            "100755" => Self::Program,
            "120000" => Self::Link,
            _ => Self::Plain,
        }
    }
}

/// The files of a commit under a folder, by their path from it.
pub(super) type Files = BTreeMap<PathBuf, (Sort, Vec<u8>)>;

/// A file that a commit has.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Entry {
    path: PathBuf,
    sort: Sort,
    blob: String,
}

/// The one line that git printed, without its end. `None` when it is not text.
pub(super) fn line(printed: Vec<u8>) -> Option<String> {
    let mut text = String::from_utf8(printed).ok()?;
    text.truncate(text.trim_end_matches(['\n', '\r']).len());
    Some(text)
}

/// The files that `ls-tree -r -z` listed. Another repository inside this one is
/// not a part of it, and is left out. `None` when a path leads out of the folder,
/// or the listing cannot be read.
pub(super) fn committed(listing: &[u8]) -> Option<Vec<Entry>> {
    let mut entries = vec![];
    for line in listing.split(|byte| *byte == 0).filter(|line| !line.is_empty()) {
        // "<mode> <type> <hash>\t<path>"
        let (about, path) = std::str::from_utf8(line).ok()?.split_once('\t')?;
        let mut fields = about.split(' ');
        let (mode, kind, blob) = (fields.next()?, fields.next()?, fields.next()?);
        let path = PathBuf::from(path);
        if !path.components().all(|part| matches!(part, Component::Normal(_))) {
            return None;
        }
        if kind == "blob" {
            entries.push(Entry {
                path,
                sort: Sort::of(mode),
                blob: blob.to_owned(),
            });
        }
    }
    Some(entries)
}

/// What to give `cat-file --batch`, to be told what these files hold.
pub(super) fn wanted(entries: &[Entry]) -> String {
    entries.iter().map(|entry| format!("{}\n", entry.blob)).collect()
}

/// These files with what they hold, which `cat-file --batch` printed in the same
/// order. `None` when it did not print all of them.
pub(super) fn contents(entries: Vec<Entry>, printed: &[u8]) -> Option<Files> {
    let mut rest = printed;
    let mut files = Files::new();
    for Entry { path, sort, .. } in entries {
        // "<hash> blob <size>\n<content>\n"
        let end = rest.iter().position(|byte| *byte == b'\n')?;
        let size: usize =
            std::str::from_utf8(&rest[..end]).ok()?.rsplit(' ').next()?.parse().ok()?;
        let content = rest.get(end + 1..end + 1 + size)?;
        files.insert(path, (sort, content.to_vec()));
        rest = rest.get(end + 2 + size..)?;
    }
    Some(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(path: &str, sort: Sort, blob: &str) -> Entry {
        Entry {
            path: path.into(),
            sort,
            blob: blob.into(),
        }
    }

    #[test]
    fn only_the_end_of_a_line_is_taken_off() {
        assert_eq!(line(b"/work/rates \n".to_vec()).unwrap(), "/work/rates ");
        assert_eq!(line(b"C:/rates\r\n".to_vec()).unwrap(), "C:/rates");
        assert_eq!(line(b"".to_vec()).unwrap(), "");
        assert_eq!(line(b"caf\xff\n".to_vec()), None);
    }

    #[test]
    fn a_commit_has_files_programs_and_links_and_no_other_repository() {
        let listing = b"100644 blob 1111\tintents/a b.toml\x00100755 blob 2222\tchecks/run.sh\x00120000 blob 3333\tdocs\x00160000 commit 4444\ttools\0";
        let expected = [
            entry("intents/a b.toml", Sort::Plain, "1111"),
            entry("checks/run.sh", Sort::Program, "2222"),
            entry("docs", Sort::Link, "3333"),
        ];
        assert_eq!(committed(listing).unwrap(), expected);
        assert_eq!(wanted(&expected), "1111\n2222\n3333\n");
        assert_eq!(committed(b""), Some(vec![]));
    }

    #[test]
    fn a_listing_with_a_path_out_of_the_folder_is_refused_whole() {
        for path in ["../a", "a/../../b", "/etc/a", ".."] {
            let listing = format!("100644 blob 1111\tgood\0100644 blob 2222\t{path}\0");
            assert_eq!(committed(listing.as_bytes()), None, "{path}");
        }
        // One that cannot be read is not left out in silence.
        for listing in [
            &b"not a line\0"[..],
            b"100644 blob\ta\0",
            b"100644 blob 1\tcaf\xff\0",
        ] {
            assert_eq!(committed(listing), None);
        }
    }

    #[test]
    fn each_file_has_as_many_bytes_as_git_says() {
        let entries = || {
            vec![
                entry("a", Sort::Plain, "1111"),
                entry("empty", Sort::Program, "2222"),
                entry("link", Sort::Link, "3333"),
            ]
        };
        // The content can look like a header, and need not be text.
        let printed = b"1111 blob 9\n1 blob 2\n\n2222 blob 0\n\n3333 blob 2\n\xff\n\n";
        let expected = Files::from([
            ("a".into(), (Sort::Plain, b"1 blob 2\n".to_vec())),
            ("empty".into(), (Sort::Program, vec![])),
            ("link".into(), (Sort::Link, b"\xff\n".to_vec())),
        ]);
        assert_eq!(contents(entries(), printed), Some(expected));
        assert_eq!(contents(vec![], b""), Some(Files::new()));
        for cut_short in [
            &b""[..],
            b"1111 missing\n",
            b"1111 blob 9\n1 blob",
            b"1111 blob 9\n1 blob 2\n\n",
        ] {
            assert_eq!(contents(entries(), cut_short), None);
        }
    }
}
