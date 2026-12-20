//! How a viewer gets into the chat of a site (requirements В-611…В-616).
//!
//! The streamer picks one of four ways:
//! - «Звичайні правила»: the rules text and one «Погоджуюся» button, as on Twitch;
//! - «Погодження з кожним пунктом правил»: every line of the rules is a point with its own box;
//!   agreeing to all of them lets the person in at once, otherwise moderators decide;
//! - «Заповнення анкети»: questions the streamer wrote; moderators read the answers and decide;
//! - «Проходження тесту»: questions with one right answer each; too many mistakes keep the person
//!   out, and the streamer chooses whether they may try again or not.
//!
//! This module holds the rules that need no database: cleaning what the streamer saved, checking
//! answers and grading a test. The server stores who was let in.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Most questions in a form or a test; more would not be read to the end.
pub const MAX_QUESTIONS: usize = 20;
/// Most answer options of one question.
pub const MAX_OPTIONS: usize = 8;
/// Longest question.
const MAX_QUESTION_CHARS: usize = 300;
/// Longest answer option.
const MAX_OPTION_CHARS: usize = 120;
/// Longest written answer in a form.
pub const MAX_ANSWER_CHARS: usize = 1_000;
/// Most rule points; a longer list goes into the last point so no text is lost.
pub const MAX_RULE_POINTS: usize = 30;
/// Longest pause before a test may be taken again: one week.
pub const MAX_RETRY_MINUTES: u32 = 7 * 24 * 60;
/// Pause new sites start with, so a test cannot be passed by trying every answer in a row.
const DEFAULT_RETRY_MINUTES: u32 = 10;

/// The way a viewer gets into the chat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AdmissionMode {
    /// The rules and «Погоджуюся».
    #[default]
    Rules,
    /// Every rule point agreed to separately.
    RulePoints,
    /// A form moderators read.
    Form,
    /// A test with right answers.
    Quiz,
}

impl AdmissionMode {
    /// Name stored in the database.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Rules => "rules",
            Self::RulePoints => "rule_points",
            Self::Form => "form",
            Self::Quiz => "quiz",
        }
    }
}

/// How a form question is answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnswerKind {
    /// Free text.
    #[default]
    Text,
    /// One of the options.
    Choice,
}

/// A question of the form.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FormQuestion {
    /// Question text.
    pub text: String,
    /// Free text or a choice.
    pub kind: AnswerKind,
    /// Options of a choice; empty for free text.
    pub options: Vec<String>,
    /// The form cannot be sent without this answer.
    pub required: bool,
}

impl Default for FormQuestion {
    fn default() -> Self {
        Self {
            text: String::new(),
            kind: AnswerKind::Text,
            options: Vec::new(),
            required: true,
        }
    }
}

/// A question of the test.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct QuizQuestion {
    /// Question text.
    pub text: String,
    /// Options in the order shown.
    pub options: Vec<String>,
    /// Index of the right option. Never sent to viewers.
    pub correct: usize,
}

/// What happens after a failed test.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuizFailure {
    /// The person may take the test again after the pause.
    #[default]
    Retry,
    /// The person stays out until a moderator decides otherwise.
    Refuse,
}

/// The streamer's choice of how people get into the chat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChatAdmission {
    /// The way.
    pub mode: AdmissionMode,
    /// Questions of the form.
    pub form: Vec<FormQuestion>,
    /// Questions of the test.
    pub quiz: Vec<QuizQuestion>,
    /// Wrong answers the test forgives.
    pub allowed_mistakes: u8,
    /// What a failed test leads to.
    pub on_quiz_failure: QuizFailure,
    /// Minutes before a failed test may be taken again.
    pub retry_minutes: u32,
    /// Changes when the streamer asks everyone to pass again; set only by the server.
    pub epoch: u32,
}

impl Default for ChatAdmission {
    fn default() -> Self {
        Self {
            mode: AdmissionMode::Rules,
            form: Vec::new(),
            quiz: Vec::new(),
            allowed_mistakes: 0,
            on_quiz_failure: QuizFailure::Retry,
            retry_minutes: DEFAULT_RETRY_MINUTES,
            epoch: 0,
        }
    }
}

