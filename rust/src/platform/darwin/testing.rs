//! What the bench and the live checks drive the resident process with: a
//! window to dictate into, a driver that holds a chord, and a report of the
//! grants. None of it runs unless asked for by name.

use super::ffi::{
    CGEventSourceSecondsSinceLastEventType, CGPreflightListenEventAccess, CGPreflightScreenCaptureAccess,
    ANY_INPUT_EVENT, HID_SYSTEM_STATE,
};
use super::focus::{accessibility_granted, frontmost, identity, screen_locked, secure_input_notice};
use super::input::post_chord;
use super::{overlay, shell};
use crate::keys::{keys_for, mac_keycode_for_keysym};
use crate::pill::{self, State};
use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, ProtocolObject};
use objc2::{msg_send, sel, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationOptions, NSApplicationActivationPolicy, NSBackingStoreType,
    NSEventMask, NSMenu, NSMenuItem, NSPasteboard, NSPasteboardItem, NSPasteboardWriting, NSTextView,
    NSWindow, NSWindowStyleMask,
};
use objc2_foundation::{NSArray, NSData, NSDate, NSDefaultRunLoopMode, NSPoint, NSRect, NSSize, NSString};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Seconds since anyone last touched the keyboard or the mouse.
pub fn idle_seconds() -> f64 {
    unsafe { CGEventSourceSecondsSinceLastEventType(HID_SYSTEM_STATE, ANY_INPUT_EVENT) }
}

/// Seconds since the pointer last moved, clicked or scrolled. Cadent's test
/// drivers never post such an event, so this is a person's doing alone.
pub fn pointer_idle_seconds() -> f64 {
    const POINTER_EVENTS: [u32; 11] = [1, 2, 3, 4, 5, 6, 7, 22, 25, 26, 27];
    POINTER_EVENTS
        .iter()
        .map(|kind| unsafe { CGEventSourceSecondsSinceLastEventType(HID_SYSTEM_STATE, *kind) })
        .fold(f64::INFINITY, f64::min)
}

/// How long the keyboard must have been quiet as well, for the window to
/// come forward. Short, because the driver's own key presses count.
const QUIET_KEYS_S: f64 = 3.0;

fn frontmost_pid() -> Option<i32> {
    frontmost().map(|app| app.processIdentifier())
}

/// The microphone grant, read without asking for it.
fn microphone_grant() -> &'static str {
    let framework = c"/System/Library/Frameworks/AVFoundation.framework/AVFoundation";
    unsafe { libc::dlopen(framework.as_ptr(), libc::RTLD_LAZY) };
    let Some(device) = AnyClass::get(c"AVCaptureDevice") else {
        return "unknown";
    };
    let audio = NSString::from_str("soun");
    let status: isize = unsafe { msg_send![device, authorizationStatusForMediaType: &*audio] };
    match status {
        0 => "not-determined",
        1 => "restricted",
        2 => "denied",
        3 => "authorized",
        _ => "unknown",
    }
}

fn granted(yes: bool) -> &'static str {
    if yes {
        "granted"
    } else {
        "missing"
    }
}

/// `cadent permissions`: the grants as macOS sees this process. Asks for nothing.
pub fn permissions() -> i32 {
    println!(
        "accessibility={} input_monitoring={} screen_recording={} microphone={} secure_input={:?} screen_locked={} frontmost={} input={}",
        granted(accessibility_granted()),
        granted(unsafe { CGPreflightListenEventAccess() }),
        granted(unsafe { CGPreflightScreenCaptureAccess() }),
        microphone_grant(),
        secure_input_notice().unwrap_or_else(|| "off".into()),
        screen_locked(),
        frontmost().map(|app| identity(&app)).unwrap_or_default(),
        crate::audio::default_input().unwrap_or_else(|| "none".into()),
    );
    0
}

/// `cadent press-keys <combo> <hold-ms> <pid>`: hold a chord as a keyboard
/// would, but only while `pid` is the app in front. The keys are let go the
/// moment it is not.
pub fn press_keys(combo: &str, hold: Duration, only_into: i32) -> i32 {
    let keysyms = match keys_for(combo) {
        Ok(keysyms) => keysyms,
        Err(e) => {
            eprintln!("cadent: {e}");
            return 2;
        }
    };
    let codes: Vec<u16> = keysyms
        .iter()
        .filter_map(|k| mac_keycode_for_keysym(*k))
        .collect();
    if frontmost_pid() != Some(only_into) {
        eprintln!("cadent: process {only_into} is not in front; nothing was pressed");
        return 3;
    }
    if !accessibility_granted() {
        eprintln!("cadent: no Accessibility permission; macOS would drop the keys");
        return 1;
    }
    let started = Instant::now();
    let held = post_chord(&codes, false, || {
        while started.elapsed() < hold && frontmost_pid() == Some(only_into) {
            std::thread::sleep(Duration::from_millis(20));
        }
    });
    match held {
        Ok(()) if started.elapsed() < hold => {
            eprintln!("cadent: process {only_into} left the front; the keys were let go early");
            4
        }
        Ok(()) => {
            println!("pressed {combo} for {} ms", hold.as_millis());
            0
        }
        Err(e) => {
            eprintln!("cadent: {e}");
            1
        }
    }
}

