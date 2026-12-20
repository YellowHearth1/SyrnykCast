//! Builds `src/language_trigrams.tsv` from open data and checks the muscovite detector on sentences
//! the table was not built from.
//!
//! Data (download each into an empty folder; nothing here is fetched automatically):
//! - Tatoeba sentences, CC BY 2.0 FR: `https://downloads.tatoeba.org/exports/per_language/<lang>/<lang>_sentences.tsv.bz2`
//!   for `ukr`, `bel` and `rus`, unpacked with `bunzip2`.
//! - UniMorph Belarusian, CC BY-SA 3.0: `https://raw.githubusercontent.com/unimorph/bel/master/bel`.
//!
//! Run:
//! `cargo run -p syrnyk-core --example train_language -- <data folder> crates/syrnyk-core/src/language_trigrams.tsv`
//!
//! Sentences with an even Tatoeba id build the table (for muscovite only every eighth one, so the
//! languages weigh about the same); the rest check it. The report shows how many held-out
//! Ukrainian and Belarusian sentences would be wrongly hidden and how many muscovite ones caught.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use syrnyk_core::language::{TrigramModel, cyrillic_words, is_russian_with, word_triplets};

/// Triplets seen fewer times than this in all three languages are left out.
const MIN_TOTAL: u64 = 2;

struct Sentence {
    id: u64,
    text: String,
}

type Failure = Box<dyn std::error::Error>;
/// A report line: its name, the sentences and which ids were held out of the table.
type Check<'a> = (&'a str, &'a [Sentence], fn(u64) -> bool);

fn sentences(folder: &Path, language: &str) -> Result<Vec<Sentence>, Failure> {
    let path = folder.join(format!("{language}_sentences.tsv"));
    let text = fs::read_to_string(&path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    Ok(text
        .lines()
        .filter_map(|line| {
            let mut parts = line.splitn(3, '\t');
            let id = parts.next()?.parse().ok()?;
            let _language = parts.next()?;
            Some(Sentence {
                id,
                text: parts.next()?.to_owned(),
            })
        })
        .collect())
}

fn add(counts: &mut BTreeMap<[char; 3], [u64; 3]>, column: usize, text: &str) {
    for word in cyrillic_words(text) {
        for key in word_triplets(&word) {
            counts.entry(key).or_default()[column] += 1;
        }
    }
}

fn main() -> Result<(), Failure> {
    let mut args = std::env::args().skip(1);
    let usage = "usage: train_language <data folder> <output file>";
    let folder = args.next().ok_or(usage)?;
    let out = args.next().ok_or(usage)?;
    let folder = Path::new(&folder);
    let ukrainian = sentences(folder, "ukr")?;
    let belarusian = sentences(folder, "bel")?;
    let russian = sentences(folder, "rus")?;
    let unimorph = fs::read_to_string(folder.join("bel"))
        .map_err(|error| format!("cannot read the UniMorph file `bel`: {error}"))?;

    let mut counts: BTreeMap<[char; 3], [u64; 3]> = BTreeMap::new();
    let train = |sentence: &&Sentence| sentence.id.is_multiple_of(2);
    for sentence in ukrainian.iter().filter(train) {
        add(&mut counts, 0, &sentence.text);
    }
    for sentence in belarusian.iter().filter(train) {
        add(&mut counts, 1, &sentence.text);
    }
    for line in unimorph.lines() {
        if let Some(form) = line.split('\t').nth(1) {
            add(&mut counts, 1, form);
        }
    }
    for sentence in russian
        .iter()
        .filter(|sentence| sentence.id.is_multiple_of(8))
    {
        add(&mut counts, 2, &sentence.text);
    }

    let mut table = String::from(
        "# Letter triplets of Ukrainian, Belarusian and muscovite words: triplet, then counts.\n\
         # Built by crates/syrnyk-core/examples/train_language.rs.\n\
         # Licence: CC BY-SA 4.0. Sources: Tatoeba sentences (https://tatoeba.org, CC BY 2.0 FR,\n\
         # by the Tatoeba contributors) and UniMorph Belarusian (https://github.com/unimorph/bel,\n\
         # CC BY-SA 3.0).\n",
    );
    let mut kept = 0;
    for (key, row) in &counts {
        if row.iter().sum::<u64>() < MIN_TOTAL {
            continue;
        }
        let key: String = key.iter().collect();
        let _ = writeln!(table, "{key}\t{}\t{}\t{}", row[0], row[1], row[2]);
        kept += 1;
    }
    fs::write(&out, &table)?;
    println!("{kept} triplets written to {out}");

    let model = TrigramModel::parse(&table);
    let checks: [Check<'_>; 3] = [
        ("Ukrainian wrongly hidden", &ukrainian, |id| id % 2 == 1),
        ("Belarusian wrongly hidden", &belarusian, |id| id % 2 == 1),
        ("muscovite caught", &russian, |id| id % 8 == 1),
    ];
    for (name, list, held_out) in checks {
        let checked: Vec<&Sentence> = list.iter().filter(|s| held_out(s.id)).collect();
        let hits: Vec<&&Sentence> = checked
            .iter()
            .filter(|s| is_russian_with(&model, &s.text))
            .collect();
        #[allow(clippy::cast_precision_loss)]
        let share = 100.0 * hits.len() as f64 / checked.len().max(1) as f64;
        println!("{name}: {} of {} ({share:.3}%)", hits.len(), checked.len());
        if !name.starts_with("muscovite") {
            for sentence in hits {
                println!("  {}", sentence.text);
            }
        }
    }
    Ok(())
}