impl ChatAdmission {
    /// Cleans what the streamer saved. A test without questions would let everybody in without
    /// a word, so it falls back to the plain rules; a form without questions stays, as a plain
    /// request moderators accept or decline.
    pub fn sanitize(&mut self) {
        self.form = self
            .form
            .iter()
            .filter_map(clean_form_question)
            .take(MAX_QUESTIONS)
            .collect();
        self.quiz = self
            .quiz
            .iter()
            .filter_map(clean_quiz_question)
            .take(MAX_QUESTIONS)
            .collect();
        if self.mode == AdmissionMode::Quiz && self.quiz.is_empty() {
            self.mode = AdmissionMode::Rules;
        }
        let most_mistakes = u8::try_from(self.quiz.len().saturating_sub(1)).unwrap_or(u8::MAX);
        self.allowed_mistakes = self.allowed_mistakes.min(most_mistakes);
        self.retry_minutes = self.retry_minutes.min(MAX_RETRY_MINUTES);
    }
}

fn clean_text(value: &str, limit: usize) -> String {
    value
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .filter(|c| !c.is_control())
        .take(limit)
        .collect()
}

/// Options without empty ones, repeats and overflow, with the original index of each kept one.
fn clean_options(options: &[String]) -> Vec<(usize, String)> {
    let mut kept: Vec<(usize, String)> = Vec::new();
    for (index, option) in options.iter().enumerate() {
        let option = clean_text(option, MAX_OPTION_CHARS);
        if !option.is_empty() && !kept.iter().any(|(_, seen)| *seen == option) {
            kept.push((index, option));
        }
    }
    kept.truncate(MAX_OPTIONS);
    kept
}

fn clean_form_question(question: &FormQuestion) -> Option<FormQuestion> {
    let text = clean_text(&question.text, MAX_QUESTION_CHARS);
    if text.is_empty() {
        return None;
    }
    let options: Vec<String> = match question.kind {
        AnswerKind::Text => Vec::new(),
        AnswerKind::Choice => clean_options(&question.options)
            .into_iter()
            .map(|(_, option)| option)
            .collect(),
    };
    // A choice with fewer than two options is no choice; it is asked as free text.
    let kind = if options.len() < 2 {
        AnswerKind::Text
    } else {
        AnswerKind::Choice
    };
    Some(FormQuestion {
        text,
        options: if kind == AnswerKind::Choice {
            options
        } else {
            Vec::new()
        },
        kind,
        required: question.required,
    })
}

fn clean_quiz_question(question: &QuizQuestion) -> Option<QuizQuestion> {
    let text = clean_text(&question.text, MAX_QUESTION_CHARS);
    let options = clean_options(&question.options);
    // The right answer is found again among the kept options; if it was dropped, the question
    // cannot be graded and is left out.
    let correct = options
        .iter()
        .position(|(original, _)| *original == question.correct)?;
    (!text.is_empty() && options.len() >= 2).then(|| QuizQuestion {
        text,
        options: options.into_iter().map(|(_, option)| option).collect(),
        correct,
    })
}

/// The rule points of the rules text: every line is a point, and a line that starts with a space
/// or a tab continues the point above it.
#[must_use]
pub fn rule_points(rules: &str) -> Vec<String> {
    let mut points: Vec<String> = Vec::new();
    for line in rules.lines() {
        let continues = line.starts_with([' ', '\t']);
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let full = points.len() >= MAX_RULE_POINTS;
        match points.last_mut() {
            Some(last) if continues || full => {
                last.push('\n');
                last.push_str(line);
            }
            _ => points.push(line.to_owned()),
        }
    }
    points
}

/// A question as a viewer sees it: the test's right answer is left out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ShownQuestion {
    /// Question text.
    pub text: String,
    /// Free text or a choice.
    pub kind: AnswerKind,
    /// Options of a choice.
    pub options: Vec<String>,
    /// Must be answered.
    pub required: bool,
}

/// The form questions as a viewer sees them.
#[must_use]
pub fn shown_form(questions: &[FormQuestion]) -> Vec<ShownQuestion> {
    questions
        .iter()
        .map(|question| ShownQuestion {
            text: question.text.clone(),
            kind: question.kind,
            options: question.options.clone(),
            required: question.required,
        })
        .collect()
}

/// The test questions as a viewer sees them: every one is a required choice, without the answer.
#[must_use]
pub fn shown_quiz(questions: &[QuizQuestion]) -> Vec<ShownQuestion> {
    questions
        .iter()
        .map(|question| ShownQuestion {
            text: question.text.clone(),
            kind: AnswerKind::Choice,
            options: question.options.clone(),
            required: true,
        })
        .collect()
}

/// One answer from a viewer: the written text or the index of the chosen option.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Answer {
    /// Written answer.
    pub text: String,
    /// Chosen option.
    pub choice: Option<usize>,
}

/// An answer kept for moderators, with the question as it was asked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeptAnswer {
    /// Question text at the time.
    pub question: String,
    /// The answer in words; empty when skipped.
    pub answer: String,
}