fn record(log: &Path, line: &str) {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(log) {
        let _ = writeln!(file, "{{\"t\": {:.3}, {line}}}", now.as_secs_f64());
    }
}

/// Cmd+V and its neighbours are menu key equivalents: a window in an app
/// with no Edit menu does not paste.
fn edit_menu(mtm: MainThreadMarker) -> Retained<NSMenu> {
    let bar = NSMenu::new(mtm);
    let edit = NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str("Edit"));
    for (title, action, key) in [
        ("Cut", sel!(cut:), "x"),
        ("Copy", sel!(copy:), "c"),
        ("Paste", sel!(paste:), "v"),
        ("Select All", sel!(selectAll:), "a"),
    ] {
        let item = unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(mtm),
                &NSString::from_str(title),
                Some(action),
                &NSString::from_str(key),
            )
        };
        edit.addItem(&item);
    }
    let holder = NSMenuItem::new(mtm);
    holder.setSubmenu(Some(&edit));
    bar.addItem(&holder);
    bar
}

/// `cadent text-target <log> <lifetime-s> <idle-s>`: a window with one text
/// box, which writes down what arrives in it. It comes to the front only when
/// nobody has touched the pointer for `idle-s` or a key for a few seconds,
/// gives the front back when it closes, and says in its log whether it got it.
pub fn text_target(log: PathBuf, lifetime: Duration, take_focus_after_idle: f64) -> i32 {
    let Some(mtm) = MainThreadMarker::new() else {
        return 1;
    };
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    app.setMainMenu(Some(&edit_menu(mtm)));
    let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(560.0, 220.0));
    let window = unsafe {
        NSWindow::initWithContentRect_styleMask_backing_defer(
            NSWindow::alloc(mtm),
            frame,
            NSWindowStyleMask::Titled | NSWindowStyleMask::Closable,
            NSBackingStoreType::Buffered,
            false,
        )
    };
    unsafe { window.setReleasedWhenClosed(false) };
    window.setTitle(&NSString::from_str("cadent test target"));
    window.center();
    let text = NSTextView::initWithFrame(NSTextView::alloc(mtm), frame);
    text.setRichText(false);
    text.setAutomaticQuoteSubstitutionEnabled(false);
    text.setAutomaticDashSubstitutionEnabled(false);
    text.setAutomaticTextReplacementEnabled(false);
    text.setAutomaticSpellingCorrectionEnabled(false);
    window.setContentView(Some(&text));

    let before = frontmost();
    let idle = pointer_idle_seconds();
    let me = std::process::id() as i32;
    if idle >= take_focus_after_idle && idle_seconds() >= QUIET_KEYS_S.min(take_focus_after_idle) {
        window.makeKeyAndOrderFront(None);
        window.makeFirstResponder(Some(&text));
        #[allow(deprecated)]
        app.activateIgnoringOtherApps(true);
    } else {
        window.orderFrontRegardless();
    }

    let started = Instant::now();
    let mut announced = false;
    let mut last = String::new();
    let mut tick = move || -> bool {
        if !announced && started.elapsed() >= Duration::from_millis(600) {
            announced = true;
            let focused = frontmost_pid() == Some(me) && window.isKeyWindow();
            record(
                &log,
                &format!("\"pid\": {me}, \"focused\": {focused}, \"idle_s\": {idle:.1}"),
            );
            println!(
                "pid={me} focused={focused} idle_s={idle:.1} window={}",
                window.windowNumber()
            );
        }
        let now = text.string().to_string();
        if now != last {
            let quoted = serde_json::to_string(&now).unwrap_or_default();
            record(
                &log,
                &format!("\"text\": {quoted}, \"front\": {}", frontmost_pid() == Some(me)),
            );
            last = now;
        }
        if started.elapsed() < lifetime {
            return true;
        }
        let was_front = frontmost_pid() == Some(me);
        window.close();
        if let (true, Some(before)) = (was_front, &before) {
            before.activateWithOptions(NSApplicationActivationOptions::empty());
        }
        false
    };
    app.finishLaunching();
    loop {
        let until = NSDate::dateWithTimeIntervalSinceNow(0.05);
        while let Some(event) = app.nextEventMatchingMask_untilDate_inMode_dequeue(
            NSEventMask::Any,
            Some(&until),
            unsafe { NSDefaultRunLoopMode },
            true,
        ) {
            app.sendEvent(&event);
        }
        if !tick() {
            return 0;
        }
    }
}

