//! Polls and predictions on the stream (requirements В-473 and В-474).
//!
//! A poll is like Twitch's: a question, two to five answers, a time limit; every signed-in viewer
//! has one free vote, and the streamer may let people buy more votes with channel points.
//! A prediction is a bet of channel points on how something on stream ends («Чи пройде стример
//! гру за етер?»). Unlike Twitch, SyrnykCast splits evenly: the points of everyone
//! who lost are divided equally among the winners, and each winner's share is rounded up to a
//! whole point, so one leftover point among five winners still gives each of them one point.

use serde::{Deserialize, Serialize};

/// Fewest answers or outcomes.
pub const MIN_CHOICES: usize = 2;
/// Most answers or outcomes; more do not fit next to the chat.
pub const MAX_CHOICES: usize = 5;
/// Longest question or title.
const MAX_TITLE_CHARS: usize = 120;
/// Longest answer or outcome.
const MAX_CHOICE_CHARS: usize = 50;
/// Shortest and longest poll or betting window, seconds: as on Twitch, 15 s to 30 min.
pub const WINDOW_SECONDS: std::ops::RangeInclusive<u32> = 15..=1_800;
/// Most points one extra vote may cost.
const MAX_VOTE_COST: u32 = 1_000_000;
/// Most extra votes bought at once.
pub const MAX_EXTRA_VOTES: u32 = 100;
/// Most points on one prediction from one person.
pub const MAX_BET: i64 = 1_000_000;

/// A poll the streamer starts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PollDraft {
    /// Question.
    pub question: String,
    /// Answers in order.
    pub options: Vec<String>,
    /// How long it runs, seconds.
    pub duration_seconds: u32,
    /// Points one extra vote costs; 0 means only the free vote.
    #[serde(default)]
    pub extra_vote_cost: u32,
}

/// A prediction the streamer starts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PredictionDraft {
    /// What people bet on.
    pub title: String,
    /// Possible outcomes in order.
    pub outcomes: Vec<String>,
    /// How long bets are taken, seconds.
    pub window_seconds: u32,
}

/// Why a poll or prediction cannot start; the text is for the streamer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum DraftError {
    /// No question.
    #[error("Напишіть питання.")]
    Title,
    /// Too few or too many answers, or an empty one.
    #[error("Потрібно від {MIN_CHOICES} до {MAX_CHOICES} різних непорожніх варіантів.")]
    Choices,
    /// The time is out of range.
    #[error("Тривалість — від 15 секунд до 30 хвилин.")]
    Window,
    /// The price of an extra vote is too high.
    #[error("Додатковий голос може коштувати від 0 до 1 000 000 балів.")]
    Cost,
}

fn tidy(text: &str, limit: usize) -> String {
    let joined = text
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let cut: String = joined.chars().take(limit).collect();
    cut.trim_end().to_owned()
}

fn tidy_choices(choices: &[String]) -> Result<Vec<String>, DraftError> {
    let tidy: Vec<String> = choices
        .iter()
        .map(|choice| tidy(choice, MAX_CHOICE_CHARS))
        .collect();
    let distinct = tidy.iter().enumerate().all(|(index, choice)| {
        !tidy[..index]
            .iter()
            .any(|other| other.to_lowercase() == choice.to_lowercase())
    });
    if !(MIN_CHOICES..=MAX_CHOICES).contains(&tidy.len())
        || tidy.iter().any(String::is_empty)
        || !distinct
    {
        return Err(DraftError::Choices);
    }
    Ok(tidy)
}

/// Checks and tidies a poll before it starts.
///
/// # Errors
/// Fails on an empty question, wrong answers, time or price.
pub fn check_poll(draft: PollDraft) -> Result<PollDraft, DraftError> {
    let question = tidy(&draft.question, MAX_TITLE_CHARS);
    if question.is_empty() {
        return Err(DraftError::Title);
    }
    let options = tidy_choices(&draft.options)?;
    if !WINDOW_SECONDS.contains(&draft.duration_seconds) {
        return Err(DraftError::Window);
    }
    if draft.extra_vote_cost > MAX_VOTE_COST {
        return Err(DraftError::Cost);
    }
    Ok(PollDraft {
        question,
        options,
        ..draft
    })
}

