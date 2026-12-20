//! The list of first things an owner sets up, ticked off from the real state of the server.
//!
//! Nothing here is stored: a step is done when the thing it asks for exists, so a tick cannot
//! disagree with what the site actually does. Only what the site cannot work without is required;
//! everything that merely makes it nicer is optional, so a fresh site is not «unfinished» for
//! lack of a banner (the simplicity rule of `AGENTS.md`).

use serde::Serialize;

/// What the server knows about its own setup.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Facts {
    /// The second sign-in factor is on.
    pub two_factor: bool,
    /// The channel has a name of its own.
    pub channel_named: bool,
    /// A channel picture was uploaded.
    pub has_avatar: bool,
    /// A channel banner was uploaded.
    pub has_banner: bool,
    /// OBS is sending video now or has done so before.
    pub obs_seen: bool,
    /// Sign-in services that have keys, without the YouTube bot.
    pub login_services: usize,
    /// The Twitch bot account is linked.
    pub twitch_bot: bool,
    /// The streamer's Twitch channel is linked.
    pub twitch_channel: bool,
    /// The YouTube bot account is linked.
    pub youtube_bot: bool,
    /// Emoji on the site.
    pub emotes: usize,
    /// The site uses something other than the default look.
    pub look_chosen: bool,
}

/// One line of the list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Step {
    /// Stable name the page uses to find the text and the section.
    pub id: &'static str,
    /// The thing exists.
    pub done: bool,
    /// The site works without it.
    pub optional: bool,
    /// Parts finished, for steps made of several parts.
    pub have: usize,
    /// Parts needed.
    pub need: usize,
}

fn step(id: &'static str, optional: bool, have: usize, need: usize) -> Step {
    Step {
        id,
        done: have >= need,
        optional,
        have,
        need,
    }
}

/// Builds the list in the order an owner should go through it.
#[must_use]
pub fn build(facts: &Facts) -> Vec<Step> {
    let pictures = usize::from(facts.has_avatar) + usize::from(facts.has_banner);
    // Twitch needs the bot and the streamer's channel; YouTube needs its bot.
    let twitch = usize::from(facts.twitch_bot) + usize::from(facts.twitch_channel);
    vec![
        step("two_factor", false, usize::from(facts.two_factor), 1),
        step("channel", false, usize::from(facts.channel_named), 1),
        step("obs", false, usize::from(facts.obs_seen), 1),
        step("pictures", true, pictures, 2),
        step("viewer_login", true, facts.login_services.min(1), 1),
        step("twitch", true, twitch, 2),
        step("youtube", true, usize::from(facts.youtube_bot), 1),
        step("emotes", true, facts.emotes.min(1), 1),
        step("look", true, usize::from(facts.look_chosen), 1),
    ]
}

/// Steps the site really needs and that are still open.
#[must_use]
pub fn required_left(steps: &[Step]) -> usize {
    steps
        .iter()
        .filter(|step| !step.optional && !step.done)
        .count()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn find<'a>(steps: &'a [Step], id: &str) -> &'a Step {
        steps.iter().find(|step| step.id == id).unwrap()
    }

    #[test]
    fn a_new_server_has_everything_ahead_in_the_planned_order() {
        let steps = build(&Facts::default());
        let order: Vec<&str> = steps.iter().map(|step| step.id).collect();
        assert_eq!(
            order,
            [
                "two_factor",
                "channel",
                "obs",
                "pictures",
                "viewer_login",
                "twitch",
                "youtube",
                "emotes",
                "look"
            ]
        );
        assert!(steps.iter().all(|step| !step.done));
        assert_eq!(required_left(&steps), 3);
    }

    #[test]
    fn a_name_is_enough_for_the_channel_and_the_pictures_count_apart() {
        let named = Facts {
            channel_named: true,
            ..Facts::default()
        };
        let steps = build(&named);
        assert!(
            find(&steps, "channel").done,
            "the site works without pictures"
        );
        let pictures = find(&steps, "pictures");
        assert!(pictures.optional);
        assert_eq!((pictures.have, pictures.need, pictures.done), (0, 2, false));
        let with_avatar = Facts {
            has_avatar: true,
            ..named
        };
        let pictures = find(&build(&with_avatar), "pictures").clone();
        assert_eq!((pictures.have, pictures.done), (1, false));
        let with_both = Facts {
            has_banner: true,
            ..with_avatar
        };
        assert!(find(&build(&with_both), "pictures").done);
    }

    #[test]
    fn twitch_and_youtube_are_separate_steps() {
        let half_of_twitch = Facts {
            twitch_bot: true,
            ..Facts::default()
        };
        let steps = build(&half_of_twitch);
        assert_eq!(find(&steps, "twitch").have, 1);
        assert!(!find(&steps, "twitch").done);
        assert!(!find(&steps, "youtube").done);
        let all_of_twitch = Facts {
            twitch_channel: true,
            ..half_of_twitch
        };
        let steps = build(&all_of_twitch);
        assert!(find(&steps, "twitch").done);
        assert!(
            !find(&steps, "youtube").done,
            "one platform does not stand for the other"
        );
        let youtube = Facts {
            youtube_bot: true,
            ..Facts::default()
        };
        let steps = build(&youtube);
        assert!(find(&steps, "youtube").done);
        assert!(!find(&steps, "twitch").done);
    }

    #[test]
    fn counters_above_one_do_not_overflow_the_progress() {
        let facts = Facts {
            login_services: 4,
            emotes: 498,
            ..Facts::default()
        };
        let steps = build(&facts);
        for id in ["viewer_login", "emotes"] {
            let step = find(&steps, id);
            assert_eq!((step.have, step.need, step.done), (1, 1, true), "{id}");
        }
    }

    #[test]
    fn optional_steps_never_hold_the_site_back() {
        let facts = Facts {
            two_factor: true,
            channel_named: true,
            obs_seen: true,
            ..Facts::default()
        };
        assert_eq!(
            required_left(&build(&facts)),
            0,
            "no avatar, banner, emoji or platform is needed for the site to work"
        );
    }
}
