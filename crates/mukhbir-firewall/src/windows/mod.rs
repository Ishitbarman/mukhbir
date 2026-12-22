//! Windows Firewall, through its own programming interface. No command is ever put together from
//! text, so a strange file name can't turn into one.

mod policy;
mod program;

pub use policy::{add, all_rules, is_on, new_id, remove, remove_all};
pub use program::program;

use windows::Win32::Foundation::E_ACCESSDENIED;

use crate::FirewallError;

impl From<windows::core::Error> for FirewallError {
    fn from(error: windows::core::Error) -> Self {
        match error.code() {
            E_ACCESSDENIED => Self::NeedsAdmin,
            code => Self::System(code.0),
        }
    }
}
