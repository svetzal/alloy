//! The text of a file of the catalogue, changed only where it has to say
//! something else.
//!
//! People write these files, so everything they chose stays: comments, the
//! order of the keys, the quotes and the layout. A new file is an empty text
//! that is made to say what it should, so there is one way to write a field.
use crate::{
    claim_files::{CASE_OF, ClaimFile, Reworded},
    projection::{CLAIM, Reason, SPECIALIZES, THREAT_CASE_OF},
};
use std::collections::BTreeSet;
use toml_edit::{Array, ArrayOfTables, DocumentMut, Item, Table, TableLike, Value};

/// The order of the fields in the files of a catalogue: those of a claim file,
/// then those of a record. A field that a file does not have yet is put after
/// the one that comes before it here.
const ORDER: [&str; 21] = [
    "kind",
    "text",
    CASE_OF,
    REWORDED,
    "id",
    "title",
    "category",
    "tags",
    "relations",
    "status",
    "confidence",
    "capability",
    "threat",
    THREAT_CASE_OF,
    "expectation",
    "strategy",
    "evidence",
    "tradeoff",
    "scope",
    "sources",
    "examples",
];

const REWORDED: &str = "reworded";

/// The relations that can be edited. Any other relation stays as it is.
pub(crate) const EDITED_RELATIONS: [&str; 3] = [SPECIALIZES, "supersedes", "related-to"];

/// What a record says in the fields that can be edited.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Content {
    /// The fields that hold one text, or the name of a claim file in its
    /// place, by name. A field that is not here is not in the record.
    pub texts: Vec<(&'static str, Reason)>,
    /// The keys of the broader threats of the intent's own threat.
    pub threat_case_of: BTreeSet<String>,
    pub confidence: Option<f64>,
    /// The type and the target of each relation in [`EDITED_RELATIONS`].
    pub relations: BTreeSet<(String, String)>,
    /// In the order they stand in the file.
    pub evidence: Vec<Entry>,
}

impl Content {
    fn said(&self, field: &str) -> Option<&Reason> {
        self.texts.iter().find(|(name, _)| *name == field).map(|(_, said)| said)
    }
}

/// One piece of evidence.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Entry {
    /// Its number, from 1. An entry of the file keeps the number it has there.
    /// A new one has a higher number than any of them.
    pub number: usize,
    pub kind: Option<String>,
    pub description: Option<String>,
    pub required: Option<bool>,
}

/// The fields that hold one text.
pub(crate) const TEXTS: [&str; 9] = [
    "id",
    "title",
    "category",
    "status",
    "capability",
    "threat",
    "expectation",
    "strategy",
    "tradeoff",
];

/// The text of a record that says `before`, made to say `after`. Fails, with
/// the reason as the end of a sentence, when the text cannot be changed
/// without changing the rest of it.
pub(crate) fn edited(text: &str, before: &Content, after: &Content) -> Result<String, String> {
    changed(text, |record, windows| {
        for field in TEXTS {
            if before.said(field) != after.said(field) {
                set_field(record, field, after.said(field), windows)?;
            }
        }
        if before.threat_case_of != after.threat_case_of {
            set_names(record, THREAT_CASE_OF, &after.threat_case_of)?;
        }
        if before.confidence != after.confidence {
            match after.confidence {
                Some(number) => {
                    let is_new = !record.contains_key("confidence");
                    set_value(record, "confidence", Value::from(number));
                    if is_new {
                        put_in_place(record, "confidence");
                    }
                }
                None => {
                    record.remove("confidence");
                }
            }
        }
        if before.relations != after.relations {
            set_relations(record, &after.relations)?;
        }
        if before.evidence != after.evidence {
            set_evidence(record, &before.evidence, &after.evidence, windows)?;
        }
        Ok(())
    })
}

/// The text of a claim file that says `before`, made to say `after`, in the
/// same way.
pub(crate) fn edited_claim(
    text: &str,
    before: &ClaimFile,
    after: &ClaimFile,
) -> Result<String, String> {
    changed(text, |file, windows| {
        for (field, old, new) in [
            ("kind", &before.kind, &after.kind),
            ("text", &before.text, &after.text),
        ] {
            if old != new {
                set_field(file, field, new.clone().map(Reason::Own).as_ref(), windows)?;
            }
        }
        let names = |claim: &ClaimFile| claim.case_of.iter().cloned().collect::<BTreeSet<_>>();
        if names(before) != names(after) {
            set_names(file, CASE_OF, &names(after))?;
        }
        if before.reworded != after.reworded {
            set_reworded(file, &before.reworded, &after.reworded, windows)?;
        }
        Ok(())
    })
}

