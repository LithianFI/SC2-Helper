//! What a build step's cue says: its `say`, else a short form of its text, the way players
//! call things ("Core", not "Cybernetics Core"). Cues due together are joined into one phrase.

use crate::builds::split_count;

/// Spoken names by the name with spaces and case left out, as the checker compares names.
/// Both replay and in-game names are keyed where they differ.
const SHORT_NAMES: &[(&str, &str)] = &[
    // Protoss
    ("assimilator", "Gas"),
    ("assimilatorrich", "Gas"),
    ("gateway", "Gate"),
    ("cyberneticscore", "Core"),
    ("roboticsfacility", "Robo"),
    ("roboticsbay", "Robo Bay"),
    ("twilightcouncil", "Twilight"),
    ("templararchive", "Archives"),
    ("templararchives", "Archives"),
    ("photoncannon", "Cannon"),
    ("shieldbattery", "Battery"),
    ("warpgateresearch", "Warp Gate"),
    ("warpprism", "Prism"),
    ("blinktech", "Blink"),
    ("adeptpiercingattack", "Glaives"),
    ("resonatingglaives", "Glaives"),
    ("psistormtech", "Storm"),
    ("psionicstorm", "Storm"),
    ("darktemplarblinkupgrade", "Shadow Stride"),
    ("extendedthermallance", "Thermal Lance"),
    // Terran
    ("supplydepot", "Depot"),
    ("refinery", "Gas"),
    ("refineryrich", "Gas"),
    ("commandcenter", "Command Center"),
    ("barracks", "Rax"),
    ("barracksreactor", "Rax Reactor"),
    ("barrackstechlab", "Rax Tech Lab"),
    ("engineeringbay", "E-Bay"),
    ("orbitalcommand", "Orbital"),
    ("planetaryfortress", "Planetary"),
    ("stimpack", "Stim"),
    ("punishergrenades", "Concussive"),
    ("concussiveshells", "Concussive"),
    // Zerg
    ("extractor", "Gas"),
    ("extractorrich", "Gas"),
    ("hatchery", "Hatch"),
    ("spawningpool", "Pool"),
    ("evolutionchamber", "Evo"),
    ("banelingnest", "Bane Nest"),
    ("hydraliskden", "Hydra Den"),
    ("infestationpit", "Pit"),
    ("zerglingmovementspeed", "Ling Speed"),
    ("metabolicboost", "Ling Speed"),
    ("zerglingattackspeed", "Adrenal"),
    ("adrenalglands", "Adrenal"),
    ("overlordspeed", "Overlord Speed"),
    ("pneumatizedcarapace", "Overlord Speed"),
    ("glialreconstitution", "Roach Speed"),
];

/// Upgrades are named "Protoss Ground Weapons Level 1"; spoken "Ground Weapons 1".
const RACE_PREFIXES: &[&str] = &["Protoss ", "Terran ", "Zerg "];
const LEVEL_WORD: &str = " Level ";
/// Names that stay the same for more than one.
const SAME_PLURAL: &[&str] = &["Templar", "Rax"];

/// What a step's cue says: its own `say` if set, else its text in short ("Gateway ×3" → "3 Gates").
pub fn spoken_text(text: &str, say: Option<&str>) -> String {
    if let Some(say) = say.map(str::trim).filter(|say| !say.is_empty()) {
        return say.to_owned();
    }
    let (name, count) = split_count(text);
    let short = short_name(name);
    if count > 1 {
        format!("{count} {}", plural(&short))
    } else {
        short
    }
}

/// Cues due at once as one phrase: "Gate, Gas and Pylon".
pub fn joined_phrase(parts: &[String]) -> String {
    match parts {
        [] => String::new(),
        [only] => only.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

fn short_name(name: &str) -> String {
    let key = normalize(name);
    if let Some((_, short)) = SHORT_NAMES.iter().find(|(known, _)| *known == key) {
        return (*short).to_owned();
    }
    let upgrade = RACE_PREFIXES
        .iter()
        .find_map(|prefix| name.strip_prefix(prefix))
        .filter(|rest| rest.contains(LEVEL_WORD));
    match upgrade {
        Some(rest) => rest.replacen(LEVEL_WORD, " ", 1),
        None => name.to_owned(),
    }
}

/// The plural of the last word: Gate → Gates, Battery → Batteries, Hatch → Hatches.
fn plural(name: &str) -> String {
    let last_word = name.rsplit(' ').next().unwrap_or(name);
    if SAME_PLURAL.contains(&last_word) {
        return name.to_owned();
    }
    let before_y = name.strip_suffix('y').filter(|stem| {
        stem.chars()
            .last()
            .is_some_and(|letter| !"aeiouAEIOU".contains(letter))
    });
    if let Some(stem) = before_y {
        return format!("{stem}ies");
    }
    if ["s", "x", "ch", "sh"].iter().any(|end| name.ends_with(end)) {
        return format!("{name}es");
    }
    format!("{name}s")
}

/// Lower case without spaces or punctuation, as the checker compares names.
fn normalize(name: &str) -> String {
    name.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|character| character.to_ascii_lowercase())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_are_spoken_in_short_unless_they_say_otherwise() {
        let spoken = |text, say| spoken_text(text, say);
        assert_eq!(spoken("Cybernetics Core", None), "Core");
        assert_eq!(spoken("CyberneticsCore", None), "Core");
        assert_eq!(spoken("Warp Gate Research", None), "Warp Gate");
        assert_eq!(spoken("Gateway ×3", None), "3 Gates");
        assert_eq!(spoken("Shield Battery x2", None), "2 Batteries");
        assert_eq!(spoken("Assimilator ×2", None), "2 Gases");
        assert_eq!(spoken("Hatchery ×2", None), "2 Hatches");
        assert_eq!(spoken("Dark Templar ×4", None), "4 Dark Templar");
        assert_eq!(
            spoken("Protoss Ground Weapons Level 1", None),
            "Ground Weapons 1"
        );
        assert_eq!(spoken("Scout the natural", None), "Scout the natural");
        assert_eq!(spoken("Gateway", Some("Wall gate")), "Wall gate");
        assert_eq!(spoken("Gateway", Some("  ")), "Gate");
    }

    #[test]
    fn cues_due_together_make_one_phrase() {
        let parts = |items: &[&str]| {
            items
                .iter()
                .map(|&item| item.to_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(joined_phrase(&parts(&["Gate"])), "Gate");
        assert_eq!(joined_phrase(&parts(&["Gate", "Gas"])), "Gate and Gas");
        assert_eq!(
            joined_phrase(&parts(&["Gate", "Gas", "Pylon"])),
            "Gate, Gas and Pylon"
        );
    }
}
