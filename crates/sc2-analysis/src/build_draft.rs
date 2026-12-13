//! A build order drafted from a replay: what a player started up to a cut-off time,
//! with repeats close together grouped ("Gateway ×3").

use crate::build_check::{StartedItem, started_items};
use crate::build_times::display_name;
use sc2_model::PlayerBuild;

/// The same item started again within this of the group's first counts as one step.
const GROUP_WINDOW_SECONDS: f64 = 5.0;

#[derive(Debug, Clone, PartialEq)]
pub struct DraftStep {
    pub at_seconds: f64,
    /// The replay name, e.g. `CyberneticsCore`.
    pub unit: &'static str,
    pub count: u32,
    /// The start time was worked out from a finish time; see [`StartedItem::is_estimated`].
    pub is_estimated: bool,
}

impl DraftStep {
    /// "Cybernetics Core", "Gateway ×3".
    pub fn text(&self) -> String {
        let name = readable_name(self.unit);
        if self.count > 1 {
            format!("{name} ×{}", self.count)
        } else {
            name
        }
    }
}

/// The steps the player started before `cutoff_seconds`, in time order.
pub fn draft_build(build: &PlayerBuild, cutoff_seconds: f64) -> Vec<DraftStep> {
    let mut steps: Vec<DraftStep> = Vec::new();
    let items = started_items(build);
    for item in items
        .iter()
        .filter(|item| item.start_seconds < cutoff_seconds)
    {
        match steps.last_mut() {
            Some(last) if belongs_to(last, item) => {
                last.count += 1;
                last.is_estimated |= item.is_estimated;
            }
            _ => steps.push(DraftStep {
                at_seconds: item.start_seconds,
                unit: item.name,
                count: 1,
                is_estimated: item.is_estimated,
            }),
        }
    }
    steps
}

fn belongs_to(step: &DraftStep, item: &StartedItem) -> bool {
    step.unit == item.name && item.start_seconds - step.at_seconds <= GROUP_WINDOW_SECONDS
}

/// The in-game name where the internal one is unreadable (`zerglingmovementspeed` →
/// `Metabolic Boost`), otherwise the internal name split into words: `WarpGateResearch` →
/// `Warp Gate Research`, `ProtossGroundWeaponsLevel1` → `Protoss Ground Weapons Level 1`.
pub fn readable_name(name: &str) -> String {
    if let Some(shown) = display_name(name) {
        return shown.to_owned();
    }
    let mut text = String::with_capacity(name.len() + 4);
    let mut previous: Option<char> = None;
    for character in name.chars() {
        let starts_word = previous.is_some_and(|before| {
            (character.is_ascii_uppercase() && before.is_ascii_lowercase())
                || (character.is_ascii_digit() && !before.is_ascii_digit())
        });
        if starts_word {
            text.push(' ');
        }
        text.push(character);
        previous = Some(character);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use sc2_model::{BuildStep, BuildStepKind, GameLoop};

    fn build(steps: &[(f64, BuildStepKind, &str)]) -> PlayerBuild {
        PlayerBuild {
            player_id: 1,
            steps: steps
                .iter()
                .map(|&(seconds, kind, name)| BuildStep {
                    at: GameLoop::from_seconds(seconds),
                    kind,
                    name: name.to_owned(),
                })
                .collect(),
            workers_built: 0,
        }
    }

    fn summary(steps: &[DraftStep]) -> Vec<(u32, String, bool)> {
        steps
            .iter()
            .map(|step| {
                (
                    step.at_seconds.round() as u32,
                    step.text(),
                    step.is_estimated,
                )
            })
            .collect()
    }

    #[test]
    fn groups_repeats_estimates_starts_and_stops_at_the_cut_off() {
        use BuildStepKind::{Produced, Researched, Started};
        let replay = build(&[
            (20.0, Started, "Pylon"),
            (40.0, Started, "Gateway"),
            (52.0, Started, "AssimilatorRich"),
            (130.0, Produced, "Adept"),
            (200.0, Started, "Gateway"),
            (203.0, Started, "Gateway"),
            (206.0, Started, "Gateway"),
            (240.0, Researched, "WarpGateResearch"),
            (300.0, Started, "Probe"),
            (360.0, Started, "Nexus"),
        ]);
        assert_eq!(
            summary(&draft_build(&replay, 360.0)),
            vec![
                (20, "Pylon".to_owned(), false),
                (40, "Gateway".to_owned(), false),
                (52, "Assimilator".to_owned(), false),
                (100, "Adept".to_owned(), true),
                (140, "Warp Gate Research".to_owned(), true),
                // Within 5 s of the first: grouped; the third is 6 s after it.
                (200, "Gateway ×2".to_owned(), false),
                (206, "Gateway".to_owned(), false),
            ],
        );
    }

    #[test]
    fn readable_names_split_words_and_numbers() {
        assert_eq!(readable_name("CyberneticsCore"), "Cybernetics Core");
        assert_eq!(
            readable_name("ProtossGroundWeaponsLevel1"),
            "Protoss Ground Weapons Level 1"
        );
        assert_eq!(readable_name("Nexus"), "Nexus");
        assert_eq!(readable_name("zerglingmovementspeed"), "Metabolic Boost");
        assert_eq!(readable_name("BarracksReactor"), "Barracks Reactor");
    }
}
