//! Settings for photos and the map (`Config::media`).

use std::env;
use std::path::PathBuf;

use anyhow::{bail, Result};

pub const DEFAULT_TILE_URL: &str = "https://tile.openstreetmap.org/{z}/{x}/{y}.png";
const DEFAULT_ATTRIBUTION: &str = "© OpenStreetMap contributors";

#[derive(Clone, Debug)]
pub struct MediaConfig {
    /// Where the models are that recognise faces and that read Vietnamese (`MODELS_PATH`, default
    /// `./models`).
    pub models_path: PathBuf,
    /// Where the map's pictures come from, with `{z}`, `{x}` and `{y}` (`MAP_TILE_URL`);
    /// `None` when the variable is set and empty, which turns the background off.
    pub tile_url: Option<String>,
    /// Who made the map, shown on it (`MAP_ATTRIBUTION`).
    pub tile_attribution: String,
    /// A Nominatim server that finds exact addresses (`GEOCODER_URL`, default none). It is sent
    /// the addresses of people and organisations.
    pub geocoder_url: Option<String>,
}

impl MediaConfig {
    /// Contacts nobody and has no models.
    pub fn offline() -> Self {
        Self {
            models_path: PathBuf::from("./models"),
            tile_url: None,
            tile_attribution: DEFAULT_ATTRIBUTION.to_string(),
            geocoder_url: None,
        }
    }

    pub fn from_env() -> Result<Self> {
        let written = |value: std::result::Result<String, env::VarError>| {
            value.ok().map(|v| v.trim().to_string())
        };
        let config = Self {
            models_path: written(env::var("MODELS_PATH"))
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| "./models".to_string())
                .into(),
            tile_url: tile_url(written(env::var("MAP_TILE_URL")))?,
            tile_attribution: written(env::var("MAP_ATTRIBUTION"))
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| DEFAULT_ATTRIBUTION.to_string()),
            geocoder_url: http("GEOCODER_URL", written(env::var("GEOCODER_URL")))?,
        };
        println!(
            "🗺️  Map background: {} | geocoder: {} | face models: {}",
            if config.tile_url.is_some() {
                "on"
            } else {
                "off"
            },
            if config.geocoder_url.is_some() {
                "on"
            } else {
                "off"
            },
            config.models_path.display()
        );
        Ok(config)
    }
}

fn tile_url(written: Option<String>) -> Result<Option<String>> {
    let Some(url) = http(
        "MAP_TILE_URL",
        Some(written.unwrap_or_else(|| DEFAULT_TILE_URL.to_string())),
    )?
    else {
        return Ok(None);
    };
    if ["{z}", "{x}", "{y}"].iter().any(|part| !url.contains(part)) {
        bail!("MAP_TILE_URL must contain {{z}}, {{x}} and {{y}}");
    }
    Ok(Some(url))
}

/// An http(s) address, or `None` when it is unset or empty. The value is not repeated in the
/// error: it may carry a key.
fn http(name: &str, written: Option<String>) -> Result<Option<String>> {
    match written.filter(|url| !url.is_empty()) {
        Some(url) if url.starts_with("https://") || url.starts_with("http://") => Ok(Some(url)),
        Some(_) => bail!("{name} must start with http:// or https://"),
        None => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_map_can_be_turned_off_and_moved() {
        assert_eq!(tile_url(None).unwrap().as_deref(), Some(DEFAULT_TILE_URL));
        assert_eq!(tile_url(Some(String::new())).unwrap(), None);
        let own = "http://tiles.lan/{z}/{x}/{y}.png".to_string();
        assert_eq!(tile_url(Some(own.clone())).unwrap(), Some(own));
        assert!(tile_url(Some("http://tiles.lan/{z}.png".into())).is_err());
        assert!(tile_url(Some("file:///{z}/{x}/{y}".into())).is_err());
    }

    #[test]
    fn a_wrong_address_is_not_repeated() {
        let error = http("GEOCODER_URL", Some("secret-key".into())).unwrap_err();
        assert!(!error.to_string().contains("secret-key"));
        assert_eq!(http("GEOCODER_URL", None).unwrap(), None);
    }
}
