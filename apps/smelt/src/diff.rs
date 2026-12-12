//! What would change in a file, line by line, for a person to judge.

/// The lines taken out (`-`) and put in (`+`), in groups that each say where
/// they are. Empty when the lines are the same.
pub fn lines(before: &str, after: &str) -> Vec<String> {
    let (old, new): (Vec<&str>, Vec<&str>) = (before.lines().collect(), after.lines().collect());
    // Most of a file is the same, and only what is between has to be compared.
    let shorter = old.len().min(new.len());
    let start = (0..shorter).take_while(|at| old[*at] == new[*at]).count();
    let end = (1..=shorter - start)
        .take_while(|back| old[old.len() - back] == new[new.len() - back])
        .count();
    let (old, new) = (&old[start..old.len() - end], &new[start..new.len() - end]);
    // How many lines the rest of both have in common, from each pair of places.
    let mut common = vec![vec![0_usize; new.len() + 1]; old.len() + 1];
    for (i, line) in old.iter().enumerate().rev() {
        for (j, other) in new.iter().enumerate().rev() {
            common[i][j] = if line == other {
                common[i + 1][j + 1] + 1
            } else {
                common[i + 1][j].max(common[i][j + 1])
            };
        }
    }
    let mut out = vec![];
    let (mut i, mut j) = (0, 0);
    let mut in_group = false;
    while i < old.len() || j < new.len() {
        if i < old.len() && j < new.len() && old[i] == new[j] {
            (i, j, in_group) = (i + 1, j + 1, false);
            continue;
        }
        if !in_group {
            out.push(format!("line {}:", start + j + 1));
            in_group = true;
        }
        if j == new.len() || (i < old.len() && common[i + 1][j] >= common[i][j + 1]) {
            out.push(format!("- {}", old[i]).trim_end().to_owned());
            i += 1;
        } else {
            out.push(format!("+ {}", new[j]).trim_end().to_owned());
            j += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_lines_that_differ_are_shown_with_where_they_are() {
        assert_eq!(
            lines("a\nb\nc\nd\ne\n", "a\nB\nc\nd\ne\n\nf\n"),
            ["line 2:", "- b", "+ B", "line 6:", "+", "+ f"]
        );
        assert_eq!(lines("a\nb\n", "b\n"), ["line 1:", "- a"]);
        assert_eq!(lines("", "a\n"), ["line 1:", "+ a"]);
        assert!(lines("a\n", "a\n").is_empty());
    }
}