/// `cadent clipboard types` prints what kinds of data the clipboard holds
/// and its change count, never the data. `cadent clipboard clear` empties it,
/// which is how a test puts back a clipboard it found empty.
pub fn clipboard(verb: &str) -> i32 {
    let pasteboard = NSPasteboard::generalPasteboard();
    match verb {
        "types" => {
            let types: Vec<String> = pasteboard
                .types()
                .map(|types| types.iter().map(|t| t.to_string()).collect())
                .unwrap_or_default();
            println!("types={types:?} change_count={}", pasteboard.changeCount());
            0
        }
        "clear" => {
            pasteboard.clearContents();
            0
        }
        _ => 2,
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len() / 2)
        .filter_map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).ok())
        .collect()
}

/// `cadent clipboard save <file>`: every item on the clipboard and every
/// kind of data each holds, written to `file` and never printed.
pub fn clipboard_save(file: &Path) -> i32 {
    let items: Vec<Vec<(String, String)>> = NSPasteboard::generalPasteboard()
        .pasteboardItems()
        .map(|items| {
            items
                .iter()
                .map(|item| {
                    item.types()
                        .iter()
                        .filter_map(|kind| Some((kind.to_string(), hex(&item.dataForType(&kind)?.to_vec()))))
                        .collect()
                })
                .collect()
        })
        .unwrap_or_default();
    let kinds: usize = items.iter().map(Vec::len).sum();
    match std::fs::write(file, serde_json::to_vec(&items).unwrap_or_default()) {
        Ok(()) => {
            println!("saved {} items, {kinds} kinds of data", items.len());
            0
        }
        Err(e) => {
            eprintln!("cadent: {e}");
            1
        }
    }
}

/// `cadent clipboard restore <file>`: put back exactly what `save` found,
/// an empty clipboard included.
pub fn clipboard_restore(file: &Path) -> i32 {
    let Some(items) = std::fs::read(file)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Vec<Vec<(String, String)>>>(&bytes).ok())
    else {
        eprintln!("cadent: {} holds no saved clipboard", file.display());
        return 1;
    };
    let pasteboard = NSPasteboard::generalPasteboard();
    pasteboard.clearContents();
    let restored: Vec<Retained<NSPasteboardItem>> = items
        .iter()
        .map(|kinds| {
            let item = NSPasteboardItem::new();
            for (kind, data) in kinds {
                item.setData_forType(&NSData::with_bytes(&unhex(data)), &NSString::from_str(kind));
            }
            item
        })
        .collect();
    if !restored.is_empty() {
        let writers: Vec<&ProtocolObject<dyn NSPasteboardWriting>> = restored
            .iter()
            .map(|item| ProtocolObject::from_ref(&**item))
            .collect();
        if !pasteboard.writeObjects(&NSArray::from_slice(&writers)) {
            eprintln!("cadent: the clipboard refused what was saved");
            return 1;
        }
    }
    println!("restored {} items", items.len());
    0
}

