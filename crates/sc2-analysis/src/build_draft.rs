//! A build order drafted from a replay: what a player started up to a cut-off time,
//! with repeats close together grouped ("Gateway ×3").

use crate::build_check::StartedItem;
use crate::build_times::display_name;
use crate::chrono::ChronoCast;

/// The same item started again within this of the group's first counts as one step.
const GROUP_WINDOW_SECONDS: f64 = 5.0;

#[derive(Debug, Clone, PartialEq)]
pub enum DraftItem {
    /// The replay name, e.g. `CyberneticsCore`.
    Unit(&'static str),
    /// A Chrono Boost on a structure of this type, e.g. `WarpGate`; `None` if unknown.
    Chrono(Option<String>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct DraftStep {
    pub at_seconds: f64,
    pub item: DraftItem,
    /// Units started, or casts on the same type of structure.
    pub count: u32,
    /// The start time was worked out from a finish time; see [`StartedItem::is_estimated`].
    pub is_estimated: bool,
    /// Supply used when the first one started; `None` for Chrono Boosts, which take none.
    pub supply: Option<u32>,
}

impl DraftStep {
    /// "Cybernetics Core", "Gateway ×3", "Chrono Boost: Nexus".
    pub fn text(&self) -> String {
        let name = match &self.item {
            DraftItem::Unit(unit) => readable_name(unit),
            DraftItem::Chrono(target) => chrono_text(target.as_deref()),
        };
        if self.count > 1 {
            format!("{name} ×{}", self.count)
        } else {
            name
        }
    }
}

/// "Chrono Boost: Warp Gate"; the game page's build list uses it too.
pub fn chrono_text(target: Option<&str>) -> String {
    match target {
        Some(target) => format!("Chrono Boost: {}", readable_name(target)),
        None => "Chrono Boost".to_owned(),
    }
}

/// The steps the player started before `cutoff_seconds`, from the game's
/// [`crate::started_items`], with the given Chrono Boost casts among them, in time order.
pub fn draft_build(
    items: &[StartedItem],
    chrono: &[ChronoCast],
    cutoff_seconds: f64,
) -> Vec<DraftStep> {
    let units = items.iter().map(|item| DraftStep {
        at_seconds: item.start_seconds,
        item: DraftItem::Unit(item.name),
        count: 1,
        is_estimated: item.is_estimated,
        supply: Some(item.supply),
    });
    let casts = chrono.iter().map(|cast| DraftStep {
        at_seconds: cast.at.as_seconds(),
        item: DraftItem::Chrono(cast.target.clone()),
        count: 1,
        is_estimated: false,
        supply: None,
    });
    let mut singles: Vec<DraftStep> = units
        .chain(casts)
        .filter(|step| step.at_seconds < cutoff_seconds)
        .collect();
    // Stable, so a cast keeps its place after a step started at the same moment.
    singles.sort_by(|a, b| a.at_seconds.total_cmp(&b.at_seconds));
    group_repeats(singles)
}

fn group_repeats(singles: Vec<DraftStep>) -> Vec<DraftStep> {
    let mut steps: Vec<DraftStep> = Vec::new();
    for single in singles {
        match steps.last_mut() {
            Some(last) if belongs_to(last, &single) => {
                last.count += 1;
                last.is_estimated |= single.is_estimated;
            }
            _ => steps.push(single),
        }
    }
    steps
}

fn belongs_to(step: &DraftStep, single: &DraftStep) -> bool {
    step.item == single.item && single.at_seconds - step.at_seconds <= GROUP_WINDOW_SECONDS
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
    use crate::build_check::started_items;
    use sc2_model::{BuildStep, BuildStepKind, GameLoop, PlayerBuild};

    /// The game's started items, without research commands.
    fn build(steps: &[(f64, BuildStepKind, &str)]) -> Vec<StartedItem> {
        started_items(
            &player_build(steps),
            &crate::StartEvidence::default(),
            &crate::SupplyCount::default(),
        )
    }

    fn player_build(steps: &[(f64, BuildStepKind, &str)]) -> PlayerBuild {
        PlayerBuild {
            player_id: 1,
            steps: steps
                .iter()
                .map(|&(seconds, kind, name)| BuildStep {
                    at: GameLoop::from_seconds(seconds),
                    kind,
                    name: name.to_owned(),
                    producer: None,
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
            summary(&draft_build(&replay, &[], 360.0)),
            vec![
                (20, "Pylon".to_owned(), false),
                (40, "Gateway".to_owned(), false),
                (52, "Assimilator".to_owned(), false),
                (100, "Adept".to_owned(), false),
                (140, "Warp Gate Research".to_owned(), true),
                // Within 5 s of the first: grouped; the third is 6 s after it.
                (200, "Gateway ×2".to_owned(), false),
                (206, "Gateway".to_owned(), false),
            ],
        );
    }

    fn cast(seconds: f64, target: Option<&str>) -> ChronoCast {
        ChronoCast {
            at: GameLoop::from_seconds(seconds),
            target: target.map(str::to_owned),
        }
    }

    #[test]
    fn chrono_casts_sit_among_the_steps_grouped_per_target_type() {
        let replay = build(&[
            (20.0, BuildStepKind::Started, "Pylon"),
            (60.0, BuildStepKind::Started, "Gateway"),
        ]);
        let casts = [
            cast(18.0, Some("Nexus")),
            cast(61.0, Some("Nexus")),
            cast(63.0, Some("Nexus")),
            cast(64.0, Some("WarpGate")),
            cast(90.0, None),
            cast(400.0, Some("Nexus")),
        ];
        let steps = draft_build(&replay, &casts, 360.0);
        assert_eq!(
            summary(&steps),
            vec![
                (18, "Chrono Boost: Nexus".to_owned(), false),
                (20, "Pylon".to_owned(), false),
                (60, "Gateway".to_owned(), false),
                (61, "Chrono Boost: Nexus ×2".to_owned(), false),
                (64, "Chrono Boost: Warp Gate".to_owned(), false),
                (90, "Chrono Boost".to_owned(), false),
            ],
        );
        assert_eq!(steps[3].item, DraftItem::Chrono(Some("Nexus".to_owned())));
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
