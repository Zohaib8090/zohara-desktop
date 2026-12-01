//! What the lock screen needs from the C world: asking the system's login service (PAM) whether a password is right,
//! keeping its memory from other programs, its user number and the local time. All the unsafe code of the lock screen
//! is here.
//!
//! PAM is used the way every lock screen uses it: `pam_start` with our service name, `pam_authenticate`, `pam_end`.
//! The only thing PAM may learn from us is the password, when it asks for one without showing it.

use std::ffi::{CStr, CString, c_char, c_int, c_void};

const SUCCESS: c_int = 0;
const BUF_ERR: c_int = 5;
const CONV_ERR: c_int = 19;
const PROMPT_ECHO_OFF: c_int = 1;
const ERROR_MSG: c_int = 3;
const TEXT_INFO: c_int = 4;
/// Linux-PAM's own upper limit for one round of questions.
const MAX_MESSAGES: c_int = 32;

#[repr(C)]
struct Message {
    style: c_int,
    text: *const c_char,
}

#[repr(C)]
struct Response {
    text: *mut c_char,
    code: c_int,
}

#[repr(C)]
struct Conversation {
    talk: unsafe extern "C" fn(c_int, *mut *const Message, *mut *mut Response, *mut c_void) -> c_int,
    data: *mut c_void,
}

#[link(name = "pam")]
unsafe extern "C" {
    fn pam_start(service: *const c_char, user: *const c_char, conversation: *const Conversation, handle: *mut *mut c_void) -> c_int;
    fn pam_authenticate(handle: *mut c_void, flags: c_int) -> c_int;
    fn pam_end(handle: *mut c_void, status: c_int) -> c_int;
    fn pam_strerror(handle: *mut c_void, code: c_int) -> *const c_char;
}

/// What the conversation may use while PAM runs.
struct Context<'a> {
    password: &'a [u8],
    /// Things PAM wanted the person to read ("account locked for 10 minutes").
    said: Vec<String>,
}

/// Why the password was not accepted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    /// PAM's short reason.
    pub reason: String,
    /// What PAM asked to have shown.
    pub said: Vec<String>,
}

/// Frees answers made before something went wrong, wiping the password copies first.
///
/// # Safety
/// `answers` points to `count` entries from `calloc`, each text null or from `calloc` and NUL terminated.
unsafe fn discard(answers: *mut Response, count: usize) {
    for i in 0..count {
        // SAFETY: i is below count, the number of entries allocated.
        let text = unsafe { (*answers.add(i)).text };
        if !text.is_null() {
            // SAFETY: a non-null text is our own NUL terminated copy.
            unsafe {
                let length = libc::strlen(text);
                std::ptr::write_bytes(text, 0, length);
                libc::free(text.cast());
            }
        }
    }
    // SAFETY: allocated with calloc and not used after this.
    unsafe { libc::free(answers.cast()) };
}

/// PAM's questions. It answers a hidden-input question with the password and takes note of messages; anything else (a
/// question to be answered in the open) ends the conversation.
///
/// # Safety
/// Called by PAM with the arguments its documentation describes; `data` is the `Context` given to `pam_start`.
unsafe extern "C" fn talk(count: c_int, messages: *mut *const Message, responses: *mut *mut Response, data: *mut c_void) -> c_int {
    if count <= 0 || count > MAX_MESSAGES || messages.is_null() || responses.is_null() || data.is_null() {
        return CONV_ERR;
    }
    let count = count as usize;
    // SAFETY: `data` is the &mut Context passed to pam_start, alive for the whole of pam_authenticate, and PAM calls
    // the conversation from that same thread only.
    let context = unsafe { &mut *data.cast::<Context>() };
    // SAFETY: calloc of count entries; PAM frees it with free().
    let answers = unsafe { libc::calloc(count, std::mem::size_of::<Response>()) }.cast::<Response>();
    if answers.is_null() {
        return BUF_ERR;
    }
    for i in 0..count {
        // SAFETY: Linux-PAM passes an array of `count` pointers to messages.
        let message = unsafe { *messages.add(i) };
        if message.is_null() {
            // SAFETY: answers holds count entries made above.
            unsafe { discard(answers, count) };
            return CONV_ERR;
        }
        // SAFETY: a non-null message pointer from PAM is valid for this call.
        let (style, text) = unsafe { ((*message).style, (*message).text) };
        match style {
            PROMPT_ECHO_OFF => {
                // SAFETY: one byte more than the password, zeroed, so the copy is NUL terminated.
                let copy = unsafe { libc::calloc(context.password.len() + 1, 1) }.cast::<u8>();
                if copy.is_null() {
                    // SAFETY: answers holds count entries made above.
                    unsafe { discard(answers, count) };
                    return BUF_ERR;
                }
                // SAFETY: copy has room for the password and was just allocated, so they do not overlap; i < count.
                unsafe {
                    std::ptr::copy_nonoverlapping(context.password.as_ptr(), copy, context.password.len());
                    (*answers.add(i)).text = copy.cast();
                }
            }
            ERROR_MSG | TEXT_INFO => {
                if !text.is_null() {
                    // SAFETY: PAM's message text is a NUL terminated string.
                    let said = unsafe { CStr::from_ptr(text) }.to_string_lossy().into_owned();
                    context.said.push(said);
                }
            }
            _ => {
                // SAFETY: answers holds count entries made above.
                unsafe { discard(answers, count) };
                return CONV_ERR;
            }
        }
    }
    // SAFETY: responses is a valid place for PAM to receive the array, which it now owns.
    unsafe { *responses = answers };
    SUCCESS
}

