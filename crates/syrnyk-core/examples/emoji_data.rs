//! Generates `web/assets/emoji-data.js`, the standard emoji of the chat's emoji menu.
//!
//! ```text
//! cargo run -p syrnyk-core --example emoji_data -- emoji-test.txt uk.json uk-derived.json > web/assets/emoji-data.js
//! ```
//!
//! Inputs, both under the Unicode License v3 (see THIRD-PARTY-NOTICES.md):
//! - `emoji-test.txt` from <https://unicode.org/Public/emoji/latest/> gives the order, the groups and
//!   the English names;
//! - CLDR annotations for Ukrainian (`cldr-annotations-full` and `cldr-annotations-derived-full`
//!   from <https://github.com/unicode-org/cldr-json>) give the Ukrainian names and search words.
//!
//! Left out: skin-tone variants (the base emoji is enough for a picker and keeps the file small),
//! the "Component" group, emoji that are not fully qualified, and the flags of muscovy and of the
//! Lukashenko regime in Belarus (owner rules: nothing made for the aggressor state; the Belarusian
//! flag is the white-red-white one, which has no emoji). The site draws its own pictures in their
//! places, `belarus` and `moskovia` (`web/assets/own-emoji.js`, В-660, В-661).

use serde_json::Value;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::{env, fs, process};

/// Skin-tone modifiers U+1F3FB…U+1F3FF.
const SKIN_TONES: std::ops::RangeInclusive<u32> = 0x1F3FB..=0x1F3FF;
/// Regional-indicator pairs that are never offered.
const LEFT_OUT_FLAGS: [&str; 2] = ["1F1F7 1F1FA", "1F1E7 1F1FE"];
/// Search words kept per emoji besides its name; more only grow the file.
const MAX_KEYWORDS: usize = 4;
/// Newest emoji version offered: Emoji 15.1 (2023) is drawn by Android 14, iOS 17.4 and the
/// Noto Color Emoji of current Linux systems; newer ones would show as empty boxes on many phones.
const MAX_EMOJI_VERSION: (u32, u32) = (15, 1);

/// Reads "E15.1" into (15, 1).
fn emoji_version(word: &str) -> Option<(u32, u32)> {
    let (major, minor) = word.strip_prefix('E')?.split_once('.')?;
    Some((major.parse().ok()?, minor.parse().ok()?))
}

/// Group ids used by the menu, in the order of `emoji-test.txt`.
fn group_id(title: &str) -> Option<&'static str> {
    Some(match title {
        "Smileys & Emotion" => "smileys",
        "People & Body" => "people",
        "Animals & Nature" => "nature",
        "Food & Drink" => "food",
        "Travel & Places" => "travel",
        "Activities" => "activities",
        "Objects" => "objects",
        "Symbols" => "symbols",
        "Flags" => "flags",
        _ => return None,
    })
}

struct Emoji {
    text: String,
    english: String,
}

