//! What the user chose in the window.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    /// Two-letter country code. The user picks it, because finding it automatically would
    /// mean asking an outside service.
    pub home: Option<String>,
    pub flat_map: bool,
    /// `None` follows the Windows setting.
    pub reduce_motion: Option<bool>,
}

impl Settings {
    /// Anything that can't be a country code is dropped.
    pub(crate) fn checked(mut self) -> Self {
        self.home = self
            .home
            .filter(|code| code.len() == 2 && code.bytes().all(|byte| byte.is_ascii_uppercase()));
        self
    }
}