/// Why answers were not accepted.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum AnswerError {
    /// The questions changed while the person was answering.
    #[error("Питання щойно змінилися. Відкрийте їх ще раз.")]
    Changed,
    /// A required question has no answer.
    #[error("Дайте відповідь на питання {0}.")]
    Missing(usize),
    /// A chosen option does not exist.
    #[error("У питанні {0} немає такого варіанта.")]
    NoSuchOption(usize),
}

/// Checks the answers to the form and turns them into what moderators read.
///
/// # Errors
/// Returns which question is unanswered or wrongly answered, or that the form changed.
pub fn check_form(
    questions: &[FormQuestion],
    answers: &[Answer],
) -> Result<Vec<KeptAnswer>, AnswerError> {
    if answers.len() != questions.len() {
        return Err(AnswerError::Changed);
    }
    let mut kept = Vec::with_capacity(questions.len());
    for (number, (question, answer)) in questions.iter().zip(answers).enumerate() {
        let number = number + 1;
        let given = match question.kind {
            AnswerKind::Text => answer
                .text
                .chars()
                .filter(|c| !c.is_control() || *c == '\n')
                .collect::<String>()
                .trim()
                .chars()
                .take(MAX_ANSWER_CHARS)
                .collect::<String>(),
            AnswerKind::Choice => match answer.choice {
                Some(index) => question
                    .options
                    .get(index)
                    .cloned()
                    .ok_or(AnswerError::NoSuchOption(number))?,
                None => String::new(),
            },
        };
        if question.required && given.is_empty() {
            return Err(AnswerError::Missing(number));
        }
        kept.push(KeptAnswer {
            question: question.text.clone(),
            answer: given,
        });
    }
    Ok(kept)
}

/// The outcome of a test.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct QuizResult {
    /// Wrong or missing answers.
    pub mistakes: usize,
    /// Few enough mistakes.
    pub passed: bool,
}

/// Grades a test. A missing answer counts as a mistake; which answers were wrong is not told,
/// so the test cannot be learned by trying.
///
/// # Errors
/// Fails when the questions changed while the person was answering.
pub fn grade_quiz(
    questions: &[QuizQuestion],
    allowed_mistakes: u8,
    chosen: &[Option<usize>],
) -> Result<QuizResult, AnswerError> {
    if chosen.len() != questions.len() {
        return Err(AnswerError::Changed);
    }
    let mistakes = questions
        .iter()
        .zip(chosen)
        .filter(|(question, choice)| **choice != Some(question.correct))
        .count();
    Ok(QuizResult {
        mistakes,
        passed: mistakes <= usize::from(allowed_mistakes),
    })
}

