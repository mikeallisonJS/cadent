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
    /// It is not connected, and Windows knows it under this name, which is
    /// the one this app will list when it is. The choice is kept.
    Away(String),
    /// It is not one this app can ever name, for this reason.
    Default(&'static str),
}

/// How many characters the MME list keeps of a name.
const MME_NAME_LENGTH: usize = 31;
const THE_DEFAULT: [&str; 2] = ["Microsoft Sound Mapper - Input", "Primary Sound Capture Driver"];

/// `todays` among `here`, the names this app lists now, and `known`, the
/// names Windows has for every microphone it knows of, connected or not
/// (`known_microphones`). A name the MME list cut short is the one device
/// that begins with it: one that is here if there is one, else one that
/// Windows knows; if two begin with it there is no telling which was meant.
/// A name Windows knows that is not here is a microphone that is not
/// connected, and is kept. A name Windows does not know at all is a
/// kernel-streaming name, or a device this PC has forgotten: the default.
pub fn todays_microphone_here(todays: &str, here: &[String], known: &[String]) -> Microphone {
    if here.iter().any(|name| name == todays) {
        return Microphone::Same;
    }
    if THE_DEFAULT.contains(&todays) {
        return Microphone::Default("is whatever Windows is using");
    }
    if todays.chars().count() == MME_NAME_LENGTH {
        let beginning = |names: &[String]| {
            let mut found: Vec<String> = names
                .iter()
                .filter(|name| name.starts_with(todays))
                .cloned()
                .collect();
            found.sort();
            found.dedup();
            found
        };
        return match (beginning(here).as_slice(), beginning(known).as_slice()) {
            ([name], _) => Microphone::Named(name.clone()),
            ([], [name]) => Microphone::Away(name.clone()),
            ([], []) => Microphone::Default("isn't one Windows knows here"),
            _ => Microphone::Default("could be more than one microphone here"),
        };
    }
    if known.iter().any(|name| name == todays) {
        return Microphone::Away(todays.to_string());
    }
    Microphone::Default("isn't one Windows knows here")
}

/// The name of every microphone Windows knows of on this PC, connected or
/// not: what `cpal` lists, and the ones that are unplugged, switched off or
/// away. Asked of Windows on a thread of its own, so that the caller's
/// thread is left to choose how it uses COM. Empty if Windows will not say.
pub fn known_microphones() -> Vec<String> {
    use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
    use windows::Win32::Media::Audio::{
        eCapture, IMMDeviceEnumerator, MMDeviceEnumerator, DEVICE_STATE, DEVICE_STATEMASK_ALL,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED, STGM_READ,
    };
    let asked = std::thread::spawn(|| unsafe {
        if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
            return Vec::new();
        }
        let names = (|| -> windows::core::Result<Vec<String>> {
            let enumerator: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let devices = enumerator.EnumAudioEndpoints(eCapture, DEVICE_STATE(DEVICE_STATEMASK_ALL))?;
            let mut names = Vec::new();
            for index in 0..devices.GetCount()? {
                let named = devices
                    .Item(index)
                    .and_then(|device| device.OpenPropertyStore(STGM_READ))
                    .and_then(|store| store.GetValue(&PKEY_Device_FriendlyName));
                if let Ok(name) = named {
                    names.push(name.to_string());
                }
            }
            Ok(names)
        })()
        .unwrap_or_default();
        CoUninitialize();
        names
    });
    let mut names: Vec<String> = asked
        .join()
        .unwrap_or_default()
        .into_iter()
        .filter(|name| !name.is_empty())
        .collect();
    names.sort();
    names.dedup();
    names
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

    /// What Windows knows: everything that is here, and a headset and a
    /// second webcam that are not connected.
    fn known() -> Vec<String> {
        let mut known = here();
        known.extend(
            [
                "Headset (WH-1000XM6)",
                "Microphone (Logitech BRIO Ultra HD Webcam)",
            ]
            .map(String::from),
        );
        known
    }

    fn found(name: &str) -> Microphone {
        todays_microphone_here(name, &here(), &known())
    }

    #[test]
    fn a_name_in_full_is_the_same_and_one_the_old_list_cut_short_is_found_by_how_it_begins() {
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
    fn a_microphone_that_is_not_connected_is_kept_under_the_name_it_will_have_when_it_is() {
        assert_eq!(
            found("Headset (WH-1000XM6)"),
            Microphone::Away("Headset (WH-1000XM6)".into())
        );
        assert_eq!("Microphone (Logitech BRIO Ultra".chars().count(), 31);
        assert_eq!(
            found("Microphone (Logitech BRIO Ultra"),
            Microphone::Away("Microphone (Logitech BRIO Ultra HD Webcam)".into())
        );
    }

    #[test]
    fn the_two_names_for_whatever_windows_is_using_become_the_default() {
        for name in ["Microsoft Sound Mapper - Input", "Primary Sound Capture Driver"] {
            assert_eq!(found(name), Microphone::Default("is whatever Windows is using"));
        }
    }

    #[test]
    fn a_name_windows_does_not_know_becomes_the_default() {
        let unknown = Microphone::Default("isn't one Windows knows here");
        assert_eq!(found("Microphone (USB Audio CODEC)"), unknown);
        assert_eq!(found("Microphone (Realtek HD Audio Mic input)"), unknown);
        assert_eq!(found("Microphone (Blue Yeti)"), unknown);
        assert_eq!(found("Microphone (Blue Yeti Nano USB "), unknown);
        assert_eq!(found("Microphone (2- USB"), unknown);
        assert_eq!(
            todays_microphone_here("Headset (WH-1000XM6)", &here(), &[]),
            unknown,
            "with nothing from Windows, a name that is not here cannot be vouched for"
        );
    }

    #[test]
    fn a_cut_name_that_two_microphones_begin_with_is_not_guessed_at() {
        let two = [
            "Microphone (Focusrite Scarlett 2i2 USB)",
            "Microphone (Focusrite Scarlett 2i4 USB)",
        ]
        .map(String::from);
        let ambiguous = Microphone::Default("could be more than one microphone here");
        assert_eq!(
            todays_microphone_here("Microphone (Focusrite Scarlett ", &two, &two),
            ambiguous
        );
        assert_eq!(
            todays_microphone_here("Microphone (Focusrite Scarlett ", &[], &two),
            ambiguous
        );
        assert_eq!(
            todays_microphone_here("Microphone (Focusrite Scarlett ", &two[..1], &two),
            Microphone::Named(two[0].clone()),
            "the one that is here is the one meant"
        );
    }

    #[test]
    fn windows_is_asked_without_failing_and_knows_at_least_what_is_listed() {
        let known = known_microphones();
        for name in crate::audio::input_devices() {
            assert!(
                known.contains(&name),
                "{name:?} is listed and not known: {known:?}"
            );
        }
    }
}
