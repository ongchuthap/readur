//! Pages scanned sideways or upside down: Tesseract reads those as words that do not exist, and
//! is not very sure of them.

use anyhow::Result;
use tokio::process::Command;
use tracing::debug;

use crate::utils::temp_files::TempPath;

/// A page read with less confidence than this may be turned. Upright pages of any quality worth
/// reading are above it, so they are not looked at twice.
pub(super) const UNSURE: f32 = 80.0;

/// A quarter turn or more, clockwise.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Turn {
    Right,
    Around,
    Left,
}

/// A copy of the picture at `path` turned so that its text is upright, or `None` when it is
/// already or nobody can tell. It is only a guess: the caller compares what is read from both.
pub(super) async fn turned_copy(path: &str, temp_dir: &str) -> Result<Option<TempPath>> {
    // Mode 0 looks only at which way the letters stand
    let output = Command::new("tesseract")
        .args([path, "stdout", "--psm", "0"])
        .kill_on_drop(true)
        .output()
        .await?;
    // It fails on pages with too little text to tell
    let Some(turn) = needed_turn(&String::from_utf8_lossy(&output.stdout)) else {
        return Ok(None);
    };
    debug!("Turning {path}: {turn:?}");
    let copy = TempPath::unique(temp_dir, "turned", "png");
    let (from, to) = (path.to_string(), copy.as_str().to_string());
    tokio::task::spawn_blocking(move || -> Result<()> {
        let picture = image::ImageReader::open(&from)?
            .with_guessed_format()?
            .decode()?;
        let turned = match turn {
            Turn::Right => picture.rotate90(),
            Turn::Around => picture.rotate180(),
            Turn::Left => picture.rotate270(),
        };
        Ok(turned.save(&to)?)
    })
    .await??;
    Ok(Some(copy))
}

/// The turn Tesseract's report of the orientation asks for.
fn needed_turn(report: &str) -> Option<Turn> {
    let degrees = report
        .lines()
        .find_map(|line| line.strip_prefix("Rotate:"))?;
    match degrees.trim() {
        "90" => Some(Turn::Right),
        "180" => Some(Turn::Around),
        "270" => Some(Turn::Left),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_report_says_which_way_to_turn() {
        let report = |degrees| {
            format!("Page number: 0\nOrientation in degrees: 270\nRotate: {degrees}\nOrientation confidence: 2.30\n")
        };
        assert_eq!(needed_turn(&report(90)), Some(Turn::Right));
        assert_eq!(needed_turn(&report(180)), Some(Turn::Around));
        assert_eq!(needed_turn(&report(270)), Some(Turn::Left));
        assert_eq!(needed_turn(&report(0)), None);
        assert_eq!(needed_turn(""), None);
    }
}
