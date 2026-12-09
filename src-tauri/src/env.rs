//! Developer environment variables: `WISP_*`, with the pre-rename `KIT_*` name
//! still read in debug builds so an old dev setup keeps working. Release builds
//! only ever look at `WISP_*`.

use std::ffi::OsString;

/// The value of `name` (a `WISP_…` variable), or of its `KIT_…` twin in a
/// debug build.
pub fn var_os(name: &str) -> Option<OsString> {
    std::env::var_os(name).or_else(|| {
        if cfg!(debug_assertions) {
            name.strip_prefix("WISP_")
                .and_then(|rest| std::env::var_os(format!("KIT_{rest}")))
        } else {
            None
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wisp_name_wins_and_the_old_name_is_a_debug_fallback() {
        // Unique names: tests share one process environment.
        std::env::set_var("KIT_ENVTEST_A", "old");
        assert_eq!(
            var_os("WISP_ENVTEST_A").is_some(),
            cfg!(debug_assertions),
            "KIT_ fallback is debug-only"
        );
        std::env::set_var("WISP_ENVTEST_A", "new");
        assert_eq!(var_os("WISP_ENVTEST_A").unwrap(), "new");
        assert!(var_os("WISP_ENVTEST_MISSING").is_none());
    }
}