/// Checks and tidies a prediction before it starts.
///
/// # Errors
/// Fails on an empty title, wrong outcomes or time.
pub fn check_prediction(draft: PredictionDraft) -> Result<PredictionDraft, DraftError> {
    let title = tidy(&draft.title, MAX_TITLE_CHARS);
    if title.is_empty() {
        return Err(DraftError::Title);
    }
    let outcomes = tidy_choices(&draft.outcomes)?;
    if !WINDOW_SECONDS.contains(&draft.window_seconds) {
        return Err(DraftError::Window);
    }
    Ok(PredictionDraft {
        title,
        outcomes,
        ..draft
    })
}

/// Whole percents of each answer, summing to 100 when anybody voted: the largest remainders get
/// the leftover percents, so the bars never add up to 99 or 101.
#[must_use]
pub fn percents(votes: &[i64]) -> Vec<u8> {
    let total: i64 = votes.iter().map(|count| (*count).max(0)).sum();
    if total == 0 {
        return vec![0; votes.len()];
    }
    let exact: Vec<(i64, i64)> = votes
        .iter()
        .map(|count| {
            let scaled = count.max(&0) * 100;
            (scaled / total, scaled % total)
        })
        .collect();
    let mut result: Vec<i64> = exact.iter().map(|(whole, _)| *whole).collect();
    let mut leftover = 100 - result.iter().sum::<i64>();
    let mut order: Vec<usize> = (0..votes.len()).collect();
    order.sort_by(|a, b| exact[*b].1.cmp(&exact[*a].1).then(a.cmp(b)));
    for index in order {
        if leftover == 0 {
            break;
        }
        result[index] += 1;
        leftover -= 1;
    }
    result
        .into_iter()
        .map(|value| u8::try_from(value.clamp(0, 100)).unwrap_or(0))
        .collect()
}

/// One person's bet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bet {
    /// Who bet.
    pub person_id: String,
    /// Outcome, from 0.
    pub outcome: usize,
    /// Points bet.
    pub amount: i64,
}

/// What a resolved prediction pays back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Payout {
    /// Points each person gets back, stake included; people who lost are not listed.
    pub payments: Vec<(String, i64)>,
    /// How many people won.
    pub winners: usize,
    /// The share of the losers' points each winner got on top of their own stake.
    pub share: i64,
    /// Nobody chose the winning outcome, so everybody got their points back.
    pub refunded: bool,
}

