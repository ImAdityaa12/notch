//! Which service a call in a browser is on, from the titles of the browser's
//! windows. A title is only the page in front, and services change theirs, so
//! not knowing is normal: then the person is asked.

/// A service for calls, as the island names it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Site {
    pub name: &'static str,
    /// A call there is a meeting. Otherwise it may be friends.
    pub meeting: bool,
}

/// The likeliest one among these windows. A meeting counts before a chat, which
/// is open all day.
pub fn find(titles: &[String]) -> Option<Site> {
    let all = || titles.iter().filter_map(|t| of(t));
    all().find(|s| s.meeting).or_else(|| all().next())
}

fn of(title: &str) -> Option<Site> {
    let title = title.to_lowercase();
    // "(3) Discord", and the dot or the picture some put before the name.
    let start = title.trim_start_matches(|c: char| !c.is_alphabetic());
    let meeting = |name| Some(Site { name, meeting: true });
    // "Meet - abc-defg-hij", "Meet: abc-defg-hij" or "Meet - Weekly sync". The
    // page before a call is "Google Meet", and "Meet the team" is any page.
    let call = start.strip_prefix("meet").map(str::trim_start);
    if call.is_some_and(|rest| rest.starts_with(['-', '\u{2013}', '\u{2014}', ':'])) {
        return meeting("Google Meet");
    }
    // Not "Launch Meeting - Zoom", which stays open once Zoom itself runs.
    if start.starts_with("zoom meeting") || start.starts_with("zoom webinar") {
        return meeting("Zoom");
    }
    if title.contains("| microsoft teams") && title.contains("meeting") {
        return meeting("Teams");
    }
    // Slack is also open for its messages.
    if title.contains("slack") && title.contains("huddle") {
        return meeting("Slack");
    }
    // "Discord | #general | Friends", or "@Mira - Discord" as its app has it.
    let rest = start.strip_prefix("discord").map(str::trim_start);
    let discord = rest.is_some_and(|r| r.starts_with('|')) || title.split(" - ").any(|part| part == "discord");
    discord.then_some(Site { name: "Discord", meeting: false })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(titles: &[&str]) -> Option<&'static str> {
        find(&titles.iter().map(|t| t.to_string()).collect::<Vec<_>>()).map(|s| s.name)
    }

    #[test]
    fn a_meeting_is_known_by_its_title() {
        for meet in ["Meet - abc-defg-hij - Google Chrome", "Meet \u{2013} Weekly sync", "Meet: abc-defg-hij - Brave", "\u{1f534} Meet - abc-defg-hij"] {
            assert_eq!(name(&[meet]), Some("Google Meet"), "{meet}");
        }
        assert_eq!(name(&["Zoom Meeting - Google Chrome"]), Some("Zoom"));
        assert_eq!(name(&["Meeting with Mira | Microsoft Teams - Google Chrome"]), Some("Teams"));
        assert_eq!(name(&["Huddle: general - Acme - Slack"]), Some("Slack"));
        for other in [
            "Google Meet - Google Chrome",
            "Meet the team - Acme",
            "Meeting rooms - Acme",
            "Launch Meeting - Zoom - Google Chrome",
            "general (Channel) - Acme - Slack",
            "Chat | Microsoft Teams",
            "Discord bots: a list",
            "WhatsApp",
            "",
        ] {
            assert_eq!(name(&[other]), None, "{other}");
        }
    }

    #[test]
    fn a_meeting_counts_before_friends() {
        let discord = "(3) Discord | #general | Friends - Google Chrome";
        assert_eq!(find(&[discord.to_string()]), Some(Site { name: "Discord", meeting: false }));
        assert_eq!(name(&["@Mira - Discord - Google Chrome"]), Some("Discord"));
        assert_eq!(name(&["YouTube", discord, "Meet - abc-defg-hij"]), Some("Google Meet"));
    }
}
