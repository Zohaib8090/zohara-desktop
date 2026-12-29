//! Where the programs that are given a connection of our own (the screen, the keyboard, the lock), or the pictures of the
//! screen, are run from: the system's folders, which only the administrator writes. The PATH often starts with a folder of
//! the person's own (`~/.local/bin`), which any program of theirs can write to, so a program put there under the same name
//! would be given what the real one is.

use std::path::{Path, PathBuf};

/// The packaged programs' folder, then the one for programs installed by hand.
const DIRS: [&str; 2] = ["/usr/bin", "/usr/local/bin"];

/// `name` as it is to be run: a whole path as it is, a bare name from the system's folders. None for a path that is not
/// whole (it would come from the working directory), or a name no system folder has.
pub fn find(name: &str) -> Option<PathBuf> {
    find_in(name, |p| p.is_file())
}

fn find_in(name: &str, is_file: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    if name.contains('/') {
        return Path::new(name).is_absolute().then(|| PathBuf::from(name));
    }
    DIRS.iter().map(|d| Path::new(d).join(name)).find(|p| !name.is_empty() && is_file(p))
}

/// The same as a list of folders, for a search made elsewhere.
pub fn path_list() -> std::ffi::OsString {
    DIRS.join(":").into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bare_name_comes_from_the_systems_folders_and_never_from_the_path() {
        let there = |p: &Path| p == Path::new("/usr/local/bin/kanshi") || p == Path::new("/home/me/.local/bin/grim");
        assert_eq!(find_in("kanshi", there), Some("/usr/local/bin/kanshi".into()));
        assert_eq!(find_in("grim", there), None, "one of the person's own folder is not looked at");
        assert_eq!(find_in("zohara-lock", |_| true), Some("/usr/bin/zohara-lock".into()), "the packaged one first");
        assert_eq!(find_in("", |_| true), None);
    }

    #[test]
    fn a_whole_path_is_taken_as_it_is_and_a_part_of_one_is_not() {
        assert_eq!(find_in("/home/me/bin/shot", |_| false), Some("/home/me/bin/shot".into()));
        assert_eq!(find_in("./shot", |_| true), None);
        assert_eq!(find_in("bin/shot", |_| true), None);
    }
}
