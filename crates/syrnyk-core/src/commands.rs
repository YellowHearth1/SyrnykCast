//! Chat commands such as `!гра`: someone writes the command in any chat, and the bot answers in
//! that same chat. The streamer edits the list; the answer is a template with a few variables.
//!
//! Everything a command answers with still passes the word filter of the platform it goes to, and
//! the name of the person is written out only when it is clean (see `relay::clean_name`).

use crate::chat::Platform;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use thiserror::Error;

/// What starts a command.
pub const PREFIX: char = '!';
/// Most commands one channel keeps.
pub const MAX_COMMANDS: usize = 100;
/// Longest command name, without the `!`.
pub const MAX_NAME_CHARS: usize = 24;
/// Longest answer template.
pub const MAX_RESPONSE_CHARS: usize = 400;
/// Longest text after the command that `{args}` repeats.
pub const MAX_ARGS_CHARS: usize = 100;
/// Longest pause between two uses of one command.
pub const MAX_COOLDOWN_SECONDS: u32 = 3_600;
/// Most other names of one command.
pub const MAX_ALIASES: usize = 5;

/// Variables an answer may use.
pub const VARIABLES: &[&str] = &[
    "user", "game", "title", "uptime", "site", "count", "args", "commands", "quote", "addquote",
];

/// Who may use a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Audience {
    /// Anybody in the chat.
    #[default]
    Everyone,
    /// The streamer and moderators.
    Moderators,
}

/// One command of the list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Command {
    /// Name without `!`, in lower case: `гра`.
    pub name: String,
    /// Other names that do the same: `game`.
    pub aliases: Vec<String>,
    /// Answer with variables: `Зараз граємо: {game}`.
    pub response: String,
    /// Switched on.
    pub enabled: bool,
    /// Who may use it.
    pub audience: Audience,
    /// Seconds before the command answers again in the same chat.
    pub cooldown_seconds: u32,
    /// Chats where it works; empty means all of them.
    pub platforms: Vec<Platform>,
}

impl Default for Command {
    fn default() -> Self {
        Self {
            name: String::new(),
            aliases: Vec::new(),
            response: String::new(),
            enabled: true,
            audience: Audience::Everyone,
            cooldown_seconds: 10,
            platforms: Vec::new(),
        }
    }
}

impl Command {
    /// Whether this command answers to `name`.
    #[must_use]
    pub fn answers_to(&self, name: &str) -> bool {
        self.name == name || self.aliases.iter().any(|alias| alias == name)
    }

    /// Whether it works in this chat.
    #[must_use]
    pub fn works_on(&self, platform: Platform) -> bool {
        self.platforms.is_empty() || self.platforms.contains(&platform)
    }
}

/// Why a command list cannot be saved; the text is shown to the streamer.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum CommandError {
    /// Too many commands.
    #[error("Можна мати щонайбільше {MAX_COMMANDS} команд.")]
    TooMany,
    /// A name is empty, too long or has characters other than letters, digits and `_`.
    #[error(
        "Назва команди «{0}» має складатися з літер, цифр або _, до {MAX_NAME_CHARS} знаків, без «!»."
    )]
    BadName(String),
    /// Two commands answer to the same name.
    #[error("Назва «{0}» уже зайнята іншою командою.")]
    Taken(String),
    /// The answer is empty or too long.
    #[error("Відповідь команди «{0}» порожня або довша за {MAX_RESPONSE_CHARS} знаків.")]
    BadResponse(String),
    /// The answer uses a variable that does not exist.
    #[error("У відповіді команди «{0}» невідома змінна {{{1}}}.")]
    UnknownVariable(String, String),
    /// Too many other names.
    #[error("У команди «{0}» щонайбільше {MAX_ALIASES} інших назв.")]
    TooManyAliases(String),
}

fn clean_name(name: &str) -> String {
    name.trim().trim_start_matches(PREFIX).to_lowercase()
}

fn valid_name(name: &str) -> bool {
    let count = name.chars().count();
    (1..=MAX_NAME_CHARS).contains(&count) && name.chars().all(|c| c.is_alphanumeric() || c == '_')
}

/// Names of the variables a template uses, in order.
#[must_use]
pub fn variables(template: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else { break };
        let name = &after[..close];
        if !name.is_empty() && name.chars().all(|c| c.is_ascii_lowercase()) {
            found.push(name);
        }
        rest = &after[close + 1..];
    }
    found
}

