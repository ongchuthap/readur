//! The one reader of this process, and which documents it reads.

use std::{
    path::PathBuf,
    sync::{Arc, Mutex, OnceLock},
};

use tracing::{info, warn};

use super::{installed, Reader};
use crate::{models::Settings, ocr::tesseract_params::language_combination};

/// Tesseract's names of the languages the networks know all letters of.
#[rustfmt::skip]
const KNOWN: [&str; 48] = [
    "afr", "bos", "bre", "cat", "ceb", "ces", "cos", "cym", "dan", "deu", "eng", "epo", "est",
    "eus", "fao", "fil", "fin", "fra", "fry", "gla", "gle", "glg", "hat", "hrv", "hun", "ind",
    "isl", "ita", "jav", "lat", "lav", "lit", "ltz", "mlt", "msa", "nld", "nor", "oci", "pol",
    "por", "que", "ron", "slk", "slv", "spa", "sun", "swa", "swe",
];

static SHARED: OnceLock<Shared> = OnceLock::new();

struct Shared {
    dir: PathBuf,
    threads: usize,
    state: Mutex<State>,
}

#[derive(Default)]
enum State {
    #[default]
    NotLoaded,
    Loaded(Arc<Reader>),
    /// Its files are there but are not what they should be. Said once, not for every page.
    Broken,
}

impl Shared {
    fn new(dir: PathBuf, threads: usize) -> Self {
        Self {
            dir,
            threads,
            state: Mutex::default(),
        }
    }

    /// Loads the networks when they are needed for the first time. The files may arrive while
    /// Readur runs.
    fn reader(&self) -> Option<Arc<Reader>> {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if matches!(*state, State::NotLoaded) && installed(&self.dir) {
            let dir = self.dir.display();
            *state = match Reader::load(&self.dir, self.threads) {
                Ok(reader) => {
                    info!("Vietnamese is read with the networks in {dir}");
                    State::Loaded(Arc::new(reader))
                }
                Err(e) => {
                    warn!("Tesseract reads Vietnamese, as the networks cannot be used: {e:#}");
                    State::Broken
                }
            };
        }
        match &*state {
            State::Loaded(reader) => Some(reader.clone()),
            _ => None,
        }
    }
}

/// Where the networks are, and how many cores they may keep busy together. Until this is called
/// Tesseract reads everything.
pub fn use_models(dir: PathBuf, threads: usize) {
    let _ = SHARED.set(Shared::new(dir, threads));
}

/// Whether the networks read what is written in these languages, `vie+eng` for example: they are
/// for Vietnamese, and also know what most languages with Latin letters are written with.
fn reads(languages: &str) -> bool {
    let known = |language| language == "vie" || KNOWN.contains(&language);
    languages.split('+').any(|language| language == "vie") && languages.split('+').all(known)
}

/// Whether a document with these settings is for the networks.
fn is_for_networks(settings: &Settings) -> bool {
    // Only Tesseract can be told which characters to look for
    let restricted = [&settings.ocr_whitelist_chars, &settings.ocr_blacklist_chars]
        .into_iter()
        .flatten()
        .any(|characters| !characters.is_empty());
    !restricted && reads(&language_combination(settings))
}

/// The reader for a document with these settings; `None` leaves it to Tesseract. The first call
/// takes a moment, so make it where that is allowed.
pub fn reader_for(settings: &Settings) -> Option<Arc<Reader>> {
    SHARED.get().filter(|_| is_for_networks(settings))?.reader()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vietnamese_is_read_alone_and_next_to_languages_with_latin_letters() {
        for languages in ["vie", "vie+eng", "eng+fra+vie"] {
            assert!(reads(languages), "{languages}");
        }
        for languages in [
            "",
            "eng",
            "vie+rus",
            "chi_sim+vie",
            "vie+deu_latf",
            "vie+vie_old",
        ] {
            assert!(!reads(languages), "{languages}");
        }
    }

    #[test]
    fn a_list_of_characters_leaves_the_picture_to_tesseract() {
        let settings = |only: Option<&str>, never: Option<&str>| Settings {
            preferred_languages: vec!["vie".into(), "eng".into()],
            primary_language: "vie".into(),
            ocr_whitelist_chars: only.map(str::to_string),
            ocr_blacklist_chars: never.map(str::to_string),
            ..Settings::default()
        };
        assert!(is_for_networks(&settings(None, Some(""))));
        assert!(!is_for_networks(&settings(Some("0123456789"), None)));
        assert!(!is_for_networks(&settings(None, Some("|"))));
    }

    #[test]
    fn files_that_are_missing_or_wrong_leave_everything_to_tesseract() {
        let dir = tempfile::tempdir().unwrap();
        let shared = Shared::new(dir.path().to_path_buf(), 1);
        assert!(shared.reader().is_none());
        assert!(matches!(*shared.state.lock().unwrap(), State::NotLoaded));
        for name in super::super::FILES {
            std::fs::write(dir.path().join(name), "<html>Not found</html>").unwrap();
        }
        assert!(shared.reader().is_none());
        assert!(matches!(*shared.state.lock().unwrap(), State::Broken));
    }
}
