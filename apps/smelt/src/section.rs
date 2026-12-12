//! Finding and changing smelt's own section of a Markdown file. Everything
//! outside the section stays as it was, byte for byte.
//!
//! The section starts and ends with an HTML comment on a line of its own. A
//! line that is shown in a block of code is not a marker.
use std::ops::Range;

const START: &str = "smelt:start";
const END: &str = "smelt:end";

/// The section's first line, with a note for whoever opens the file.
pub fn start(note: &str) -> String {
    format!("<!-- {START} {note} -->")
}

/// The section's last line.
pub fn end() -> String {
    format!("<!-- {END} -->")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Start,
    End,
}

/// A line that starts with one of smelt's comments.
#[derive(Debug)]
struct Marker {
    kind: Kind,
    /// Counted from 1.
    line: usize,
    bytes: Range<usize>,
    /// True when the comment ends on the line and nothing follows it.
    alone: bool,
}

/// What a file has that matters here.
#[derive(Debug, Default)]
struct Scan {
    markers: Vec<Marker>,
    /// The line where a block of code starts that the file never ends.
    open_code: Option<usize>,
}

/// The line without its indent, or `None` when it is indented so far that it is
/// code.
fn unindented(line: &str) -> Option<&str> {
    let rest = line.trim_start_matches(' ');
    (line.len() - rest.len() <= 3).then_some(rest)
}

/// The character and the length of the fence a line starts with.
fn fence(line: &str) -> Option<(char, usize)> {
    let first = line.chars().next().filter(|first| ['`', '~'].contains(first))?;
    let length = line.len() - line.trim_start_matches(first).len();
    (length >= 3).then_some((first, length))
}

fn marker(line: &str) -> Option<(Kind, bool)> {
    let comment = line.strip_prefix("<!--")?.trim_start();
    let (kind, rest) = comment
        .strip_prefix(START)
        .map(|rest| (Kind::Start, rest))
        .or_else(|| comment.strip_prefix(END).map(|rest| (Kind::End, rest)))?;
    if !(rest.is_empty() || rest.starts_with(char::is_whitespace) || rest.starts_with("-->")) {
        return None;
    }
    let alone = rest.split_once("-->").is_some_and(|(_, after)| after.trim().is_empty());
    Some((kind, alone))
}

fn scan(text: &str) -> Scan {
    let mut scan = Scan::default();
    let mut code: Option<(char, usize, usize)> = None;
    let mut at = 0;
    for (index, whole) in text.split_inclusive('\n').enumerate() {
        let line = whole.trim_end_matches(['\n', '\r']);
        let bytes = at..at + line.len();
        at += whole.len();
        let Some(inner) = unindented(line) else {
            continue;
        };
        let found = fence(inner);
        if let Some((with, length, _)) = code {
            // A block ends with the same fence, as long or longer, alone.
            let ends = found.is_some_and(|(character, long)| {
                character == with && long >= length && inner[long..].trim().is_empty()
            });
            if ends {
                code = None;
            }
        } else if let Some((with, length)) = found
            && !(with == '`' && inner[length..].contains('`'))
        {
            code = Some((with, length, index + 1));
        } else if let Some((kind, alone)) = marker(inner) {
            scan.markers.push(Marker {
                kind,
                line: index + 1,
                bytes,
                alone,
            });
        }
    }
    scan.open_code = code.map(|(.., line)| line);
    scan
}