/// Checks and tidies a command list before it is stored: names in lower case without `!`, no
/// name used twice, answers of sensible length with known variables, pauses in range.
///
/// # Errors
/// Returns the first problem found, worded for the streamer.
pub fn normalize(list: Vec<Command>) -> Result<Vec<Command>, CommandError> {
    if list.len() > MAX_COMMANDS {
        return Err(CommandError::TooMany);
    }
    let mut taken = HashSet::new();
    let mut tidy = Vec::with_capacity(list.len());
    for mut command in list {
        command.name = clean_name(&command.name);
        if !valid_name(&command.name) {
            return Err(CommandError::BadName(command.name));
        }
        let mut aliases = Vec::new();
        for alias in command.aliases.iter().map(|alias| clean_name(alias)) {
            if alias.is_empty() || alias == command.name || aliases.contains(&alias) {
                continue;
            }
            if !valid_name(&alias) {
                return Err(CommandError::BadName(alias));
            }
            aliases.push(alias);
        }
        if aliases.len() > MAX_ALIASES {
            return Err(CommandError::TooManyAliases(command.name));
        }
        command.aliases = aliases;
        for name in std::iter::once(&command.name).chain(&command.aliases) {
            if !taken.insert(name.clone()) {
                return Err(CommandError::Taken(name.clone()));
            }
        }
        command.response = command.response.trim().to_owned();
        if command.response.is_empty() || command.response.chars().count() > MAX_RESPONSE_CHARS {
            return Err(CommandError::BadResponse(command.name));
        }
        if let Some(unknown) = variables(&command.response)
            .into_iter()
            .find(|name| !VARIABLES.contains(name))
        {
            return Err(CommandError::UnknownVariable(
                command.name,
                unknown.to_owned(),
            ));
        }
        command.cooldown_seconds = command.cooldown_seconds.min(MAX_COOLDOWN_SECONDS);
        command.platforms.dedup();
        tidy.push(command);
    }
    Ok(tidy)
}

/// The command a chat message starts with: its name in lower case and the text after it.
/// `None` for ordinary messages.
#[must_use]
pub fn parse(text: &str) -> Option<(String, String)> {
    let text = text.trim_start();
    let rest = text.strip_prefix(PREFIX)?;
    let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
    let name = rest[..end].to_lowercase();
    if !valid_name(&name) {
        return None;
    }
    let args: String = rest[end..].trim().chars().take(MAX_ARGS_CHARS).collect();
    Some((name, args))
}

/// The enabled command a message calls in this chat, with the text after it.
#[must_use]
pub fn find<'a>(
    commands: &'a [Command],
    text: &str,
    platform: Platform,
) -> Option<(&'a Command, String)> {
    let (name, args) = parse(text)?;
    commands
        .iter()
        .find(|command| command.enabled && command.works_on(platform) && command.answers_to(&name))
        .map(|command| (command, args))
}

/// What the variables stand for at the moment of the answer.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Context {
    /// Name of the person who wrote the command, already checked by the word filter.
    pub user: String,
    /// Current game or category.
    pub game: String,
    /// Title of the stream.
    pub title: String,
    /// Milliseconds on air, when live.
    pub uptime_ms: Option<u64>,
    /// Address of the site.
    pub site: String,
    /// How many times the command has been used, this time included.
    pub count: u64,
    /// Text after the command.
    pub args: String,
    /// The commands everybody can use, written out: `!гра, !сайт`.
    pub commands: String,
    /// A quote of the channel (`syrnyk_core::quotes::answer`): the one whose number follows the
    /// command, or a random one.
    pub quote: String,
    /// Number of the quote the command has just saved from the text after it.
    pub added_quote: String,
}

/// «1 год 5 хв», «12 хв», «менше хвилини».
#[must_use]
pub fn uptime_text(ms: u64) -> String {
    let minutes = ms / 60_000;
    let (hours, minutes) = (minutes / 60, minutes % 60);
    match (hours, minutes) {
        (0, 0) => "менше хвилини".to_owned(),
        (0, minutes) => format!("{minutes}\u{a0}хв"),
        (hours, 0) => format!("{hours}\u{a0}год"),
        (hours, minutes) => format!("{hours}\u{a0}год {minutes}\u{a0}хв"),
    }
}

/// What a command about the length of the stream answers while there is none: «Етер триває
/// {uptime}» cannot be finished sensibly then.
pub const NOT_LIVE: &str = "Етер зараз не йде.";

/// The answer with its variables filled in.
#[must_use]
pub fn render(template: &str, context: &Context) -> String {
    let Some(uptime) = context.uptime_ms.map(uptime_text) else {
        if variables(template).contains(&"uptime") {
            return NOT_LIVE.to_owned();
        }
        return fill(template, context, "");
    };
    fill(template, context, &uptime)
}

