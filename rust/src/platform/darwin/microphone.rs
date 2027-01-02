//! A microphone by the name today's Cadent stored for it on a Mac.
//!
//! Today's app stores the name PortAudio gives a device, and on macOS that
//! is Core Audio's own name for it, the one this app lists too: on the Mac
//! this was written on, "MacBook Pro Microphone" from both. So a stored name
//! is nearly always found as it stands. What can differ is the edge of it,
//! since each library makes its own copy of the string, and whether the
//! device is there at all: a headset that is not connected is listed by
//! neither.

/// What became of a stored microphone among the ones listed here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Microphone {
    /// Listed here under the same name.
    Same,
    /// Listed here under this name, which differs only in its case or in
    /// blanks at its ends.
    Named(String),
    /// Not listed: it is not connected. The choice is kept for when it is,
    /// and the default one records until then.
    Away,
}

fn plain(name: &str) -> String {
    name.trim().to_lowercase()
}

pub fn todays_microphone_here(todays: &str, here: &[String]) -> Microphone {
    if here.iter().any(|name| name == todays) {
        return Microphone::Same;
    }
    match here.iter().find(|name| plain(name) == plain(todays)) {
        Some(name) => Microphone::Named(name.clone()),
        None => Microphone::Away,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_microphone_todays_app_chose_is_found_by_core_audios_name_or_is_away() {
        let here = ["MacBook Pro Microphone", "Mike’s AirPods Pro", "Scarlett 2i2 USB"]
            .map(String::from)
            .to_vec();
        let found = |name: &str| todays_microphone_here(name, &here);
        assert_eq!(found("MacBook Pro Microphone"), Microphone::Same);
        assert_eq!(found("Mike’s AirPods Pro"), Microphone::Same);
        assert_eq!(
            found("Scarlett 2i2 USB "),
            Microphone::Named("Scarlett 2i2 USB".into())
        );
        assert_eq!(
            found("macbook pro microphone"),
            Microphone::Named("MacBook Pro Microphone".into())
        );
        assert_eq!(found("Blue Yeti"), Microphone::Away);
        assert_eq!(found("Mike's AirPods Pro"), Microphone::Away);
        assert_eq!(
            todays_microphone_here("MacBook Pro Microphone", &[]),
            Microphone::Away
        );
    }
}
