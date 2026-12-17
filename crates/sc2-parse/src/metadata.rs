//! Reads `replay.gamemetadata.json`, a small JSON file in the replay archive that s2protocol
//! doesn't decode. Its `MMR` is filled in, unlike init data's `scaled_rating`, which s2protocol
//! leaves empty for current builds.
//!
//! `MMR` is the rating going into the game. Outside ladder games (customs, vs AI) it repeats the
//! player's last ladder rating; in team ladder games it doesn't follow wins and losses, so only
//! 1v1 values make a rating history. Seen in observed games: values such as −36400.

use s2protocol::MPQ;
use serde::Deserialize;
use std::collections::HashMap;

const METADATA_FILE: &str = "replay.gamemetadata.json";
/// Values outside this are noise, not ratings.
const PLAUSIBLE_MMR: std::ops::Range<i64> = 1..10_000;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct GameMetadata {
    #[serde(default)]
    players: Vec<PlayerMetadata>,
}

#[derive(Deserialize)]
struct PlayerMetadata {
    #[serde(rename = "PlayerID")]
    player_id: u8,
    #[serde(rename = "MMR")]
    mmr: Option<i64>,
}

/// Plausible ratings by player id (the 1-based details position). Empty when the replay has no
/// metadata file or it can't be read: the rating is a nice-to-have, not worth failing a replay.
pub fn ratings(mpq: &MPQ, contents: &[u8]) -> HashMap<u8, u32> {
    let Ok((_, json)) = mpq.read_mpq_file_sector(METADATA_FILE, false, contents) else {
        return HashMap::new();
    };
    ratings_from_json(&json)
}

fn ratings_from_json(json: &[u8]) -> HashMap<u8, u32> {
    let Ok(metadata) = serde_json::from_slice::<GameMetadata>(json) else {
        return HashMap::new();
    };
    metadata
        .players
        .into_iter()
        .filter_map(|player| {
            let mmr = player.mmr.filter(|mmr| PLAUSIBLE_MMR.contains(mmr))?;
            Some((player.player_id, mmr as u32))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_plausible_ratings_by_player_id() {
        // Shape of a real file; player 3 has no rating, player 4 a junk one.
        let json = br#"{
            "Title": "Washout LE", "Duration": 46,
            "Players": [
                {"PlayerID": 1, "MMR": 3941, "APM": 121.000000, "Result": "Win"},
                {"PlayerID": 2, "MMR": 3752, "APM": 0.000000, "Result": "Loss"},
                {"PlayerID": 3, "APM": 18.000000, "Result": "Win"},
                {"PlayerID": 4, "MMR": -36400, "Result": "Loss"}
            ]
        }"#;
        let ratings = ratings_from_json(json);
        assert_eq!(ratings, HashMap::from([(1, 3941), (2, 3752)]));
    }

    #[test]
    fn unreadable_metadata_gives_no_ratings() {
        assert!(ratings_from_json(b"not json").is_empty());
    }
}
