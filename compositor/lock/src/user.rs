//! Whose session this is.

pub struct User {
    /// The login name PAM checks the password of.
    pub login: String,
    /// The name to show.
    pub shown: String,
    /// The home folder, where the person's picture may be; empty when not known.
    pub home: String,
}

fn from_passwd(passwd: &str, uid: u32) -> Option<User> {
    passwd.lines().filter(|l| !l.starts_with('#')).find_map(|line| {
        let fields: Vec<&str> = line.split(':').collect();
        let [login, _, id, _, about, home, ..] = fields[..] else { return None };
        if id.parse::<u32>() != Ok(uid) || login.is_empty() {
            return None;
        }
        let full = about.split(',').next().unwrap_or("").trim();
        Some(User { login: login.into(), shown: if full.is_empty() { login.into() } else { full.into() }, home: home.into() })
    })
}

/// The account this program runs as: from the system's user list, not from the environment, which others can set. The
/// environment's `USER` serves only for accounts that are not in that list (a company directory).
pub fn current() -> Option<User> {
    // asked of the system, not read from /proc/self, whose owner changes when the memory is made private
    let uid = zohara_lock_sys::user_id();
    std::fs::read_to_string("/etc/passwd")
        .ok()
        .and_then(|p| from_passwd(&p, uid))
        .or_else(|| std::env::var("USER").ok().filter(|u| !u.is_empty()).map(|u| User { login: u.clone(), shown: u, home: String::new() }))
}

/// Whether `passwd -S` says that the account has no password (`NP`). Anything else, or no answer, is no.
fn says_no_password(status: &str, login: &str) -> bool {
    let mut words = status.split_whitespace();
    words.next() == Some(login) && words.next() == Some("NP")
}

/// Whether this account has no password at all: then Enter alone is a try worth sending. The system's own password check
/// still decides. Everyone may ask `passwd` about their own account. May take a moment: not for the drawing thread.
pub fn has_no_password(login: &str) -> bool {
    std::process::Command::new("/usr/bin/passwd")
        .arg("-S")
        .env("LC_ALL", "C")
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .is_ok_and(|out| out.status.success() && says_no_password(&String::from_utf8_lossy(&out.stdout), login))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_clear_word_means_no_password() {
        assert!(says_no_password("kid NP 2026-12-25 -1 -1 -1 -1\n", "kid"));
        for other in ["kid P 2026-12-25 0 99999 7 -1", "kid L 2026-12-25", "root NP 2026-12-25", "NP", "kid", "", "NP NP2"] {
            assert!(!says_no_password(other, "kid"), "{other}");
        }
    }

    #[test]
    fn the_account_by_number() {
        let p = "root:x:0:0:root:/root:/bin/bash\n# x\nbad line\nzed:x:1000:1000:Zed Example,,,:/home/zed:/bin/bash\n";
        let u = from_passwd(p, 1000).unwrap();
        assert_eq!((u.login.as_str(), u.shown.as_str()), ("zed", "Zed Example"));
        assert_eq!(from_passwd(p, 0).unwrap().shown, "root");
        assert!(from_passwd(p, 5).is_none());
    }
}