/// Pays out a prediction: every winner gets their stake back and an equal
/// share of all the points the losers bet, rounded up to a whole point. When nobody picked the
/// winning outcome, there is nobody to give the points to, so everybody gets theirs back.
#[must_use]
pub fn payout(bets: &[Bet], winner: usize) -> Payout {
    let winners: Vec<&Bet> = bets.iter().filter(|bet| bet.outcome == winner).collect();
    if winners.is_empty() {
        return Payout {
            payments: bets
                .iter()
                .map(|bet| (bet.person_id.clone(), bet.amount))
                .collect(),
            winners: 0,
            share: 0,
            refunded: true,
        };
    }
    let lost: i64 = bets
        .iter()
        .filter(|bet| bet.outcome != winner)
        .map(|bet| bet.amount)
        .sum();
    let count = i64::try_from(winners.len()).unwrap_or(i64::MAX);
    // Rounded up: one point among five winners still gives each of them one point.
    let share = if lost > 0 {
        (lost + count - 1) / count
    } else {
        0
    };
    Payout {
        payments: winners
            .iter()
            .map(|bet| (bet.person_id.clone(), bet.amount.saturating_add(share)))
            .collect(),
        winners: winners.len(),
        share,
        refunded: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn poll(options: &[&str]) -> PollDraft {
        PollDraft {
            question: "  Яку гру   далі? ".into(),
            options: options.iter().map(|option| (*option).to_owned()).collect(),
            duration_seconds: 120,
            extra_vote_cost: 0,
        }
    }

    #[test]
    fn drafts_are_tidied_and_checked() {
        let checked = check_poll(poll(&["Minecraft", " Terraria "])).unwrap();
        assert_eq!(checked.question, "Яку гру далі?");
        assert_eq!(checked.options, vec!["Minecraft", "Terraria"]);
        assert_eq!(check_poll(poll(&["Одна"])), Err(DraftError::Choices));
        assert_eq!(check_poll(poll(&["Так", "так"])), Err(DraftError::Choices));
        assert_eq!(check_poll(poll(&["Так", " "])), Err(DraftError::Choices));
        assert_eq!(
            check_poll(poll(&["1", "2", "3", "4", "5", "6"])),
            Err(DraftError::Choices)
        );
        let quick = PollDraft {
            duration_seconds: 5,
            ..poll(&["Так", "Ні"])
        };
        assert_eq!(check_poll(quick), Err(DraftError::Window));
        let dear = PollDraft {
            extra_vote_cost: 2_000_000,
            ..poll(&["Так", "Ні"])
        };
        assert_eq!(check_poll(dear), Err(DraftError::Cost));
        let empty = PredictionDraft {
            title: " ".into(),
            outcomes: vec!["Так".into(), "Ні".into()],
            window_seconds: 60,
        };
        assert_eq!(check_prediction(empty), Err(DraftError::Title));
    }

    #[test]
    fn percents_always_add_up_to_a_hundred() {
        assert_eq!(percents(&[1, 1, 1]), vec![34, 33, 33]);
        assert_eq!(percents(&[2, 1]), vec![67, 33]);
        assert_eq!(percents(&[0, 0]), vec![0, 0]);
        assert_eq!(percents(&[5, 0]), vec![100, 0]);
        assert_eq!(
            percents(&[1, 2, 3, 4])
                .iter()
                .map(|p| u32::from(*p))
                .sum::<u32>(),
            100
        );
    }

    fn bet(person: &str, outcome: usize, amount: i64) -> Bet {
        Bet {
            person_id: person.into(),
            outcome,
            amount,
        }
    }

    #[test]
    fn losers_points_are_split_evenly_and_rounded_up() {
        // The owner's example: one point lost, five winners — each gets one point on top.
        let bets = [
            bet("a", 0, 10),
            bet("b", 0, 20),
            bet("c", 0, 30),
            bet("d", 0, 40),
            bet("e", 0, 50),
            bet("f", 1, 1),
        ];
        let paid = payout(&bets, 0);
        assert_eq!(paid.share, 1);
        assert_eq!(paid.winners, 5);
        assert_eq!(paid.payments[0], ("a".into(), 11));
        assert_eq!(paid.payments[4], ("e".into(), 51));
        assert!(!paid.payments.iter().any(|(person, _)| person == "f"));

        // An even split, not by stake: 100 lost between two winners is 50 each.
        let even = payout(&[bet("a", 1, 1), bet("b", 1, 500), bet("c", 0, 100)], 1);
        assert_eq!(even.payments, vec![("a".into(), 51), ("b".into(), 550)]);

        // Nobody lost: winners just get their stakes back.
        let nobody_lost = payout(&[bet("a", 0, 10)], 0);
        assert_eq!((nobody_lost.share, nobody_lost.payments[0].1), (0, 10));

        // Nobody won: everybody gets their points back.
        let nobody_won = payout(&[bet("a", 0, 10), bet("b", 0, 5)], 1);
        assert!(nobody_won.refunded);
        assert_eq!(nobody_won.payments, vec![("a".into(), 10), ("b".into(), 5)]);
    }
}
