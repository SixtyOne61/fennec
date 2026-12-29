//! Unreal's own `Unreal.natvis`, made readable by DbgEng.
//!
//! The file is written for Visual Studio, and DbgEng (10.0.26100) does not
//! evaluate all of it: a reference cast (`(FNameEntry&)…`) takes the value
//! for an address, an `<Intrinsic>` outside of a `<Type>` is unknown
//! (`_GetObjectItem`), and those of a type that two entries claim through
//! `<AlternativeType>` are not found (`TSet`). An entry that fails shows nothing, or
//! worse its last display: `Empty` for a full `TMap`.
//!
//! The entries concerned are written again in `natvis/unreal-dbgeng.natvis`.
//! Loading that file after the engine's is not enough: DbgEng refuses a
//! file that expands a type already expanded by another, whatever their
//! priorities. So the host loads one file, the engine's with those entries
//! taken out and Fennec's put in.

use std::path::{Path, PathBuf};

/// Fennec's entries.
const REPLACEMENTS: &str = include_str!("../../natvis/unreal-dbgeng.natvis");

const END: &str = "</AutoVisualizer>";

/// Whether `path` is the engine's natvis, which [`adapt`] is for.
pub fn is_unreal(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|n| n.eq_ignore_ascii_case("Unreal.natvis"))
}

/// Writes the adapted copy of the `Unreal.natvis` at `path` to the temporary
/// folder. The caller deletes it.
pub fn write_adapted(path: &Path) -> Result<PathBuf, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let adapted = adapt(&text).ok_or("not a natvis file")?;
    let copy = std::env::temp_dir().join(format!("fennec-unreal-{}.natvis", std::process::id()));
    std::fs::write(&copy, adapted).map_err(|e| format!("{}: {e}", copy.display()))?;
    Ok(copy)
}

/// `unreal` with Fennec's entries in place of its own for the same types;
/// `None` if it has no end tag.
fn adapt(unreal: &str) -> Option<String> {
    let ours = without_comments(REPLACEMENTS);
    let entries = &ours[ours.find("<Type ")?..ours.rfind(END)?];
    let names: Vec<String> = tags(entries, "Type")
        .chain(tags(entries, "AlternativeType"))
        .filter_map(name)
        .collect();
    let replaced = |tag: &str| name(tag).is_some_and(|n| names.contains(&n));

    let unreal = without_comments(unreal);
    let end = unreal.rfind(END)?;
    let mut out = String::with_capacity(unreal.len() + entries.len());
    let mut rest = &unreal[..end];
    while let Some(start) = find_tag(rest, "Type") {
        let Some(len) = rest[start..].find("</Type>") else {
            break;
        };
        let (entry, after) = rest[start..].split_at(len + "</Type>".len());
        out.push_str(&rest[..start]);
        if !tags(entry, "Type").next().is_some_and(replaced) {
            push_without_alternatives(&mut out, entry, replaced);
        }
        rest = after;
    }
    out.push_str(rest);
    out.push_str(entries);
    out.push_str(END);
    out.push('\n');
    Some(out)
}

/// Copies `entry` without its `<AlternativeType … />` that are `replaced`.
fn push_without_alternatives(out: &mut String, entry: &str, replaced: impl Fn(&str) -> bool) {
    let mut rest = entry;
    while let Some(start) = find_tag(rest, "AlternativeType") {
        let Some(len) = rest[start..].find('>') else {
            break;
        };
        let (tag, after) = rest[start..].split_at(len + 1);
        out.push_str(&rest[..start]);
        if !(tag.ends_with("/>") && replaced(tag)) {
            out.push_str(tag);
        }
        rest = after;
    }
    out.push_str(rest);
}

fn without_comments(xml: &str) -> String {
    let mut out = String::with_capacity(xml.len());
    let mut rest = xml;
    while let Some(start) = rest.find("<!--") {
        out.push_str(&rest[..start]);
        rest = rest[start..]
            .find("-->")
            .map_or("", |end| &rest[start + end + 3..]);
    }
    out.push_str(rest);
    out
}

