//! What changed in every version, newest first. A new version starts here: a test compares the top with Cargo.toml.

/// Version, date, changes. Every change is one line, so it has to stay short.
pub const NOTES: &[(&str, &str, &[&str])] = &[
    ("1.7", "30 December 2026", &[
        "Live games mark who plays together, with their win rate as a duo",
        "Teammates on every profile: who they play with, and how it goes with and without them",
    ]),
    ("1.6", "29 December 2026", &[
        "Both teams mirror each other everywhere, with the icon of the role between opponents",
        "Clicking a player opens their profile. The middle of a row unfolds the numbers of that match",
        "A button on every profile reads it again",
        "Live games point out who is off-role, a one-trick, off their one-trick or new to a champion",
        "Live games show the level of the account instead of the champion",
        "Shorter settings, and these notes",
    ]),
    ("1.5", "29 December 2026", &[
        "The gold column of the scoreboard is on the side of your own team",
        "Shift+Tab opens and closes in every game",
    ]),
    ("1.4", "28 December 2026", &[
        "Shift+Tab shows both teams on top of the game",
        "The analysis of a match opens by itself when the game is over",
        "Your profile is always one click away in the title bar, and Back leads to where you came from",
    ]),
    ("1.3", "28 December 2026", &[
        "Gold differences on the scoreboard of the game",
        "The strip sits below the timers of the game",
    ]),
    ("1.2", "27 December 2026", &["Settings show the search for updates, and opening the window looks for one too"]),
    ("1.1", "27 December 2026", &["A list of all champions with their roles, and tier lists for every rank"]),
    ("1.0", "27 December 2026", &["The first release, with a setup that keeps itself up to date"]),
];

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn this_version_has_notes_that_fit() {
        assert_eq!(NOTES[0].0, crate::update::version());
        assert!(NOTES.iter().flat_map(|n| n.2).all(|l| l.len() <= 100));
    }
}
