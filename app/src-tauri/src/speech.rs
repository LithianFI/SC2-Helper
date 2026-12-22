//! The speech handle cues are spoken through, in the voice the user chose: WinRT voices on Windows,
//! speech-dispatcher's on Linux. Lives on the live poller thread with the announcer.

use serde::Serialize;
use tts::{Tts, Voice};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceOption {
    pub id: String,
    pub name: String,
    /// A BCP 47 tag, e.g. "en-US".
    pub language: String,
}

/// Which voice to use for a wanted id among the installed ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VoiceChoice {
    SystemDefault,
    Installed(usize),
    /// Chosen before but gone (uninstalled, or another speech module): the default speaks instead.
    Missing,
}

fn choose_voice(installed_ids: &[String], wanted: Option<&str>) -> VoiceChoice {
    let Some(wanted) = wanted else {
        return VoiceChoice::SystemDefault;
    };
    installed_ids
        .iter()
        .position(|id| id == wanted)
        .map_or(VoiceChoice::Missing, VoiceChoice::Installed)
}

pub struct Speech {
    tts: Tts,
    voices: Vec<Voice>,
    /// The voice id last applied; none is the system default.
    applied: Option<String>,
}

impl Speech {
    pub fn start() -> Result<Self, String> {
        let tts = Tts::default().map_err(|error| format!("speech unavailable: {error}"))?;
        // Listing can fail where speaking works (e.g. a backend without voice support).
        let voices = tts.voices().unwrap_or_else(|error| {
            eprintln!("could not list the speech voices: {error}");
            Vec::new()
        });
        Ok(Self {
            tts,
            voices,
            applied: None,
        })
    }

    pub fn voice_options(&self) -> Vec<VoiceOption> {
        self.voices
            .iter()
            .map(|voice| VoiceOption {
                id: voice.id(),
                name: voice.name(),
                language: voice.language().to_string(),
            })
            .collect()
    }

    /// Switches to the wanted voice if it isn't in use. `None` when nothing changed; otherwise what
    /// to tell the user, if anything (e.g. the voice isn't installed).
    pub fn use_voice(&mut self, wanted: Option<&str>) -> Option<Option<String>> {
        if self.applied.as_deref() == wanted {
            return None;
        }
        self.applied = wanted.map(str::to_owned);
        let ids: Vec<String> = self.voices.iter().map(Voice::id).collect();
        Some(self.switch(choose_voice(&ids, wanted)))
    }

    fn switch(&mut self, choice: VoiceChoice) -> Option<String> {
        match choice {
            VoiceChoice::Installed(index) => {
                if let Err(error) = self.tts.set_voice(&self.voices[index]) {
                    return Some(format!("could not switch the voice: {error}"));
                }
                None
            }
            VoiceChoice::SystemDefault => {
                self.reset_to_default();
                None
            }
            VoiceChoice::Missing => {
                self.reset_to_default();
                Some(
                    "The chosen voice isn't installed; the default voice speaks instead."
                        .to_owned(),
                )
            }
        }
    }

    /// A fresh handle: speech-dispatcher can't report the default voice to switch back to.
    fn reset_to_default(&mut self) {
        match Tts::default() {
            Ok(tts) => self.tts = tts,
            Err(error) => eprintln!("could not go back to the default voice: {error}"),
        }
    }

    pub fn speak(&mut self, text: &str) {
        if let Err(error) = self.tts.speak(text, false) {
            eprintln!("speaking {text:?} failed: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choose_voice_finds_the_wanted_one_else_says_it_is_missing() {
        let ids = vec!["a".to_owned(), "b".to_owned()];
        assert_eq!(choose_voice(&ids, None), VoiceChoice::SystemDefault);
        assert_eq!(choose_voice(&ids, Some("b")), VoiceChoice::Installed(1));
        assert_eq!(choose_voice(&ids, Some("c")), VoiceChoice::Missing);
        assert_eq!(choose_voice(&[], Some("a")), VoiceChoice::Missing);
    }
}