/// Where the next `<element …` starts.
fn find_tag(xml: &str, element: &str) -> Option<usize> {
    let open = format!("<{element}");
    xml.match_indices(&open)
        .map(|(at, _)| at)
        .find(|at| xml[at + open.len()..].starts_with(char::is_whitespace))
}

/// The opening tags of `element`, from `<` up to the end of `xml`.
fn tags<'a>(xml: &'a str, element: &'a str) -> impl Iterator<Item = &'a str> {
    let mut rest = xml;
    std::iter::from_fn(move || {
        let tag = &rest[find_tag(rest, element)?..];
        rest = &tag[1..];
        Some(tag)
    })
}

/// The `Name` of the element `xml` starts with, as a type compares: without
/// spaces nor escapes.
fn name(xml: &str) -> Option<String> {
    // A `>` may stand unescaped in the value: look for the quotes first.
    let (before, value) = xml.split_once("Name=\"")?;
    if before.contains('>') {
        return None;
    }
    let (value, _) = value.split_once('"')?;
    let value = value.replace("&lt;", "<").replace("&gt;", ">");
    Some(value.split_whitespace().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(xml: &str) -> Vec<String> {
        tags(xml, "Type").filter_map(name).collect()
    }

    #[test]
    fn unreal_entries_of_the_same_types_are_replaced() {
        let unreal = r#"<?xml version="1.0" encoding="utf-8"?>
<AutoVisualizer xmlns="http://schemas.microsoft.com/vstudio/debugger/natvis/2010">
  <Intrinsic Name="_GetObjectItem" Expression="0"/>
  <!-- <Type Name="FName"> in a comment </Type> -->
  <Type Name="FName" Priority="Medium"><DisplayString>theirs</DisplayString></Type>
  <Type Priority="High" Name="FName">
    <DisplayString>theirs</DisplayString>
  </Type>
  <Type Name="TMapBase&lt;*, *, *, *&gt;">
    <AlternativeType Name="TCompactMapBase&lt;*,*,*,*&gt;"/>
    <DisplayString>theirs</DisplayString>
  </Type>
  <Type Name="TCompactSet&lt;*,*,*&gt;">
    <AlternativeType Name="TSet&lt;*,*,*&gt;"/>
    <AlternativeType Name="TOther&lt;*>"/>
    <DisplayString>kept</DisplayString>
  </Type>
  <Type Name="FString"><DisplayString>kept</DisplayString></Type>
</AutoVisualizer>"#;
        let adapted = adapt(unreal).unwrap();
        assert!(!adapted.contains("theirs"), "{adapted}");
        assert!(!adapted.contains("in a comment"));
        assert_eq!(adapted.matches("kept").count(), 2);
        assert!(adapted.contains("_GetObjectItem"));
        // Told apart from an entry of its own: one `TSet` only.
        assert!(adapted.contains("TOther"));
        assert_eq!(adapted.matches("\"TSet&lt;*,*,*&gt;\"").count(), 1);
        let names = names(&adapted);
        for once in ["FName", "FNameEntryId", "UObjectBase", "TMapBase<*,*,*,*>"] {
            assert_eq!(names.iter().filter(|n| *n == once).count(), 1, "{once}");
        }
        assert_eq!(adapted.matches(END).count(), 1);
        assert!(adapted.ends_with("</AutoVisualizer>\n"));
    }

    #[test]
    fn what_is_not_a_natvis_is_left_alone() {
        assert_eq!(adapt(""), None);
        assert_eq!(adapt("<AutoVisualizer>"), None);
    }

    #[test]
    fn only_the_engine_file_is_adapted() {
        assert!(is_unreal(Path::new(r"C:\UE\Extras\unreal.natvis")));
        assert!(!is_unreal(Path::new(r"C:\Game\MyUnreal.natvis")));
    }
}