fn fill(template: &str, context: &Context, uptime: &str) -> String {
    let game = if context.game.is_empty() {
        "гру ще не вибрано"
    } else {
        &context.game
    };
    let values: [(&str, &str); 10] = [
        ("user", &context.user),
        ("game", game),
        ("title", &context.title),
        ("uptime", uptime),
        ("site", &context.site),
        ("count", &context.count.to_string()),
        ("args", &context.args),
        ("commands", &context.commands),
        ("quote", &context.quote),
        ("addquote", &context.added_quote),
    ];
    let mut text = template.to_owned();
    for (name, value) in values {
        text = text.replace(&format!("{{{name}}}"), value);
    }
    text.trim().to_owned()
}

/// A command as the clickable menu on the site shows it (В-480): pressing it
/// writes the command into the chat as if the viewer had typed it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MenuEntry {
    /// Name without `!`.
    pub name: String,
    /// Other names.
    pub aliases: Vec<String>,
    /// The answer with every variable shown as «…», so the viewer sees what to expect.
    pub preview: String,
    /// The answer uses `{args}` or `{addquote}`, so the viewer writes something after the command.
    pub takes_text: bool,
    /// Only the streamer and moderators may use it.
    pub moderators: bool,
}

/// The enabled commands that work on the site, as the menu shows them; moderators' commands only
/// for the team.
#[must_use]
pub fn menu(commands: &[Command], team: bool) -> Vec<MenuEntry> {
    commands
        .iter()
        .filter(|command| command.enabled && command.works_on(Platform::SyrnykCast))
        .filter(|command| team || command.audience == Audience::Everyone)
        .map(|command| {
            let mut preview = String::new();
            let mut rest = command.response.as_str();
            while let Some(open) = rest.find('{') {
                preview.push_str(&rest[..open]);
                match rest[open..].find('}') {
                    Some(close) => {
                        preview.push('…');
                        rest = &rest[open + close + 1..];
                    }
                    None => {
                        preview.push_str(&rest[open..]);
                        rest = "";
                    }
                }
            }
            preview.push_str(rest);
            MenuEntry {
                name: command.name.clone(),
                aliases: command.aliases.clone(),
                preview,
                takes_text: variables(&command.response)
                    .iter()
                    .any(|name| ["args", "addquote"].contains(name)),
                moderators: command.audience == Audience::Moderators,
            }
        })
        .collect()
}

