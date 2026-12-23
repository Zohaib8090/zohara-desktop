//! Restore program (`zohara-shell-restore`): puts back any Plasma settings
//! saved to disk by `PlasmaDesktopSettings::apply`.

fn main() {
    if let Err(err) = adapter_kwin::settings::restore_saved_settings() {
        eprintln!("zohara-shell-restore: failed: {err}");
        std::process::exit(1);
    }
    println!("zohara-shell-restore: ok");
}

#[cfg(test)]
mod tests {
    #[test]
    fn restore_saved_settings_in_empty_state_is_ok() {
        let dir = std::env::temp_dir().join(format!("zohara-restore-unit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let cfg = dir.join("cfg");
        let state = dir.join("state");
        std::fs::create_dir_all(&cfg).unwrap();
        std::fs::create_dir_all(&state).unwrap();
        adapter_kwin::settings::restore_saved_settings_in(&cfg, &state).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