/// A text after a change to its fields, with its line ends and the layout of
/// everything else as they were. The change is told whether every line ends as on
/// Windows. The fields it is given end each line with `\n` all the same.
fn changed(
    text: &str,
    change: impl FnOnce(&mut Table, bool) -> Result<(), String>,
) -> Result<String, String> {
    // Line ends are put back as they were, when all of them are the same.
    let breaks = text.matches('\n').count();
    let returns = text.matches("\r\n").count();
    let windows = returns > 0 && returns == breaks;
    let work = if windows {
        text.replace("\r\n", "\n")
    } else {
        text.to_owned()
    };
    let mut document: DocumentMut = work.parse().map_err(|_| "it is not valid TOML".to_owned())?;
    let as_read = document.to_string();
    let no_last_break = as_read.strip_suffix('\n') == Some(work.as_str());
    if as_read != work && !no_last_break {
        return Err("its layout cannot be kept".into());
    }

    change(document.as_table_mut(), windows)?;

    let mut out = document.to_string();
    if no_last_break && out.ends_with('\n') {
        out.pop();
    }
    Ok(if windows {
        out.replace('\n', "\r\n")
    } else {
        out
    })
}

// --- One value --------------------------------------------------------------

fn parsed(written: &str) -> Result<Value, String> {
    written.parse().map_err(|_| "the new text cannot be written in it".to_owned())
}

fn escaped(text: &str, over_lines: bool) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' if !over_lines => out.push_str("\\n"),
            '\t' if !over_lines => out.push_str("\\t"),
            '\n' | '\t' => out.push(c),
            '\r' => out.push_str("\\r"),
            c if c.is_control() => out.push_str(&format!("\\u{:04X}", u32::from(c))),
            c => out.push(c),
        }
    }
    out
}

/// A text as TOML, in the quotes of `like` when they can hold it.
fn quoted(text: &str, like: &str) -> String {
    let plain = |c: char| !c.is_control() || c == '\t';
    let over_lines = |quotes: &str, body: &str| {
        // TOML leaves out a line break that follows the opening quotes.
        let break_first = like.get(quotes.len()..).is_some_and(|rest| rest.starts_with('\n'))
            || body.starts_with('\n');
        let first = if break_first { "\n" } else { "" };
        format!("{quotes}{first}{body}{quotes}")
    };
    if like.starts_with("'''")
        && text.chars().all(|c| plain(c) || c == '\n')
        && !text.contains("'''")
        && !text.ends_with('\'')
    {
        over_lines("'''", text)
    } else if like.starts_with("\"\"\"") || (like.starts_with("'''") && text.contains('\n')) {
        // A quote needs an escape only where three of them would meet.
        let body = escaped(text, true).replace("\\\"", "\"").replace("\"\"\"", "\"\"\\\"");
        let body = match body.strip_suffix('"') {
            Some(rest) if !rest.ends_with('\\') => format!("{rest}\\\""),
            _ => body,
        };
        over_lines("\"\"\"", &body)
    } else if like.starts_with('\'')
        && !like.starts_with("'''")
        && text.chars().all(plain)
        && !text.contains('\'')
    {
        format!("'{text}'")
    } else {
        format!("\"{}\"", escaped(text, false))
    }
}

/// Put a value in the place of another, with the space and the comment around
/// it as they are.
fn replace(old: &mut Value, mut new: Value) {
    *new.decor_mut() = old.decor().clone();
    *old = new;
}

/// Make a field say a text, or go away. `windows` says that a line break in the
/// quotes will be `\r\n` in the file.
fn set_text(
    fields: &mut dyn TableLike,
    field: &'static str,
    text: Option<&str>,
    windows: bool,
) -> Result<(), String> {
    let Some(text) = text else {
        fields.remove(field);
        return Ok(());
    };
    let like = match fields.get(field).and_then(Item::as_value) {
        Some(Value::String(old)) => old.display_repr().into_owned(),
        _ => String::new(),
    };
    let over_lines = like.starts_with("\"\"\"") || like.starts_with("'''");
    let written = if windows && over_lines {
        if text.replace("\r\n", "").contains('\n') {
            // In these quotes it would be another line break than the text has.
            quoted(text, "")
        } else {
            quoted(&text.replace("\r\n", "\n"), &like)
        }
    } else {
        quoted(text, &like)
    };
    set_value(fields, field, parsed(&written)?);
    Ok(())
}

