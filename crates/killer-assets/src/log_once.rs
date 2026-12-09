//! Warn once per key: the client drops things it does not support (effect classes, skill steps, animation sequences)
//! every time they come up, so a plain `log::warn!` would repeat every frame. With these the play log lists each
//! unsupported thing once, as a bug list.

use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};

fn seen() -> &'static Mutex<HashSet<String>> {
    static SEEN: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    SEEN.get_or_init(|| Mutex::new(HashSet::new()))
}

/// True the first time `key` is seen in this process.
pub fn first(key: &str) -> bool {
    let mut seen = seen().lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if seen.contains(key) {
        return false;
    }
    seen.insert(key.to_owned());
    true
}

/// `log::warn!` the message built by `message` once per `key`.
pub fn warn(key: &str, message: impl FnOnce() -> String) {
    if log::log_enabled!(log::Level::Warn) && first(key) {
        log::warn!("{}", message());
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_key_is_reported_once() {
        assert!(super::first("log_once test key"));
        assert!(!super::first("log_once test key"));
        assert!(super::first("log_once other key"));
    }
}