/// The points a person did not agree to, by number from 1.
///
/// # Errors
/// Fails when the rules changed while the person was reading them.
pub fn declined_points(points: &[String], agreed: &[bool]) -> Result<Vec<usize>, AnswerError> {
    if agreed.len() != points.len() {
        return Err(AnswerError::Changed);
    }
    Ok(agreed
        .iter()
        .enumerate()
        .filter(|(_, agreed)| !**agreed)
        .map(|(index, _)| index + 1)
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quiz(text: &str, options: &[&str], correct: usize) -> QuizQuestion {
        QuizQuestion {
            text: text.into(),
            options: options.iter().map(|&option| option.into()).collect(),
            correct,
        }
    }

    #[test]
    fn every_line_is_a_point_and_indented_lines_continue_it() {
        let points = rule_points("1. Без образ.\n   Навіть жартома.\n\n2. Без спойлерів.\n");
        assert_eq!(
            points,
            ["1. Без образ.\nНавіть жартома.", "2. Без спойлерів."]
        );
        assert!(rule_points("  \n\n").is_empty());
    }

    #[test]
    fn a_long_list_of_points_keeps_all_its_text() {
        let rules: Vec<String> = (1..=MAX_RULE_POINTS + 2).map(|n| format!("{n}.")).collect();
        let points = rule_points(&rules.join("\n"));
        assert_eq!(points.len(), MAX_RULE_POINTS);
        assert!(points.last().unwrap().ends_with("31.\n32."));
    }

    #[test]
    fn a_quiz_keeps_its_right_answer_when_empty_options_are_removed() {
        let mut admission = ChatAdmission {
            mode: AdmissionMode::Quiz,
            quiz: vec![quiz(
                "Столиця України?",
                &["", "Львів", " Київ ", "Львів"],
                2,
            )],
            allowed_mistakes: 5,
            ..ChatAdmission::default()
        };
        admission.sanitize();
        assert_eq!(admission.quiz[0].options, ["Львів", "Київ"]);
        assert_eq!(admission.quiz[0].correct, 1);
        assert_eq!(
            admission.allowed_mistakes, 0,
            "one question forgives nothing"
        );
        assert_eq!(admission.mode, AdmissionMode::Quiz);
    }

    #[test]
    fn a_question_whose_right_answer_was_removed_is_left_out() {
        let mut admission = ChatAdmission {
            mode: AdmissionMode::Quiz,
            quiz: vec![quiz("Питання?", &["Так", "   "], 1)],
            ..ChatAdmission::default()
        };
        admission.sanitize();
        assert!(admission.quiz.is_empty());
        assert_eq!(
            admission.mode,
            AdmissionMode::Rules,
            "an empty test would let everybody in"
        );
    }

    #[test]
    fn a_choice_with_one_option_is_asked_as_text() {
        let mut admission = ChatAdmission {
            mode: AdmissionMode::Form,
            form: vec![
                FormQuestion {
                    text: "Звідки ви?".into(),
                    kind: AnswerKind::Choice,
                    options: vec!["Україна".into()],
                    required: true,
                },
                FormQuestion {
                    text: "   ".into(),
                    ..FormQuestion::default()
                },
            ],
            retry_minutes: u32::MAX,
            ..ChatAdmission::default()
        };
        admission.sanitize();
        assert_eq!(admission.form.len(), 1);
        assert_eq!(admission.form[0].kind, AnswerKind::Text);
        assert!(admission.form[0].options.is_empty());
        assert_eq!(admission.retry_minutes, MAX_RETRY_MINUTES);
        assert_eq!(admission.mode, AdmissionMode::Form);
    }

    #[test]
    fn form_answers_are_checked_and_kept_with_their_questions() {
        let questions = vec![
            FormQuestion {
                text: "Як ви дізналися про канал?".into(),
                ..FormQuestion::default()
            },
            FormQuestion {
                text: "Скільки вам років?".into(),
                kind: AnswerKind::Choice,
                options: vec!["До 18".into(), "18 і більше".into()],
                required: true,
            },
            FormQuestion {
                text: "Що ще розповісте?".into(),
                required: false,
                ..FormQuestion::default()
            },
        ];
        let answers = [
            Answer {
                text: "  Від друга \u{7}".into(),
                choice: None,
            },
            Answer {
                text: String::new(),
                choice: Some(1),
            },
            Answer::default(),
        ];
        let kept = check_form(&questions, &answers).unwrap();
        assert_eq!(kept[0].answer, "Від друга");
        assert_eq!(kept[1].answer, "18 і більше");
        assert_eq!(kept[2].answer, "");
        assert_eq!(kept[1].question, "Скільки вам років?");

        let mut missing = answers.clone();
        missing[1].choice = None;
        assert_eq!(
            check_form(&questions, &missing),
            Err(AnswerError::Missing(2))
        );
        let mut wrong = answers.clone();
        wrong[1].choice = Some(7);
        assert_eq!(
            check_form(&questions, &wrong),
            Err(AnswerError::NoSuchOption(2))
        );
        assert_eq!(
            check_form(&questions, &answers[..2]),
            Err(AnswerError::Changed)
        );
    }

    #[test]
    fn the_quiz_counts_wrong_and_missing_answers() {
        let questions = vec![
            quiz("1?", &["а", "б"], 0),
            quiz("2?", &["а", "б"], 1),
            quiz("3?", &["а", "б"], 1),
        ];
        let all_right = grade_quiz(&questions, 0, &[Some(0), Some(1), Some(1)]).unwrap();
        assert_eq!(
            all_right,
            QuizResult {
                mistakes: 0,
                passed: true
            }
        );
        let two_wrong = grade_quiz(&questions, 1, &[Some(1), None, Some(1)]).unwrap();
        assert_eq!(two_wrong.mistakes, 2);
        assert!(!two_wrong.passed);
        assert!(
            grade_quiz(&questions, 2, &[Some(1), None, Some(1)])
                .unwrap()
                .passed
        );
        assert_eq!(
            grade_quiz(&questions, 0, &[Some(0)]),
            Err(AnswerError::Changed)
        );
    }

    #[test]
    fn declined_points_are_numbered_from_one() {
        let points = vec!["a".to_owned(), "b".to_owned(), "c".to_owned()];
        assert_eq!(declined_points(&points, &[true, false, true]), Ok(vec![2]));
        assert_eq!(declined_points(&points, &[true; 3]), Ok(vec![]));
        assert_eq!(declined_points(&points, &[true]), Err(AnswerError::Changed));
    }

    #[test]
    fn viewers_never_see_the_right_answer() {
        let shown = serde_json::to_string(&shown_quiz(&[quiz("1?", &["а", "б"], 1)])).unwrap();
        assert!(!shown.contains("correct"), "{shown}");
    }
}