/// `cadent pill-fade`: put the pill up and take it away with no dictation,
/// and print how opaque and how wide its panel is every hundredth of a
/// second: a state that fades in, a wider one, away, and recording, which is
/// there at once. One line for each change: when the opacity first reached
/// its end and when the width did.
pub fn pill_fade() -> i32 {
    let Some(mtm) = MainThreadMarker::new() else {
        return 1;
    };
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    std::thread::spawn(move || {
        let steps = [
            (
                "transcribing comes up",
                pill::frame(State::Transcribing, false, ""),
                1.0,
            ),
            (
                "a wider failure takes its place",
                pill::frame(State::Failure, false, "The speech model is still loading"),
                1.0,
            ),
            ("hidden", pill::frame(State::Hidden, false, ""), 0.0),
            (
                "recording comes up",
                pill::frame(State::Recording, false, ""),
                1.0,
            ),
            ("hidden again", pill::frame(State::Hidden, false, ""), 0.0),
        ];
        for (name, frame, end) in steps {
            let (readings, read) = std::sync::mpsc::channel();
            let began = std::time::Instant::now();
            DispatchQueue::main().exec_async(move || {
                if let Some(mtm) = MainThreadMarker::new() {
                    overlay::show(mtm, frame);
                }
            });
            for _ in 0..45 {
                let readings = readings.clone();
                DispatchQueue::main().exec_async(move || {
                    if let Some(mtm) = MainThreadMarker::new() {
                        let _ = readings.send((began.elapsed(), overlay::opacity_and_width(mtm)));
                    }
                });
                std::thread::sleep(Duration::from_millis(10));
            }
            drop(readings);
            let seen: Vec<(Duration, (f64, f64))> = read.iter().collect();
            let (first_opacity, first_width) = seen.first().map(|r| r.1).unwrap_or_default();
            let last_width = seen.last().map(|r| r.1 .1).unwrap_or_default();
            let settled = |done: &dyn Fn(&(f64, f64)) -> bool| {
                seen.iter()
                    .find(|(_, reading)| done(reading))
                    .map(|(at, _)| format!("{} ms", at.as_millis()))
                    .unwrap_or_else(|| "never".into())
            };
            let distinct = seen
                .iter()
                .map(|(_, (opacity, _))| (opacity * 1000.0).round() as i64)
                .collect::<std::collections::BTreeSet<_>>()
                .len();
            println!(
                "{name}: opacity {first_opacity:.2} at the first reading, {end:.2} by {}, {distinct} different opacities seen; width {first_width:.0} at the first reading, {last_width:.0} by {}",
                settled(&|reading| (reading.0 - end).abs() < 0.001),
                settled(&|reading| end == 0.0 || (reading.1 - last_width).abs() < 0.5),
            );
            std::thread::sleep(Duration::from_millis(250));
        }
        DispatchQueue::main().exec_async(|| {
            if let Some(mtm) = MainThreadMarker::new() {
                super::stop_app(mtm);
            }
        });
    });
    app.run();
    0
}

/// `cadent shown-check [<dir>]`: put up the status item and the pill with no
/// dictation, and print what AppKit and the window server say of each: where
/// it is, whether any of it is unobscured on screen, and who is in front.
/// With a directory, each view's own drawing is saved there as a PNG.
pub fn shown_check(pictures: Option<PathBuf>) -> i32 {
    let Some(mtm) = MainThreadMarker::new() else {
        return 1;
    };
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    let before = frontmost_pid();
    let (commands, _unheard) = std::sync::mpsc::channel();
    shell::show_tray(crate::tray::View::starting(), commands);
    std::thread::spawn(move || {
        let on_main = |work: Box<dyn FnOnce(MainThreadMarker) + Send>| {
            DispatchQueue::main().exec_async(move || {
                if let Some(mtm) = MainThreadMarker::new() {
                    work(mtm);
                }
            });
        };
        for mark in [
            crate::tray::Mark::Attention,
            crate::tray::Mark::Ready,
            crate::tray::Mark::Paused,
        ] {
            shell::change_view(move |view| view.mark = mark);
            std::thread::sleep(Duration::from_millis(900));
            let pictures = pictures.clone();
            on_main(Box::new(move |mtm| {
                println!("{}", shell::describe_tray(mtm, pictures.as_deref()));
            }));
        }
        let frames = [
            ("recording", pill::frame(State::Recording, false, "")),
            ("recording-cleanup", pill::frame(State::Recording, true, "")),
            ("transcribing", pill::frame(State::Transcribing, false, "")),
            ("cleaning", pill::frame(State::Cleaning, true, "")),
            ("paused", pill::frame(State::Paused, false, "")),
            ("cancelled", pill::frame(State::Cancelled, false, "")),
            ("failure", pill::frame(State::Failure, false, "")),
            (
                "failure-long",
                pill::frame(
                    State::Failure,
                    false,
                    "The speech model is still loading, try again in a moment",
                ),
            ),
            ("hidden", pill::frame(State::Hidden, false, "")),
        ];
        let level = crate::audio::Level::default();
        let heard = level.clone();
        on_main(Box::new(move |_| {
            crate::platform::Pill::set_level(&overlay::DarwinPill, heard)
        }));
        for (name, frame) in frames {
            let pictures = pictures.clone();
            let state = frame.state;
            level.set(if name == "recording" { 0.2 } else { 0.0 });
            on_main(Box::new(move |mtm| overlay::show(mtm, frame)));
            std::thread::sleep(Duration::from_millis(700));
            on_main(Box::new(move |mtm| {
                println!("{}", overlay::describe(mtm, pictures.as_deref(), name));
            }));
            std::thread::sleep(Duration::from_millis(300));
            let front = frontmost_pid();
            println!(
                "  after {state:?}: frontmost_unchanged={} cadent_in_front={}",
                front == before,
                front == Some(std::process::id() as i32)
            );
        }
        shell::hide_tray();
        on_main(Box::new(super::stop_app));
    });
    app.run();
    0
}