fn parse_test_file(source: &str) -> Vec<(&'static str, Vec<Emoji>)> {
    let mut groups: Vec<(&'static str, Vec<Emoji>)> = Vec::new();
    let mut current: Option<&'static str> = None;
    for line in source.lines() {
        if let Some(title) = line.strip_prefix("# group: ") {
            current = group_id(title.trim());
            if let Some(id) = current {
                groups.push((id, Vec::new()));
            }
            continue;
        }
        let (Some(_), Some((codes, rest))) = (current, line.split_once(';')) else {
            continue;
        };
        let codes = codes.trim();
        let Some((status, comment)) = rest.split_once('#') else {
            continue;
        };
        if status.trim() != "fully-qualified" || LEFT_OUT_FLAGS.contains(&codes) {
            continue;
        }
        let points: Vec<u32> = codes
            .split_whitespace()
            .filter_map(|code| u32::from_str_radix(code, 16).ok())
            .collect();
        if points.iter().any(|point| SKIN_TONES.contains(point)) {
            continue;
        }
        let Some(text) = points
            .iter()
            .map(|&point| char::from_u32(point))
            .collect::<Option<String>>()
        else {
            continue;
        };
        // The comment reads "😀 E1.0 grinning face".
        let mut words = comment.trim().splitn(3, ' ').skip(1);
        let version = words.next().and_then(emoji_version);
        if version.is_none_or(|version| version > MAX_EMOJI_VERSION) {
            continue;
        }
        let english = words.next().unwrap_or_default().to_owned();
        if let Some((_, list)) = groups.last_mut() {
            list.push(Emoji { text, english });
        }
    }
    groups
}

/// Ukrainian name and search words by emoji, from both CLDR files.
fn read_annotations(paths: &[String]) -> HashMap<String, (String, Vec<String>)> {
    let mut names = HashMap::new();
    for path in paths {
        let text =
            fs::read_to_string(path).unwrap_or_else(|error| fail(&format!("{path}: {error}")));
        let json: Value =
            serde_json::from_str(&text).unwrap_or_else(|error| fail(&format!("{path}: {error}")));
        let root = json
            .get("annotations")
            .or_else(|| json.get("annotationsDerived"))
            .and_then(|value| value.get("annotations"))
            .and_then(Value::as_object)
            .unwrap_or_else(|| fail(&format!("{path}: no annotations")));
        for (emoji, entry) in root {
            let words = |key: &str| -> Vec<String> {
                entry[key]
                    .as_array()
                    .map(|list| {
                        list.iter()
                            .filter_map(Value::as_str)
                            .map(str::to_owned)
                            .collect()
                    })
                    .unwrap_or_default()
            };
            let Some(name) = words("tts").into_iter().next() else {
                continue;
            };
            names.insert(emoji.clone(), (name, words("default")));
        }
    }
    names
}

fn fail(message: &str) -> ! {
    eprintln!("{message}");
    process::exit(1);
}

/// A JavaScript string literal; JSON strings are valid JavaScript.
fn js(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_else(|_| fail("a string could not be written"))
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let [test_file, annotation_files @ ..] = args.as_slice() else {
        fail("usage: emoji_data emoji-test.txt uk.json [uk-derived.json]");
    };
    let source = fs::read_to_string(test_file)
        .unwrap_or_else(|error| fail(&format!("{test_file}: {error}")));
    let version = source
        .lines()
        .find_map(|line| line.strip_prefix("# Version: "))
        .unwrap_or("?")
        .trim()
        .to_owned();
    let groups = parse_test_file(&source);
    let names = read_annotations(annotation_files);

    let mut out = String::new();
    let _ = writeln!(
        out,
        "// Generated by crates/syrnyk-core/examples/emoji_data.rs from Unicode emoji-test.txt {version} and\n\
         // the Ukrainian CLDR annotations (Unicode License v3, see THIRD-PARTY-NOTICES.md). Do not edit by hand.\n\
         // Each group: [id, emoji list]; each emoji: [emoji, Ukrainian name, English name, search words].\n\
         // The emoji are the picker's content, not interface icons. avoid-ai-design-ignore-file: I2, I3"
    );
    out.push_str("export const EMOJI_GROUPS = [\n");
    let mut total = 0;
    for (id, list) in &groups {
        let _ = writeln!(out, "  [{}, [", js(id));
        for emoji in list {
            let bare = emoji.text.replace('\u{FE0F}', "");
            let (name, keywords) = names
                .get(&emoji.text)
                .or_else(|| names.get(&bare))
                .cloned()
                .unwrap_or_else(|| (emoji.english.clone(), Vec::new()));
            let words: Vec<&str> = keywords
                .iter()
                .map(String::as_str)
                .filter(|word| !name.contains(word))
                .take(MAX_KEYWORDS)
                .collect();
            let _ = writeln!(
                out,
                "    [{}, {}, {}, {}],",
                js(&emoji.text),
                js(&name),
                js(&emoji.english),
                js(&words.join(" "))
            );
            total += 1;
        }
        out.push_str("  ]],\n");
    }
    out.push_str("];\n");
    eprintln!("{total} emoji in {} groups", groups.len());
    print!("{out}");
}
