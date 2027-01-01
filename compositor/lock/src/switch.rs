//! Switch user: the display manager shows its sign-in screen beside this session, which stays locked. Offered only
//! when the computer has more than one person. The command is fixed; only the seat's name comes from the session.

use std::process::Command;

/// Whether `/etc/passwd` lists more than one person who can sign in.
pub fn several_people(passwd: &str) -> bool {
    let person = |line: &&str| {
        let parts: Vec<&str> = line.split(':').collect();
        let uid = parts.get(2).and_then(|u| u.parse::<u32>().ok()).unwrap_or(0);
        let shell = parts.get(6).copied().unwrap_or_default();
        (1000..60000).contains(&uid) && !shell.ends_with("/nologin") && !shell.ends_with("/false")
    };
    passwd.lines().filter(person).count() > 1
}

/// Asks the display manager (SDDM) for its sign-in screen on this seat.
pub fn command(seat: Option<&str>) -> Vec<String> {
    let seat = seat.filter(|s| s.starts_with("/org/freedesktop/DisplayManager/Seat")).unwrap_or("/org/freedesktop/DisplayManager/Seat0");
    ["busctl", "--system", "call", "org.freedesktop.DisplayManager", seat, "org.freedesktop.DisplayManager.Seat", "SwitchToGreeter"]
        .map(str::to_owned)
        .to_vec()
}

pub fn run() {
    let words = command(std::env::var("XDG_SEAT_PATH").ok().as_deref());
    match Command::new(&words[0]).args(&words[1..]).spawn() {
        Ok(mut child) => {
            let _ = std::thread::Builder::new().name("switch".into()).spawn(move || {
                let _ = child.wait();
            });
        }
        Err(e) => eprintln!("zohara-lock: could not switch user: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_people_who_can_sign_in_count() {
        let one = "root:x:0:0::/root:/bin/bash\nali:x:1000:1000::/home/ali:/bin/bash\nsvc:x:1001:1001::/:/usr/bin/nologin\n";
        assert!(!several_people(one));
        assert!(several_people(&format!("{one}sara:x:1002:1002::/home/sara:/bin/zsh\n")));
        assert_eq!(command(Some("/tmp/x"))[4], "/org/freedesktop/DisplayManager/Seat0");
        assert_eq!(command(Some("/org/freedesktop/DisplayManager/Seat1"))[4], "/org/freedesktop/DisplayManager/Seat1");
    }
}