/// Make a field say a text, name a claim file, or go away.
fn set_field(
    fields: &mut Table,
    field: &'static str,
    said: Option<&Reason>,
    windows: bool,
) -> Result<(), String> {
    let is_new = !fields.contains_key(field);
    match said {
        Some(Reason::Shared(key)) => {
            let named = parsed(&format!("{{ {CLAIM} = {} }}", quoted(key, "")))?;
            set_value(fields, field, named);
        }
        Some(Reason::Own(text)) => set_text(fields, field, Some(text), windows)?,
        None => set_text(fields, field, None, windows)?,
    }
    if is_new && said.is_some() {
        put_in_place(fields, field);
    }
    Ok(())
}

fn set_value(fields: &mut dyn TableLike, field: &'static str, value: Value) {
    match fields.get_mut(field).and_then(Item::as_value_mut) {
        Some(old) => replace(old, value),
        None => {
            fields.insert(field, Item::Value(value));
        }
    }
}

/// Move a field that was just added to its usual place in a record.
fn put_in_place(record: &mut Table, field: &str) {
    let mut names: Vec<String> = record
        .iter()
        .map(|(name, _)| name.to_owned())
        .filter(|name| name != field)
        .collect();
    let own = ORDER.iter().position(|known| *known == field).unwrap_or(ORDER.len());
    let place = ORDER[..own]
        .iter()
        .rev()
        .find_map(|earlier| names.iter().position(|name| name == earlier))
        // A comment at the top of the file belongs to the first field, so
        // nothing is put before that one.
        .map_or(usize::from(!names.is_empty()), |index| index + 1);
    names.insert(place, field.to_owned());
    let at = |name: &str| names.iter().position(|known| known == name);
    record.sort_values_by(|one, _, other, _| at(one.get()).cmp(&at(other.get())));
}

// --- Lists of entries -------------------------------------------------------

