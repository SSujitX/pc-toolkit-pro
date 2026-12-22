//! Batch `.lnk` resolution for scans that examine hundreds of shortcuts.

use std::path::PathBuf;

/// Resolve each shortcut's target (same semantics and order as [`crate::resolve_shortcut`]) on a
/// few threads. Stops early when `should_cancel` returns true; unresolved and skipped entries are
/// `None`.
pub fn resolve_shortcuts(links: &[PathBuf], should_cancel: &(dyn Fn() -> bool + Sync)) -> Vec<Option<PathBuf>> {
    crate::map_on_threads(links, apartment, |_, link| (!should_cancel()).then(|| crate::resolve_shortcut(link)).flatten())
}

/// One apartment for a thread's whole share; each link then only bumps its reference count.
#[cfg(windows)]
fn apartment() -> crate::com::ComScope {
    crate::com::ComScope::single_threaded()
}

#[cfg(not(windows))]
fn apartment() {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_one_entry_per_link_even_when_cancelled() {
        let links: Vec<PathBuf> = (0..100).map(|i| PathBuf::from(format!(r"C:\missing-{i}.lnk"))).collect();
        assert_eq!(resolve_shortcuts(&links, &|| false), vec![None; 100]);
        assert_eq!(resolve_shortcuts(&links, &|| true), vec![None; 100]);
        assert!(resolve_shortcuts(&[], &|| false).is_empty());
    }
}
