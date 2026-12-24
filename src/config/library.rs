//! How the library is looked after (`Config::library`).

use std::env;

use super::logged::logged_number;

#[derive(Clone, Debug)]
pub struct LibraryConfig {
    /// Days a deleted document stays in the trash (`TRASH_DAYS`); 0 deletes at once.
    pub trash_days: u16,
    /// Days between checks of the stored files (`LIBRARY_CHECK_DAYS`); 0 checks only on demand.
    pub check_days: u16,
}

impl Default for LibraryConfig {
    fn default() -> Self {
        Self {
            trash_days: 30,
            check_days: 30,
        }
    }
}

impl LibraryConfig {
    pub fn from_env() -> Self {
        let defaults = Self::default();
        Self {
            trash_days: logged_number("TRASH_DAYS", env::var("TRASH_DAYS"), defaults.trash_days),
            check_days: logged_number(
                "LIBRARY_CHECK_DAYS",
                env::var("LIBRARY_CHECK_DAYS"),
                defaults.check_days,
            ),
        }
    }
}