/// The section's place, from the start of its first line to the end of its
/// last, without the line ending. Fails with every problem, one to a line.
fn find(markers: &[Marker]) -> Result<Option<Range<usize>>, String> {
    let mut problems = vec![];
    let mut open: Option<&Marker> = None;
    let mut first: Option<(usize, Range<usize>)> = None;
    for marker in markers {
        let line = marker.line;
        if !marker.alone {
            problems.push(format!("line {line}: the marker is not alone on its line"));
        }
        match (marker.kind, open, &first) {
            (Kind::Start, Some(outer), _) => problems.push(format!(
                "line {line}: a section starts inside the one that starts on line {}",
                outer.line
            )),
            (Kind::Start, None, earlier) => {
                if let Some((earlier, _)) = earlier {
                    problems.push(format!(
                        "line {line}: another section starts, after the one on line {earlier}"
                    ));
                }
                open = Some(marker);
            }
            (Kind::End, Some(start), _) => {
                first.get_or_insert((start.line, start.bytes.start..marker.bytes.end));
                open = None;
            }
            (Kind::End, None, _) => {
                problems.push(format!("line {line}: a section ends that never started"));
            }
        }
    }
    if let Some(start) = open {
        problems.push(format!("line {}: a section starts that never ends", start.line));
    }
    if problems.is_empty() {
        Ok(first.map(|(_, place)| place))
    } else {
        Err(format!(
            "its smelt markers do not make one section:\n  {}\nCorrect those lines, or delete them and everything smelt wrote between them. Then run it again, and smelt adds a new section at the end",
            problems.join("\n  ")
        ))
    }
}

/// The line ending a text uses, from its first line.
fn line_ending(text: &str) -> &'static str {
    match text.find('\n') {
        Some(at) if text[..at].ends_with('\r') => "\r\n",
        _ => "\n",
    }
}

/// `new`, which has plain line endings, with those of the text it replaces.
pub fn with_endings_of(old: Option<&str>, new: &str) -> String {
    match old.map(line_ending) {
        Some("\r\n") => new.replace('\n', "\r\n"),
        _ => new.to_owned(),
    }
}

