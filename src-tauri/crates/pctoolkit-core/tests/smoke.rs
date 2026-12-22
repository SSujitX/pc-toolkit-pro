//! Public entry points, run without admin. App data goes to a folder of its own: these tests must
//! never write to the activity history of the person who runs them.

use std::path::PathBuf;
use std::sync::Once;

use pctoolkit_core::scan_cleanup;

fn use_own_app_data() -> PathBuf {
    static ONCE: Once = Once::new();
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("app-data");
    ONCE.call_once(|| {
        std::fs::create_dir_all(&folder).expect("test app data folder");
        std::env::set_var("LOCALAPPDATA", &folder);
    });
    folder
}

/// One test for the scan: two scans at once are refused with `operationBusy` on purpose.
#[test]
fn cleanup_scan_returns_categories() {
    use_own_app_data();
    let scan = scan_cleanup().expect("scan should work without admin for listing");
    assert!(!scan.items.is_empty());
    // Default scan categories must not gate on elevation.
    assert!(
        scan.items.iter().all(|item| !item.requires_admin),
        "default cleanup scan categories must not require admin"
    );
}

#[test]
fn history_records_roundtrip() {
    let folder = use_own_app_data();
    pctoolkit_core::record_history("test", "unit".into(), true, None);
    let items = pctoolkit_core::list_history();
    assert!(!items.is_empty());
    assert!(folder.join("PC Toolkit Pro").join("history.json").is_file());
}
