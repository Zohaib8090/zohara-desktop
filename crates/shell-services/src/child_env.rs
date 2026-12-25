//! The environment of the programs the shell starts. The shell the compositor starts does not have the variables that can
//! load code into it (LD_PRELOAD, module and driver folders and so on): they reach it as `ZOHARA_HELD_<name>`, which no
//! library reads, and every program the shell starts gets them back under their own names here
//! (`compositor/src/session/shell_proc.rs` makes them: the two names below are the same there).

use std::ffi::OsString;
use std::process::Command;

const HELD: &str = "ZOHARA_HELD_";
/// The variables set for the shell alone, comma separated: a program does not get them.
const ADDED: &str = "ZOHARA_SHELL_ADDED";

/// Gives `command` the person's environment. Call it before the variables meant for that program are set.
pub fn restore(command: &mut Command) {
    restore_from(command, std::env::vars_os().collect());
}

fn restore_from(command: &mut Command, vars: Vec<(OsString, OsString)>) {
    if let Some((name, added)) = vars.iter().find(|(name, _)| name == ADDED) {
        for one in added.to_str().unwrap_or_default().split(',').filter(|a| !a.is_empty()) {
            command.env_remove(one);
        }
        command.env_remove(name);
    }
    for (name, value) in &vars {
        if let Some(real) = name.to_str().and_then(|n| n.strip_prefix(HELD)) {
            command.env_remove(name);
            if !real.is_empty() {
                command.env(real, value);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn changes(vars: &[(&str, &str)]) -> BTreeMap<String, Option<String>> {
        let mut command = Command::new("true");
        restore_from(&mut command, vars.iter().map(|(n, v)| (n.into(), v.into())).collect());
        command.get_envs().map(|(n, v)| (n.to_str().unwrap().into(), v.map(|v| v.to_str().unwrap().into()))).collect()
    }

    #[test]
    fn held_variables_come_back_and_the_shells_own_go() {
        let env = changes(&[
            ("ZOHARA_SHELL_ADDED", "GDK_DISABLE,VK_LOADER_LAYERS_DISABLE"),
            ("GDK_DISABLE", "gl,vulkan"),
            ("ZOHARA_HELD_GDK_DISABLE", "gl"),
            ("VK_LOADER_LAYERS_DISABLE", "~implicit~"),
            ("ZOHARA_HELD_LD_PRELOAD", "/a.so"),
            ("HOME", "/home/x"),
        ]);
        assert_eq!(env["LD_PRELOAD"].as_deref(), Some("/a.so"));
        assert_eq!(env["GDK_DISABLE"].as_deref(), Some("gl"), "the person's own value");
        assert_eq!(env["VK_LOADER_LAYERS_DISABLE"], None, "set for the shell alone");
        assert_eq!(env["ZOHARA_HELD_LD_PRELOAD"], None);
        assert_eq!(env["ZOHARA_SHELL_ADDED"], None);
        assert!(!env.contains_key("HOME"), "the rest is inherited as it is");
    }

    #[test]
    fn a_shell_started_by_hand_changes_nothing() {
        assert!(changes(&[("GDK_DISABLE", "gl"), ("LD_PRELOAD", "/a.so")]).is_empty());
    }
}
