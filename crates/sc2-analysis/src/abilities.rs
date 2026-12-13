//! Numeric ability ids, which can change between game builds.

/// `(first game build, Chrono Boost ability id)`, oldest first. Verified on builds
/// 97563, 98310 and 98745. Newer builds assume the latest id until shown otherwise.
const CHRONO_BOOST: &[(u32, u16)] = &[(97563, 724)];

pub fn chrono_boost(game_build: u32) -> Option<u16> {
    CHRONO_BOOST
        .iter()
        .rev()
        .find(|(first_build, _)| *first_build <= game_build)
        .map(|(_, ability_id)| *ability_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn looks_up_by_build() {
        assert_eq!(chrono_boost(98745), Some(724));
        assert_eq!(chrono_boost(120_000), Some(724));
        assert_eq!(chrono_boost(90_000), None);
    }
}