/// The list a new channel starts with.
#[must_use]
pub fn defaults() -> Vec<Command> {
    let command = |name: &str, aliases: &[&str], response: &str| Command {
        name: name.to_owned(),
        aliases: aliases.iter().map(|alias| (*alias).to_owned()).collect(),
        response: response.to_owned(),
        ..Command::default()
    };
    vec![
        command("гра", &["game"], "Зараз граємо: {game}"),
        command("етер", &["uptime", "аптайм"], "Етер триває {uptime}."),
        command("сайт", &["site"], "Сайт каналу: {site}"),
        command("команди", &["commands"], "Команди: {commands}"),
        command("цитата", &["quote"], "{quote}"),
        Command {
            audience: Audience::Moderators,
            cooldown_seconds: 0,
            ..command(
                "додати_цитату",
                &["addquote"],
                "Цитату #{addquote} збережено.",
            )
        },
    ]
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_shows_what_a_viewer_may_press() {
        let mut list = defaults();
        list.push(Command {
            name: "so".into(),
            response: "Загляньте до {args}!".into(),
            audience: Audience::Moderators,
            ..Command::default()
        });
        list.push(Command {
            name: "тихо".into(),
            response: "Тсс".into(),
            enabled: false,
            ..Command::default()
        });
        list.push(Command {
            name: "твіч".into(),
            response: "Лише на Twitch".into(),
            platforms: vec![Platform::Twitch],
            ..Command::default()
        });
        let viewers = menu(&list, false);
        assert_eq!(viewers.len(), 5, "the defaults for everyone only");
        assert_eq!(viewers[0].name, "гра");
        assert_eq!(viewers[0].preview, "Зараз граємо: …");
        assert!(!viewers[0].takes_text);
        let team = menu(&list, true);
        let shout = team.iter().find(|entry| entry.name == "so").unwrap();
        assert!(shout.takes_text && shout.moderators);
        assert_eq!(shout.preview, "Загляньте до …!");
    }

    #[test]
    fn commands_are_found_in_any_case_with_the_text_after_them() {
        assert_eq!(parse("!гра"), Some(("гра".into(), String::new())));
        assert_eq!(
            parse("  !ГРА зараз?"),
            Some(("гра".into(), "зараз?".into()))
        );
        assert_eq!(
            parse("!so   Сусід_канал  "),
            Some(("so".into(), "Сусід_канал".into()))
        );
        for ordinary in ["гра", "привіт !гра", "!", "! гра", "!гра-нова", "!😀"]
        {
            assert_eq!(parse(ordinary), None, "{ordinary}");
        }
        let list = defaults();
        let (command, _) = find(&list, "!GAME", Platform::Twitch).unwrap();
        assert_eq!(command.name, "гра");
        assert!(find(&list, "!невідома", Platform::Twitch).is_none());
    }

    #[test]
    fn a_command_works_only_where_and_while_it_is_switched_on() {
        let mut list = defaults();
        list[0].platforms = vec![Platform::YouTube];
        assert!(find(&list, "!гра", Platform::Twitch).is_none());
        assert!(find(&list, "!гра", Platform::YouTube).is_some());
        list[0].enabled = false;
        assert!(find(&list, "!гра", Platform::YouTube).is_none());
    }

    #[test]
    fn variables_are_filled_in() {
        let context = Context {
            user: "Олена".into(),
            game: "Hitman".into(),
            title: "Тихий вечір".into(),
            uptime_ms: Some(65 * 60_000),
            site: "https://syrnyk.example".into(),
            count: 3,
            args: "привіт".into(),
            commands: "!гра, !сайт".into(),
            quote: "#1: «Так»".into(),
            added_quote: "2".into(),
        };
        assert_eq!(
            render(
                "{user} питає: {game} · {uptime} · {count} · {args}",
                &context
            ),
            "Олена питає: Hitman · 1\u{a0}год 5\u{a0}хв · 3 · привіт"
        );
        assert_eq!(render("{quote} · #{addquote}", &context), "#1: «Так» · #2");
        assert_eq!(render("{game}", &Context::default()), "гру ще не вибрано");
        assert_eq!(
            render("Етер триває {uptime}.", &Context::default()),
            NOT_LIVE
        );
        assert_eq!(uptime_text(30_000), "менше хвилини");
        assert_eq!(uptime_text(12 * 60_000), "12\u{a0}хв");
        assert_eq!(uptime_text(2 * 3_600_000), "2\u{a0}год");
    }

    #[test]
    fn the_list_is_checked_before_it_is_saved() {
        let tidy = normalize(vec![Command {
            name: "!Гра".into(),
            aliases: vec!["GAME".into(), "гра".into(), "game".into()],
            response: "  {game}  ".into(),
            cooldown_seconds: 99_999,
            ..Command::default()
        }])
        .unwrap();
        assert_eq!(tidy[0].name, "гра");
        assert_eq!(tidy[0].aliases, ["game"]);
        assert_eq!(tidy[0].response, "{game}");
        assert_eq!(tidy[0].cooldown_seconds, MAX_COOLDOWN_SECONDS);
        let with = |name: &str, response: &str| Command {
            name: name.into(),
            response: response.into(),
            ..Command::default()
        };
        assert_eq!(
            normalize(vec![with("гра нова", "x")]),
            Err(CommandError::BadName("гра нова".into()))
        );
        assert_eq!(
            normalize(vec![with("гра", "x"), with("ГРА", "y")]),
            Err(CommandError::Taken("гра".into()))
        );
        assert_eq!(
            normalize(vec![with("гра", "  ")]),
            Err(CommandError::BadResponse("гра".into()))
        );
        assert_eq!(
            normalize(vec![with("гра", "{password}")]),
            Err(CommandError::UnknownVariable(
                "гра".into(),
                "password".into()
            ))
        );
        assert!(normalize(defaults()).is_ok());
    }

    proptest::proptest! {
        #![proptest_config(proptest::prelude::ProptestConfig::with_cases(3000))]

        /// Whatever a viewer types, a command found in it has a valid name and bounded text
        /// (В-714 fuzzing of chat messages).
        #[test]
        fn any_message_gives_a_bounded_command(text in "[ !a-zA-Zа-яІЇ_0-9\n\u{301}\u{130}]{0,200}|\\PC{0,200}") {
            if let Some((name, args)) = parse(&text) {
                proptest::prop_assert!(valid_name(&name), "{name:?}");
                proptest::prop_assert_eq!(name.to_lowercase(), name.clone());
                proptest::prop_assert!(args.chars().count() <= MAX_ARGS_CHARS);
                proptest::prop_assert_eq!(args.trim_start(), args.as_str());
            }
        }
    }
}
