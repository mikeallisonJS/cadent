//! A microphone as today's Cadent stored it on Windows, found under the name
//! this app gives it.
//!
//! Today's app lists PortAudio's input devices from every host API at once
//! and stores the name picked. So one microphone has up to four names there:
//! the Windows name in full from WASAPI and DirectSound (`Microphone (2- USB
//! Audio CODEC )`), the same cut to 31 characters by the old MME list
//! (`Microphone (2- USB Audio CODEC `), and a name of the driver's own from
//! the kernel-streaming list (`Microphone (USB Audio CODEC)`). The two
//! "device" entries that mean whatever Windows is using are there as well.
//! This app lists WASAPI's names only, in full.

/// What became of a microphone today's Cadent had chosen.
#[derive(Debug, PartialEq, Eq)]
pub enum Microphone {
    /// This app lists it under the same name.
    Same,
    /// It is this one here.
    Named(String),
    /// It is not one this app can name, for this reason.
    Default(&'static str),
}

/// How many characters the MME list keeps of a name.
const MME_NAME_LENGTH: usize = 31;
const THE_DEFAULT: [&str; 2] = ["Microsoft Sound Mapper - Input", "Primary Sound Capture Driver"];

/// `todays` among `here`, the names this app lists. A name the MME list cut
/// short is the one device here that begins with it; if two begin with it
/// there is no telling which was meant. A kernel-streaming name, and a
/// device that is not plugged in, match nothing and cannot be told apart.
pub fn todays_microphone_here(todays: &str, here: &[String]) -> Microphone {
    if here.iter().any(|name| name == todays) {
        return Microphone::Same;
    }
    if THE_DEFAULT.contains(&todays) {
        return Microphone::Default("is whatever Windows is using");
    }
    if todays.chars().count() == MME_NAME_LENGTH {
        let mut begins = here.iter().filter(|name| name.starts_with(todays));
        return match (begins.next(), begins.next()) {
            (Some(name), None) => Microphone::Named(name.clone()),
            (Some(_), Some(_)) => Microphone::Default("could be more than one microphone here"),
            _ => Microphone::Default("isn't found here"),
        };
    }
    Microphone::Default("isn't found here")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn here() -> Vec<String> {
        [
            "Microphone (2- USB Audio CODEC )",
            "Microphone (HD Pro Webcam C920)",
            "Microphone (Steam Streaming Microphone)",
        ]
        .map(String::from)
        .to_vec()
    }

    #[test]
    fn a_name_in_full_is_the_same_and_one_the_old_list_cut_short_is_found_by_how_it_begins() {
        let found = |name: &str| todays_microphone_here(name, &here());
        assert_eq!(found("Microphone (2- USB Audio CODEC )"), Microphone::Same);
        assert_eq!(found("Microphone (HD Pro Webcam C920)"), Microphone::Same);
        assert_eq!(
            found("Microphone (2- USB Audio CODEC "),
            Microphone::Named("Microphone (2- USB Audio CODEC )".into())
        );
        assert_eq!(
            found("Microphone (Steam Streaming Mic"),
            Microphone::Named("Microphone (Steam Streaming Microphone)".into())
        );
    }

    #[test]
    fn the_two_names_for_whatever_windows_is_using_become_the_default() {
        for name in ["Microsoft Sound Mapper - Input", "Primary Sound Capture Driver"] {
            assert_eq!(
                todays_microphone_here(name, &here()),
                Microphone::Default("is whatever Windows is using")
            );
        }
    }

    #[test]
    fn a_drivers_own_name_and_a_microphone_that_is_not_there_become_the_default() {
        let found = |name: &str| todays_microphone_here(name, &here());
        assert_eq!(
            found("Microphone (USB Audio CODEC)"),
            Microphone::Default("isn't found here")
        );
        assert_eq!(
            found("Microphone (Realtek HD Audio Mic input)"),
            Microphone::Default("isn't found here")
        );
        assert_eq!(
            found("Microphone (Blue Yeti)"),
            Microphone::Default("isn't found here")
        );
        assert_eq!(
            found("Microphone (Blue Yeti Nano USB "),
            Microphone::Default("isn't found here")
        );
        assert_eq!(
            found("Microphone (2- USB"),
            Microphone::Default("isn't found here")
        );
    }

    #[test]
    fn a_cut_name_that_two_microphones_begin_with_is_not_guessed_at() {
        let two = [
            "Microphone (Focusrite Scarlett 2i2 USB)",
            "Microphone (Focusrite Scarlett 2i4 USB)",
        ]
        .map(String::from);
        assert_eq!(
            todays_microphone_here("Microphone (Focusrite Scarlett ", &two),
            Microphone::Default("could be more than one microphone here")
        );
    }
}