/// The file with the section in it, or without one when there is nothing to
/// say. `section` has plain line endings and no line ending at its end.
///
/// Returns `None` for no file, which is also what is left of a file that had
/// nothing but the section. Fails, and says why, when the file does not say
/// for certain where the section is or can go.
pub fn put(file: Option<&str>, section: Option<&str>) -> Result<Option<String>, String> {
    let text = file.unwrap_or_default();
    let found = scan(text);
    let place = find(&found.markers)?;
    let ending = line_ending(text);
    let section = section.map(|section| with_endings_of(file, section));
    Ok(match (place, section) {
        (Some(place), Some(section)) => {
            Some(format!("{}{section}{}", &text[..place.start], &text[place.end..]))
        }
        (Some(place), None) => {
            let before = &text[..place.start];
            let after = &text[place.end..];
            let after = after.strip_prefix(ending).unwrap_or(after);
            // The blank line that set the section apart goes with it.
            let blank = format!("{ending}{ending}");
            let left = if before.ends_with(&blank) {
                format!("{}{after}", &before[..before.len() - ending.len()])
            } else if before.is_empty() {
                after.strip_prefix(ending).unwrap_or(after).to_owned()
            } else {
                format!("{before}{after}")
            };
            Some(left).filter(|left| !left.is_empty())
        }
        (None, Some(section)) => {
            if let Some(line) = found.open_code {
                return Err(format!(
                    "the block of code that starts on line {line} never ends, so a section after it would be part of the code. End the block, and run it again"
                ));
            }
            let mut text = text.to_owned();
            if !text.is_empty() {
                if !text.ends_with('\n') {
                    text.push_str(ending);
                }
                if !text.ends_with(&format!("{ending}{ending}")) {
                    text.push_str(ending);
                }
            }
            Some(format!("{text}{section}{ending}"))
        }
        (None, None) => file.map(str::to_owned),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const NEW: &str = "<!-- smelt:start note -->\nNew\n<!-- smelt:end -->";

    fn put_new(file: &str) -> String {
        put(Some(file), Some(NEW)).unwrap().unwrap()
    }

    fn problems(file: &str) -> Vec<String> {
        let message = put(Some(file), Some(NEW)).unwrap_err();
        message
            .lines()
            .filter_map(|line| line.strip_prefix("  "))
            .map(str::to_owned)
            .collect()
    }

    #[test]
    fn a_section_is_added_at_the_end_after_one_blank_line() {
        for (file, kept) in [
            ("", ""),
            ("Text", "Text\n\n"),
            ("Text\n", "Text\n\n"),
            ("Text\n\n", "Text\n\n"),
        ] {
            assert_eq!(put_new(file), format!("{kept}{NEW}\n"), "{file:?}");
        }
        assert_eq!(put(None, Some(NEW)), Ok(Some(format!("{NEW}\n"))));
    }

    #[test]
    fn only_the_section_is_replaced() {
        let around =
            |section: &str| format!("\u{feff}# Title  \n\n{section}\n\tAfter\r\n\n\nno end");
        let old = "<!--smelt:start-->\nOld\n<!--  smelt:end -->";
        assert_eq!(put_new(&around(old)), around(NEW));
        assert_eq!(put_new(&around(NEW)), around(NEW));
    }

    #[test]
    fn taking_a_section_out_gives_back_the_file_it_was_added_to() {
        for file in ["Text\n", "Text\r\nMore\r\n", "# A\n\nB\n"] {
            assert_eq!(put(Some(&put_new(file)), None), Ok(Some(file.to_owned())), "{file:?}");
        }
        let middle = format!("Before\n\n{NEW}\n\nAfter\n");
        assert_eq!(put(Some(&middle), None), Ok(Some("Before\n\nAfter\n".into())));
        let top = format!("{NEW}\n\nAfter\n");
        assert_eq!(put(Some(&top), None), Ok(Some("After\n".into())));
    }

    #[test]
    fn a_file_with_nothing_but_the_section_goes_with_it() {
        assert_eq!(put(Some(&format!("{NEW}\n")), None), Ok(None));
        assert_eq!(put(None, None), Ok(None));
        assert_eq!(put(Some(""), None), Ok(Some(String::new())));
    }

    #[test]
    fn a_section_takes_the_line_endings_of_its_file() {
        let windows = NEW.replace('\n', "\r\n");
        assert_eq!(put_new("Text\r\n"), format!("Text\r\n\r\n{windows}\r\n"));
        let old = "Text\r\n\r\n<!-- smelt:start -->\r\nOld\r\n<!-- smelt:end -->\r\nAfter\r\n";
        assert_eq!(put_new(old), format!("Text\r\n\r\n{windows}\r\nAfter\r\n"));
    }

    #[test]
    fn markers_that_do_not_make_one_section_are_refused_by_line() {
        const START: &str = "<!-- smelt:start -->\n";
        const END: &str = "<!-- smelt:end -->\n";
        for (file, said) in [
            (format!("A\n{START}B\n"), &["line 2: a section starts that never ends"][..]),
            (format!("A\n{END}"), &["line 2: a section ends that never started"]),
            (
                format!("{START}{START}{END}"),
                &["line 2: a section starts inside the one that starts on line 1"],
            ),
            (
                format!("{START}{END}A\n{START}{END}"),
                &["line 4: another section starts, after the one on line 1"],
            ),
            (
                format!("{START}<!-- smelt:end --> mine\n"),
                &["line 2: the marker is not alone on its line"],
            ),
            (
                format!("<!-- smelt:start\nnote -->\n{END}"),
                &["line 1: the marker is not alone on its line"],
            ),
            (
                format!("{END}{START}"),
                &[
                    "line 1: a section ends that never started",
                    "line 2: a section starts that never ends",
                ],
            ),
        ] {
            assert_eq!(problems(&file), said, "{file}");
        }
    }

    #[test]
    fn what_only_looks_like_a_marker_is_text() {
        for file in [
            "```markdown\n<!-- smelt:start -->\n```\n",
            "~~~\n```\n<!-- smelt:start -->\n~~~\n",
            "````\n```\n<!-- smelt:end -->\n````\n",
            "    <!-- smelt:start -->\n",
            "\t<!-- smelt:start -->\n",
            "It starts with `<!-- smelt:start -->`.\n",
            "<!-- smelt:started -->\n",
            "``` not a fence ``` \n",
        ] {
            assert_eq!(put_new(file), format!("{file}\n{NEW}\n"), "{file}");
        }
    }

    #[test]
    fn a_section_is_not_added_inside_code_that_never_ends() {
        let message = put(Some("A\n```\ncode\n"), Some(NEW)).unwrap_err();
        assert!(message.starts_with("the block of code that starts on line 2 never ends"));
    }
}
