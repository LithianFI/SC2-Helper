//! Replays store names as SC2's markup: `&lt;Clan&gt;<sp/>Name`.

const CLAN_SEPARATOR: &str = "<sp/>";

/// Splits a replay player name into `(name, clan_tag)` and undoes the markup escaping.
pub fn split_player_name(raw: &str) -> (String, Option<String>) {
    match raw.split_once(CLAN_SEPARATOR) {
        Some((clan, name)) => {
            let clan = unescape(clan);
            let clan = clan.trim_start_matches('<').trim_end_matches('>');
            (unescape(name), Some(clan.to_owned()))
        }
        None => (unescape(raw), None),
    }
}

fn unescape(text: &str) -> String {
    // `&amp;` last so an escaped "&lt;" (written "&amp;lt;") is not unescaped twice.
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_clan_tag() {
        assert_eq!(
            split_player_name("&lt;lMMl&gt;<sp/>Lithian"),
            ("Lithian".to_owned(), Some("lMMl".to_owned()))
        );
    }

    #[test]
    fn name_without_clan() {
        assert_eq!(split_player_name("ҒƸǺƮŨŖÉ"), ("ҒƸǺƮŨŖÉ".to_owned(), None));
        assert_eq!(
            split_player_name("A.I. 1 (Very Easy)"),
            ("A.I. 1 (Very Easy)".to_owned(), None)
        );
    }

    #[test]
    fn ampersand_is_unescaped_once() {
        assert_eq!(split_player_name("a&amp;lt;b").0, "a&lt;b");
    }
}
