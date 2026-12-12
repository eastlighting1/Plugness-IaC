//! Scanner-only local derivative of yaml-rust2 0.13.2; see PATCHES.md.
#![forbid(unsafe_code)]
macro_rules! debug_print {
    ($($arg:tt)*) => {};
}
mod char_traits;
pub mod scanner;
