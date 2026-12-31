//! The cage of this kitchen is [`cgs::cage`]; its own is the switch that turns it off.

pub use cgs::cage::{
    Cage, HELPER_DIRS, NIX_STORE, copy_out, helper, helper_in, private_proc_supported, render_node,
    sandbox_label,
};

/// Whether the process environment asks for the cage (`CGSM_SANDBOX=none` turns it off).
pub fn sandbox_enabled() -> bool {
    cgs::cage::sandbox_enabled_unless(&["CGSM_SANDBOX"])
}