/// Asks PAM service `service` whether `password` is `user`'s. Blocks, possibly for seconds after a wrong password.
pub fn check_password(service: &str, user: &str, password: &[u8]) -> Result<(), Refused> {
    let refused = |reason: &str| Refused { reason: reason.into(), said: Vec::new() };
    // a NUL byte would silently cut the password short
    if password.contains(&0) {
        return Err(refused("the password cannot contain that character"));
    }
    let (Ok(service), Ok(user)) = (CString::new(service), CString::new(user)) else { return Err(refused("bad name")) };
    let mut context = Context { password, said: Vec::new() };
    let conversation = Conversation { talk, data: (&raw mut context).cast() };
    let mut handle: *mut c_void = std::ptr::null_mut();
    // SAFETY: the strings and the conversation outlive the handle, which is ended before this function returns.
    let started = unsafe { pam_start(service.as_ptr(), user.as_ptr(), &raw const conversation, &raw mut handle) };
    if started != SUCCESS || handle.is_null() {
        return Err(refused("the password service did not start"));
    }
    // SAFETY: handle came from a successful pam_start.
    let result = unsafe { pam_authenticate(handle, 0) };
    let reason = if result == SUCCESS {
        None
    } else {
        // SAFETY: valid handle; the returned string is static or owned by PAM until pam_end, and is copied here.
        let text = unsafe { pam_strerror(handle, result) };
        // SAFETY: a non-null result of pam_strerror is NUL terminated.
        Some(if text.is_null() { "not accepted".to_string() } else { unsafe { CStr::from_ptr(text) }.to_string_lossy().into_owned() })
    };
    // SAFETY: handle is valid and not used again.
    unsafe { pam_end(handle, result) };
    match reason {
        None => Ok(()),
        Some(reason) => Err(Refused { reason, said: context.said }),
    }
}

/// Keeps this program's memory, which will hold a password, from the rest of the person's programs: no core dump and
/// no reading through `/proc` or a debugger. False when the system refused.
pub fn keep_memory_private() -> bool {
    let none = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
    // SAFETY: setrlimit only reads the structure.
    let no_core = unsafe { libc::setrlimit(libc::RLIMIT_CORE, &raw const none) } == 0;
    // SAFETY: PR_SET_DUMPABLE takes plain numbers.
    let not_dumpable = unsafe { libc::prctl(libc::PR_SET_DUMPABLE, 0 as libc::c_ulong, 0 as libc::c_ulong, 0 as libc::c_ulong, 0 as libc::c_ulong) } == 0;
    no_core && not_dumpable
}

/// The number of the account this program runs as.
pub fn user_id() -> u32 {
    // SAFETY: getuid takes nothing and cannot fail.
    unsafe { libc::getuid() }
}

/// The local time now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalTime {
    pub hour: u8,
    pub minute: u8,
    /// 0 is Sunday.
    pub weekday: u8,
    pub day: u8,
    /// 1 to 12.
    pub month: u8,
}

pub fn local_time() -> Option<LocalTime> {
    // SAFETY: time with a null argument only returns the time.
    let now = unsafe { libc::time(std::ptr::null_mut()) };
    // SAFETY: all zero is a valid `tm` to be overwritten.
    let mut parts: libc::tm = unsafe { std::mem::zeroed() };
    // SAFETY: both pointers are valid; localtime_r writes only into `parts`.
    if unsafe { libc::localtime_r(&raw const now, &raw mut parts) }.is_null() {
        return None;
    }
    Some(LocalTime {
        hour: parts.tm_hour.clamp(0, 23) as u8,
        minute: parts.tm_min.clamp(0, 59) as u8,
        weekday: parts.tm_wday.clamp(0, 6) as u8,
        day: parts.tm_mday.clamp(1, 31) as u8,
        month: (parts.tm_mon.clamp(0, 11) + 1) as u8,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_password_with_a_nul_byte_is_refused_before_pam() {
        assert!(check_password("zohara-lock", "nobody", b"ab\0cd").is_err());
    }

    #[test]
    fn a_service_that_denies_is_a_refusal_not_a_crash() {
        // a service with no file falls back to PAM's "other", which denies
        let refused = check_password("zohara-no-such-service", "nobody", b"anything").unwrap_err();
        assert!(!refused.reason.is_empty());
    }

    #[test]
    fn memory_can_be_made_private() {
        let uid = user_id();
        assert!(keep_memory_private());
        // the number must not come from files that change owner with this
        assert_eq!(user_id(), uid);
    }

    #[test]
    fn the_time_is_in_range() {
        let t = local_time().unwrap();
        assert!(t.hour < 24 && t.minute < 60 && (1..=12).contains(&t.month));
    }
}
