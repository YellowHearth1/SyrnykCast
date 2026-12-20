//! Display-name rules. A name is decoration, never proof of who someone is.

use crate::filter::normalize::skeleton;
use thiserror::Error;

/// Shortest allowed display name, in characters.
pub const MIN_NAME_CHARS: usize = 2;
/// Longest allowed display name, in characters.
pub const MAX_NAME_CHARS: usize = 32;

/// Why a display name was refused.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum NameError {
    /// The name is shorter or longer than allowed.
    #[error("the name must be {MIN_NAME_CHARS}-{MAX_NAME_CHARS} characters long")]
    Length,
    /// The name contains control, invisible or reserved characters.
    #[error("the name contains characters that are not allowed")]
    Characters,
}

/// Trims a proposed display name and refuses anything that could fake another identity.
///
/// # Errors
/// Returns [`NameError`] when the name has the wrong length or forbidden characters.
pub fn clean_display_name(name: &str) -> Result<String, NameError> {
    let name = name.trim();
    let length = name.chars().count();
    if !(MIN_NAME_CHARS..=MAX_NAME_CHARS).contains(&length) {
        return Err(NameError::Length);
    }
    let forbidden = |c: char| {
        c.is_control() || crate::filter::normalize::is_invisible(c) || matches!(c, '@' | '<' | '>')
    };
    if name.chars().any(forbidden) {
        return Err(NameError::Characters);
    }
    Ok(name.to_owned())
}

/// Key that is equal for names a reader could mistake for each other.
///
/// «Олена», «ОЛЕНА» and a version with Latin look-alike letters all share one key, so a second
/// person cannot take a name that merely looks like an existing one.
#[must_use]
pub fn display_name_key(name: &str) -> String {
    skeleton(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookalike_names_share_a_key() {
        // The second name mixes Latin letters a, e, o into Cyrillic.
        assert_eq!(display_name_key("Олена"), display_name_key("OЛeнa"));
        assert_eq!(display_name_key("Олена"), display_name_key("ОЛЕНА"));
        assert_ne!(display_name_key("Олена"), display_name_key("Тарас"));
    }

    #[test]
    fn invisible_characters_are_refused() {
        assert_eq!(
            clean_display_name("Оле\u{200B}на"),
            Err(NameError::Characters)
        );
        assert_eq!(clean_display_name("@admin"), Err(NameError::Characters));
        assert_eq!(clean_display_name("а"), Err(NameError::Length));
        assert_eq!(clean_display_name("  Тарас  ").as_deref(), Ok("Тарас"));
    }
}