/// The entries of a field: tables in brackets, or a table for each under its
/// own heading.
enum List<'a> {
    Brackets(&'a mut Array),
    Headings(&'a mut ArrayOfTables),
}

/// A field of an entry as it is written.
type Field = (&'static str, Value);

/// The text up to the first line break, and the rest from that break on.
fn at_line_end(space: &str) -> (&str, &str) {
    space.split_at(space.find('\n').unwrap_or(space.len()))
}

fn before(value: &Value) -> String {
    value
        .decor()
        .prefix()
        .and_then(|space| space.as_str())
        .unwrap_or_default()
        .to_owned()
}

fn after(value: &Value) -> String {
    value
        .decor()
        .suffix()
        .and_then(|space| space.as_str())
        .unwrap_or_default()
        .to_owned()
}

impl<'a> List<'a> {
    /// The entries of a field of a record. The field is added when there is
    /// none.
    fn of(record: &'a mut Table, field: &'static str) -> Result<Self, String> {
        if !record.contains_key(field) {
            record.insert(field, Item::Value(Value::Array(Array::new())));
            put_in_place(record, field);
        }
        match record.get_mut(field) {
            Some(Item::ArrayOfTables(tables)) => Ok(Self::Headings(tables)),
            Some(Item::Value(Value::Array(array))) => Ok(Self::Brackets(array)),
            _ => Err(format!("its {field} are not a list")),
        }
    }

    fn len(&self) -> usize {
        match self {
            Self::Brackets(array) => array.len(),
            Self::Headings(tables) => tables.len(),
        }
    }

    fn text(&self, index: usize, field: &str) -> Option<&str> {
        match self {
            Self::Brackets(array) => array.get(index)?.as_inline_table()?.get(field)?.as_str(),
            Self::Headings(tables) => tables.get(index)?.get(field)?.as_str(),
        }
    }

    /// Change the fields of one entry.
    fn change(
        &mut self,
        index: usize,
        change: impl FnOnce(&mut dyn TableLike) -> Result<(), String>,
    ) -> Result<(), String> {
        let lost = || "its entries are not where they were".to_owned();
        match self {
            Self::Headings(tables) => change(tables.get_mut(index).ok_or_else(lost)?),
            Self::Brackets(array) => {
                let entry =
                    array.get_mut(index).and_then(Value::as_inline_table_mut).ok_or_else(lost)?;
                // The space before the closing brace is held by the last
                // value, which may be another one after the change.
                let last = |entry: &toml_edit::InlineTable| {
                    entry.iter().last().map(|(name, _)| name.to_owned())
                };
                let mut space = None;
                if let Some(value) = last(entry).and_then(|name| entry.get_mut(&name)) {
                    space = value.decor().suffix().cloned();
                    value.decor_mut().set_suffix("");
                }
                change(entry)?;
                if let Some(space) = space
                    && let Some(value) = last(entry).and_then(|name| entry.get_mut(&name))
                {
                    value.decor_mut().set_suffix(space);
                }
                Ok(())
            }
        }
    }

    /// Take one entry out, with the comment on its own line and those above
    /// it. The comment on the line of the entry before it stays.
    fn remove(&mut self, index: usize) {
        let array = match self {
            Self::Headings(tables) => {
                tables.remove(index);
                return;
            }
            Self::Brackets(array) => array,
        };
        let gone = array.remove(index);
        let space = before(&gone);
        let (of_the_one_before, _) = at_line_end(&space);
        let trailing = array.trailing().as_str().unwrap_or_default().to_owned();
        match array.get_mut(index) {
            Some(next) => {
                let own = before(next);
                let new = match (space.contains('\n'), own.contains('\n')) {
                    (true, true) => format!("{of_the_one_before}{}", at_line_end(&own).1),
                    (true, false) => space,
                    (false, false) if index == 0 => space,
                    (false, _) => own,
                };
                next.decor_mut().set_prefix(new);
            }
            None if space.contains('\n') => {
                let end = format!("{}{trailing}", after(&gone));
                array.set_trailing(format!("{of_the_one_before}{}", at_line_end(&end).1));
            }
            None => {}
        }
    }

    /// Add an entry after the others, laid out as they are. `over_lines` says
    /// how the first one is laid out.
    fn push(&mut self, fields: Vec<Field>, over_lines: bool) -> Result<(), String> {
        match self {
            Self::Headings(tables) => {
                let mut table = Table::new();
                for (name, value) in fields {
                    table.insert(name, Item::Value(value));
                }
                tables.push(table);
            }
            Self::Brackets(array) => {
                let written: Vec<String> =
                    fields.iter().map(|(name, value)| format!("{name} = {value}")).collect();
                let entry = parsed(&format!("{{ {} }}", written.join(", ")))?;
                push_value(array, entry, over_lines);
            }
        }
        Ok(())
    }

    fn has_comment(&self) -> bool {
        match self {
            Self::Brackets(array) => {
                array.trailing().as_str().is_some_and(|text| text.contains('#'))
            }
            Self::Headings(_) => false,
        }
    }
}

/// Add a value to a list after the others, laid out as they are.
fn push_value(array: &mut Array, mut entry: Value, over_lines: bool) {
    let trailing = array.trailing().as_str().unwrap_or_default().to_owned();
    let count = array.len();
    let space = match count.checked_sub(1).and_then(|last| array.get_mut(last)) {
        Some(last) => {
            let own = before(last);
            match own.rfind('\n') {
                // What follows the last entry on its line stays there.
                Some(indent) => {
                    let end = format!("{}{trailing}", after(last));
                    last.decor_mut().set_suffix("");
                    let (on_its_line, rest) = at_line_end(&end);
                    array.set_trailing(rest);
                    format!("{on_its_line}{}", &own[indent..])
                }
                None => " ".into(),
            }
        }
        None if over_lines => {
            array.set_trailing("\n");
            array.set_trailing_comma(true);
            "\n  ".into()
        }
        None => String::new(),
    };
    entry.decor_mut().set_prefix(space);
    array.push_formatted(entry);
}

/// True when a comment stands above a field.
fn is_noted(record: &Table, field: &str) -> bool {
    record
        .key(field)
        .and_then(|key| key.leaf_decor().prefix())
        .and_then(|space| space.as_str())
        .is_some_and(|space| space.contains('#'))
}

/// Make a list of names hold these and no others. The ones it has stay where
/// they are, and a new name takes the place of one that goes.
fn set_names(
    record: &mut Table,
    field: &'static str,
    wanted: &BTreeSet<String>,
) -> Result<(), String> {
    let mut list = List::of(record, field)?;
    let List::Brackets(array) = &mut list else {
        return Err(format!("its {field} is not a list of names"));
    };
    let names: Vec<String> =
        array.iter().map(|name| name.as_str().unwrap_or_default().to_owned()).collect();
    let mut missing: Vec<&String> = wanted.iter().filter(|name| !names.contains(name)).collect();
    let gone: Vec<usize> = (0..names.len()).filter(|at| !wanted.contains(&names[*at])).collect();
    for index in gone.into_iter().rev() {
        let List::Brackets(array) = &mut list else {
            break;
        };
        match (missing.pop(), array.get_mut(index)) {
            (Some(name), Some(old)) => replace(old, parsed(&quoted(name, ""))?),
            _ => list.remove(index),
        }
    }
    let List::Brackets(array) = &mut list else {
        return Ok(());
    };
    for name in missing {
        push_value(array, parsed(&quoted(name, ""))?, false);
    }
    let empty = list.len() == 0 && !list.has_comment();
    if empty && !is_noted(record, field) {
        record.remove(field);
    }
    Ok(())
}

/// Make the entries about reworded intents the wanted ones. An entry is told
/// by its intent, and one that stays is left as it is.
fn set_reworded(
    file: &mut Table,
    before: &[Reworded],
    after: &[Reworded],
    windows: bool,
) -> Result<(), String> {
    if !file.contains_key(REWORDED) {
        file.insert(REWORDED, Item::ArrayOfTables(ArrayOfTables::new()));
        put_in_place(file, REWORDED);
    }
    let mut list = List::of(file, REWORDED)?;
    for (index, old) in before.iter().enumerate().rev() {
        let Some(new) = after.iter().find(|new| new.intent == old.intent) else {
            list.remove(index);
            continue;
        };
        list.change(index, |entry| {
            for (field, old, new) in [("was", &old.was, &new.was), ("as", &old.now, &new.now)] {
                if old != new {
                    set_text(entry, field, new.as_deref(), windows)?;
                }
            }
            Ok(())
        })?;
    }
    for entry in after.iter().filter(|new| !before.iter().any(|old| old.intent == new.intent)) {
        let mut fields = vec![];
        for (field, text) in [
            ("intent", &entry.intent),
            ("was", &entry.was),
            ("as", &entry.now),
        ] {
            if let Some(text) = text {
                fields.push((field, parsed(&quoted(text, ""))?));
            }
        }
        list.push(fields, true)?;
    }
    if list.len() == 0 && !list.has_comment() && !is_noted(file, REWORDED) {
        file.remove(REWORDED);
    }
    Ok(())
}

fn set_relations(record: &mut Table, wanted: &BTreeSet<(String, String)>) -> Result<(), String> {
    const FIELD: &str = "relations";
    let mut list = List::of(record, FIELD)?;
    let mut missing: Vec<&(String, String)> = wanted.iter().collect();
    let mut gone: Vec<(usize, String)> = vec![];
    for index in 0..list.len() {
        let text = |field| list.text(index, field).unwrap_or_default().to_owned();
        let relation = (text("type"), text("target"));
        if !EDITED_RELATIONS.contains(&relation.0.as_str()) {
            continue;
        }
        if wanted.contains(&relation) {
            missing.retain(|other| **other != relation);
        } else {
            gone.push((index, relation.0));
        }
    }
    // A new relation takes the place of one of its type that goes.
    for (index, kind) in gone.into_iter().rev() {
        match missing.iter().position(|(other, _)| *other == kind) {
            Some(found) => {
                let (_, target) = missing.remove(found);
                list.change(index, |entry| set_text(entry, "target", Some(target), false))?;
            }
            None => list.remove(index),
        }
    }
    for (kind, target) in missing {
        let fields = vec![
            ("type", parsed(&quoted(kind, ""))?),
            ("target", parsed(&quoted(target, ""))?),
        ];
        list.push(fields, true)?;
    }
    // A record with no relation has no such field, unless a comment is there.
    let empty = list.len() == 0 && !list.has_comment();
    if empty && !is_noted(record, FIELD) {
        record.remove(FIELD);
    }
    Ok(())
}

fn set_evidence(
    record: &mut Table,
    before: &[Entry],
    after: &[Entry],
    windows: bool,
) -> Result<(), String> {
    let mut list = List::of(record, "evidence")?;
    for (index, old) in before.iter().enumerate().rev() {
        let Some(new) = after.iter().find(|entry| entry.number == old.number) else {
            list.remove(index);
            continue;
        };
        if new == old {
            continue;
        }
        list.change(index, |entry| {
            for (field, old, new) in [
                ("type", &old.kind, &new.kind),
                ("description", &old.description, &new.description),
            ] {
                if old != new {
                    set_text(entry, field, new.as_deref(), windows)?;
                }
            }
            match new.required {
                Some(required) if old.required != new.required => {
                    set_value(entry, "required", Value::from(required));
                }
                None if old.required.is_some() => {
                    entry.remove("required");
                }
                _ => {}
            }
            Ok(())
        })?;
    }
    for entry in after
        .iter()
        .filter(|entry| !before.iter().any(|old| old.number == entry.number))
    {
        let mut fields = vec![];
        for (field, text) in [("type", &entry.kind), ("description", &entry.description)] {
            if let Some(text) = text {
                fields.push((field, parsed(&quoted(text, ""))?));
            }
        }
        if let Some(required) = entry.required {
            fields.push(("required", Value::from(required)));
        }
        list.push(fields, false)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn content(texts: &[(&'static str, &str)]) -> Content {
        Content {
            texts: texts
                .iter()
                .map(|(name, text)| (*name, Reason::Own((*text).to_owned())))
                .collect(),
            ..Content::default()
        }
    }

    /// The text of a record with one strategy in it, after the strategy is
    /// changed from what TOML reads there to something else.
    fn with_strategy(text: &str, new: &str) -> String {
        let old = toml::from_str::<toml::Table>(text).unwrap()["strategy"].clone();
        let edited = edited(
            text,
            &content(&[("strategy", old.as_str().unwrap())]),
            &content(&[("strategy", new)]),
        )
        .unwrap();
        let read = toml::from_str::<toml::Table>(&edited).unwrap()["strategy"].clone();
        assert_eq!(read.as_str(), Some(new), "{edited}");
        edited
    }

    #[test]
    fn a_text_keeps_its_quotes_and_the_comment_after_it() {
        let cases = [
            (
                "strategy = \"a\"   # why\n",
                "say \"b\"",
                "strategy = \"say \\\"b\\\"\"   # why\n",
            ),
            ("strategy = 'a'\n", "c:\\b", "strategy = 'c:\\b'\n"),
            ("strategy = 'a'\n", "it's", "strategy = \"it's\"\n"),
            ("strategy = \"a\"\n", "b\tc\nd\u{1}", "strategy = \"b\\tc\\nd\\u0001\"\n"),
            ("strategy = \"\"\"\na\n\"\"\"\n", "b\nc\n", "strategy = \"\"\"\nb\nc\n\"\"\"\n"),
            ("strategy = \"\"\"a\"\"\"\n", "\nb", "strategy = \"\"\"\n\nb\"\"\"\n"),
            ("strategy = '''\na'''\n", "b\\\nc", "strategy = '''\nb\\\nc'''\n"),
            ("strategy = '''a'''\n", "b'''\nc", "strategy = \"\"\"b'''\nc\"\"\"\n"),
        ];
        for (before, new, after) in cases {
            assert_eq!(with_strategy(before, new), after);
        }
    }

    #[test]
    fn any_text_reads_back_as_it_was_given_in_every_kind_of_quotes() {
        let texts = [
            "",
            " ",
            "'",
            "\"",
            "''",
            "\"\"",
            "'''",
            "\"\"\"",
            "\"\"\"\"\"\"\"",
            "\\",
            "\\\"",
            "a\\",
            "\n",
            "\n\n",
            "a\r\nb",
            "\\n",
            "ends with '",
            "ends with \"",
            "\u{7f}\u{0}",
            "caf\u{e9}",
            "\\\"\"\"",
            "# not a comment",
            "a \\\n  b",
        ];
        for quotes in [
            "\"old\"",
            "'old'",
            "\"\"\"old\"\"\"",
            "'''old'''",
            "\"\"\"\nold\"\"\"",
        ] {
            for text in texts {
                with_strategy(&format!("strategy = {quotes}\n"), text);
            }
        }
    }

    #[test]
    fn windows_line_ends_and_a_missing_last_one_are_kept() {
        assert_eq!(
            with_strategy("# top\r\nstrategy = \"a\"\r\nnote = 1\r\n", "b"),
            "# top\r\nstrategy = \"b\"\r\nnote = 1\r\n"
        );
        assert_eq!(with_strategy("strategy = \"a\"", "b"), "strategy = \"b\"");
    }

    #[test]
    fn a_field_is_added_in_its_usual_place_and_never_above_the_comment_at_the_top() {
        let add = |text: &str, field: &'static str| {
            edited(text, &Content::default(), &content(&[(field, "new")])).unwrap()
        };
        assert_eq!(
            add(
                "# top\ntitle = \"t\"\nstrategy = \"s\"\n\n[examples.rust]\ngood = \"g\"\n",
                "threat"
            ),
            "# top\ntitle = \"t\"\nthreat = \"new\"\nstrategy = \"s\"\n\n[examples.rust]\ngood = \"g\"\n"
        );
        assert_eq!(add("# top\ntitle = \"t\"\n", "id"), "# top\ntitle = \"t\"\nid = \"new\"\n");
    }

    fn relations(text: &str, wanted: &[(&str, &str)]) -> String {
        let after = Content {
            relations: wanted.iter().map(|(a, b)| ((*a).to_owned(), (*b).to_owned())).collect(),
            ..Content::default()
        };
        // Something that no text says, so that the relations always differ.
        let before = Content {
            relations: BTreeSet::from([(String::new(), String::new())]),
            ..Content::default()
        };
        edited(text, &before, &after).unwrap()
    }

    const LIST: &str = "\
# top
relations = [
  # about a
  { type = \"specializes\", target = \"a\" }, # why a
  { type = \"serves\", target = \"s\" },
  { type = \"related-to\", target = \"b\" }, # why b
]
end = 1
";

    #[test]
    fn a_relation_is_added_changed_and_removed_with_the_comments_of_the_others_kept() {
        let (a, b) = (("specializes", "a"), ("related-to", "b"));
        assert_eq!(relations(LIST, &[a, b]), LIST);
        assert_eq!(
            relations(LIST, &[a, b, ("supersedes", "c")]),
            LIST.replace("# why b\n", "# why b\n  { type = \"supersedes\", target = \"c\" },\n")
        );
        assert_eq!(
            relations(LIST, &[("specializes", "z"), b]),
            LIST.replace("target = \"a\"", "target = \"z\"")
        );
        assert_eq!(
            relations(LIST, &[b]),
            LIST.replace(
                "  # about a\n  { type = \"specializes\", target = \"a\" }, # why a\n",
                ""
            )
        );
        assert_eq!(
            relations(LIST, &[a]),
            LIST.replace("  { type = \"related-to\", target = \"b\" }, # why b\n", "")
        );
    }

    #[test]
    fn taking_an_entry_out_keeps_the_comments_and_the_layout_of_the_others() {
        let (a, b, c) = (("specializes", "a"), ("related-to", "b"), ("related-to", "c"));
        let one =
            |kind: &str, target: &str| format!("{{ type = \"{kind}\", target = \"{target}\" }}");
        let [first, second, third] = [
            one("specializes", "a"),
            one("related-to", "b"),
            one("related-to", "c"),
        ];
        // All on one line.
        let line = format!("relations = [ {first}, {second}, {third} ]\n");
        assert_eq!(relations(&line, &[a, c]), format!("relations = [ {first}, {third} ]\n"));
        assert_eq!(relations(&line, &[b, c]), format!("relations = [ {second}, {third} ]\n"));
        // Two entries on a line of their own.
        let shared =
            format!("relations = [\n  # sure\n  {first}, {second},\n  {third}, # not sure\n]\n");
        assert_eq!(
            relations(&shared, &[b, c]),
            format!("relations = [\n  # sure\n  {second},\n  {third}, # not sure\n]\n")
        );
        assert_eq!(
            relations(&shared, &[a, c]),
            format!("relations = [\n  # sure\n  {first},\n  {third}, # not sure\n]\n")
        );
    }

    #[test]
    fn relations_on_one_line_and_under_headings_keep_their_layout() {
        let line = "relations = [{ type = \"specializes\", target = \"a\" }, { type = \"related-to\", target = \"b\" }]\n";
        assert_eq!(
            relations(line, &[("related-to", "b")]),
            "relations = [{ type = \"related-to\", target = \"b\" }]\n"
        );
        assert_eq!(
            relations(line, &[("specializes", "a")]),
            "relations = [{ type = \"specializes\", target = \"a\" }]\n"
        );
        let headings = "title = \"t\"\n\n# about a\n[[relations]]\ntype = \"specializes\"\ntarget = \"a\" # why\n";
        assert_eq!(
            relations(headings, &[("specializes", "z")]),
            headings.replace("\"a\"", "\"z\"")
        );
        assert_eq!(
            relations(headings, &[("specializes", "a"), ("related-to", "b")]),
            format!("{headings}\n[[relations]]\ntype = \"related-to\"\ntarget = \"b\"\n")
        );
        assert_eq!(relations(headings, &[]), "title = \"t\"\n");
    }

    #[test]
    fn the_first_relation_is_laid_out_as_a_catalogue_has_it_and_the_last_takes_the_field_along() {
        let without = "title = \"t\"\nstatus = \"proposed\"\n";
        let with = relations(without, &[("specializes", "a")]);
        assert_eq!(
            with,
            "title = \"t\"\nrelations = [\n  { type = \"specializes\", target = \"a\" },\n]\nstatus = \"proposed\"\n"
        );
        assert_eq!(relations(&with, &[]), without);
        // A comment about the relations is not lost with them.
        let noted = with.replace("relations", "# none of them is certain\nrelations");
        assert!(relations(&noted, &[]).contains("# none of them is certain\nrelations = ["));
    }

    fn entry(number: usize, description: &str, required: Option<bool>) -> Entry {
        Entry {
            number,
            kind: Some("review".into()),
            description: Some(description.into()),
            required,
        }
    }

    fn evidence(text: &str, before: &[Entry], after: &[Entry]) -> String {
        let of = |entries: &[Entry]| Content {
            evidence: entries.to_vec(),
            ..Content::default()
        };
        edited(text, &of(before), &of(after)).unwrap()
    }

    #[test]
    fn evidence_is_changed_in_place_and_keeps_its_language_and_its_check() {
        let text = "evidence = [{ type = \"review\", description = \"one\", language = \"rust\", run = \"checks/a\" }, { type = \"review\", description = \"two\" }]\n";
        let before = [entry(1, "one", None), entry(2, "two", None)];
        assert_eq!(
            evidence(text, &before, &[entry(1, "uno", None), entry(2, "two", Some(true))]),
            "evidence = [{ type = \"review\", description = \"uno\", language = \"rust\", run = \"checks/a\" }, { type = \"review\", description = \"two\", required = true }]\n"
        );
        assert_eq!(
            evidence(text, &before, &[entry(2, "two", None)]),
            "evidence = [{ type = \"review\", description = \"two\" }]\n"
        );
        assert_eq!(
            evidence(
                text,
                &before,
                &[
                    before[0].clone(),
                    before[1].clone(),
                    entry(3, "three", Some(false))
                ]
            ),
            text.replace(
                "\"two\" }]",
                "\"two\" }, { type = \"review\", description = \"three\", required = false }]"
            )
        );
    }

    #[test]
    fn a_list_with_no_comma_after_the_last_entry_takes_another() {
        let text = "evidence = [\n  { type = \"review\", description = \"one\" } # why\n]\n";
        let one = entry(1, "one", None);
        let two = evidence(text, std::slice::from_ref(&one), &[one.clone(), entry(2, "two", None)]);
        assert_eq!(
            two,
            "evidence = [\n  { type = \"review\", description = \"one\" }, # why\n  { type = \"review\", description = \"two\" }\n]\n"
        );
        assert_eq!(
            evidence(&two, &[one.clone(), entry(2, "two", None)], &[one]),
            "evidence = [\n  { type = \"review\", description = \"one\" } # why\n]\n"
        );
    }
}
