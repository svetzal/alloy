//! Who is deciding.
use crate::computer::Computer;
use anyhow::{Result, anyhow};
use std::path::Path;

/// The name a decision about a codebase is recorded with: the one git records
/// for commits there, or the user's.
pub(crate) fn author(root: &Path, computer: &dyn Computer) -> Result<String> {
    let written = |name: String| Some(name.trim().to_owned()).filter(|name| !name.is_empty());
    computer
        .name_in_git(root)
        .and_then(written)
        .or_else(|| computer.user_name().and_then(written))
        .ok_or_else(|| {
            anyhow!(
                "a decision is recorded with a name. Set yours with: git config --global user.name \"Your Name\""
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::computer::MemoryComputer;

    const ROOT: &str = "/work/rates";

    #[test]
    fn a_person_goes_by_the_name_in_git_and_else_by_that_of_the_user() {
        let computer = MemoryComputer::default();
        computer.start_checkout(ROOT);
        let author = || author(Path::new(ROOT), &computer).map_err(|error| error.to_string());
        assert_eq!(
            author().unwrap_err(),
            "a decision is recorded with a name. Set yours with: git config --global user.name \"Your Name\""
        );
        computer.set_user(" ", "/home/robin");
        assert!(author().is_err());
        computer.set_user("robin", "/home/robin");
        assert_eq!(author().unwrap(), "robin");
        computer.set_name_in_git(ROOT, "  ");
        assert_eq!(author().unwrap(), "robin");
        computer.set_name_in_git(ROOT, " Robin Example ");
        assert_eq!(author().unwrap(), "Robin Example");
    }
}
