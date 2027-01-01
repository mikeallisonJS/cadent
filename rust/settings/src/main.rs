//! `cadent-settings`: Cadent's settings window, first-run wizard and history
//! view. One window to a process, started by the resident process when the
//! window is asked for and gone when it is closed.
//!
//! `cadent-settings [--data-dir DIR] [--linked] [--session S]
//!                  [--window settings|wizard|history] [--pane NAME]`
//!
//! `--linked` says a resident process is on the other end of standard input
//! and output. Without it the window works on the files alone: it can change
//! every setting, and cannot record a hotkey, download a model or move the
//! overlay, which are the resident process's to do.

#![cfg_attr(windows, windows_subsystem = "windows")]

slint::include_modules!();

#[cfg(target_os = "linux")]
mod activate;
mod announce;
mod bridge;
mod catalog;
mod ctx;
mod download;
#[cfg(target_os = "linux")]
mod foreign;
mod history_view;
#[cfg(test)]
mod keyboard;
#[cfg(target_os = "macos")]
mod mac_menu;
mod panes;
mod settings;
mod sys;
mod theme;
mod view;
mod wizard;

use cadent::audio::Recorder;
use cadent::config::Config;
use cadent::facts::{self, Os, Session};
use cadent::link::{self, Standing, ToResident, ToWindow, Window};
use ctx::{Ctx, Machine, Shell};
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};
use std::cell::RefCell;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

const BARS: usize = 14;

struct Arguments {
    linked: bool,
    session: Session,
    window: Window,
    pane: String,
}

fn arguments() -> Arguments {
    let mut parsed = Arguments {
        linked: false,
        session: Session::whole(),
        window: Window::Settings,
        pane: String::new(),
    };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--linked" => parsed.linked = true,
            "--data-dir" => {
                if let Some(dir) = args.next() {
                    std::env::set_var("CADENT_DATA_DIR", dir);
                }
            }
            "--session" => parsed.session = Session::from_argument(&args.next().unwrap_or_default()),
            "--window" => {
                parsed.window = args
                    .next()
                    .and_then(|name| Window::parse(&name))
                    .unwrap_or(Window::Settings)
            }
            "--pane" => parsed.pane = args.next().unwrap_or_default(),
            _ => {}
        }
    }
    parsed
}

/// What a use of the window left for the event loop to do, since only it
/// holds the window.
#[derive(Default)]
struct Pending {
    copy: Option<String>,
    close: bool,
}

struct Outside {
    linked: bool,
    data_dir: PathBuf,
    pending: Rc<RefCell<Pending>>,
}

impl Shell for Outside {
    fn tell(&mut self, message: ToResident) {
        if self.linked {
            let mut out = std::io::stdout().lock();
            let _ = out.write_all(link::encode(&message).as_bytes());
            let _ = out.flush();
        }
    }

    fn open_path(&mut self, path: &Path) {
        sys::open(path, &self.data_dir);
    }

    /// On Linux the answer comes later, as the use of the window that
    /// names a file, so this asks and says nothing was chosen yet.
    fn choose_file(&mut self, start: &Path) -> Option<PathBuf> {
        #[cfg(target_os = "linux")]
        {
            sys::choose_gguf_later(start, |file| {
                let _ = slint::invoke_from_event_loop(move || {
                    LATER.with(|later| {
                        if let Some(act) = &*later.borrow() {
                            act(settings::CHOSEN_FILE, 0, &file.to_string_lossy());
                        }
                    });
                });
            });
            None
        }
        #[cfg(not(target_os = "linux"))]
        sys::choose_gguf(start)
    }

    fn copy(&mut self, text: &str) {
        self.pending.borrow_mut().copy = Some(text.to_string());
    }

    fn open_licences(&mut self) {
        sys::open_licences();
    }

    fn close(&mut self) {
        self.pending.borrow_mut().close = true;
    }
}

/// The microphone, listened to and never kept, while a page with a meter on
/// it is showing. Nothing is open at any other time, so the system's
/// microphone-in-use sign is lit only while the meter is on screen.
struct Meter {
    listening: Option<(Option<String>, Recorder)>,
    bars: Rc<VecModel<f32>>,
    off: bool,
}

impl Meter {
    fn new() -> Meter {
        Meter {
            listening: None,
            bars: Rc::new(VecModel::from(vec![0.0f32; BARS])),
            off: std::env::var_os("CADENT_UI_NO_MIC").is_some(),
        }
    }

    fn follow(&mut self, wanted: bool, device: &Option<String>) {
        let wanted = wanted && !self.off;
        let current = self.listening.as_ref().map(|(device, _)| device.clone());
        if wanted && current.as_ref() != Some(device) {
            self.stop();
            let recorder = Recorder::monitor(device.clone());
            recorder.start();
            self.listening = Some((device.clone(), recorder));
        } else if !wanted {
            self.stop();
        }
    }

    fn stop(&mut self) {
        if let Some((_, recorder)) = self.listening.take() {
            let _ = recorder.stop();
            for index in 0..BARS {
                self.bars.set_row_data(index, 0.0);
            }
        }
    }

    fn tick(&self) {
        let Some((_, recorder)) = &self.listening else {
            return;
        };
        let level = cadent::pill::meter_scale(recorder.level().get());
        for index in 0..BARS - 1 {
            let next = self.bars.row_data(index + 1).unwrap_or(0.0);
            self.bars.set_row_data(index, next);
        }
        self.bars.set_row_data(BARS - 1, level);
    }
}

/// One of the three windows, as the event loop drives it.
trait Screen {
    fn act(&mut self, ctx: &mut Ctx, id: &str, number: i32, text: &str);
    fn told(&mut self, ctx: &mut Ctx, message: ToWindow);
    fn wants_meter(&self) -> bool {
        false
    }
    fn closing(&mut self, _ctx: &mut Ctx) {}
    /// The texts a screen reader is told when they change.
    fn alerts(&self, _ctx: &Ctx) -> announce::Alerts {
        Vec::new()
    }
}

impl Screen for settings::Settings {
    fn act(&mut self, ctx: &mut Ctx, id: &str, number: i32, text: &str) {
        settings::Settings::act(self, ctx, id, number, text);
    }
    fn told(&mut self, ctx: &mut Ctx, message: ToWindow) {
        settings::Settings::told(self, ctx, message);
    }
    fn wants_meter(&self) -> bool {
        settings::Settings::wants_meter(self)
    }
    fn closing(&mut self, ctx: &mut Ctx) {
        settings::Settings::closing(self, ctx);
    }
    fn alerts(&self, _ctx: &Ctx) -> announce::Alerts {
        settings::Settings::alerts(self)
    }
}

impl Screen for wizard::Wizard {
    fn act(&mut self, ctx: &mut Ctx, id: &str, number: i32, text: &str) {
        wizard::Wizard::act(self, ctx, id, number, text);
    }
    fn told(&mut self, ctx: &mut Ctx, message: ToWindow) {
        wizard::Wizard::told(self, ctx, message);
    }
    fn wants_meter(&self) -> bool {
        wizard::Wizard::wants_meter(self)
    }
    fn closing(&mut self, ctx: &mut Ctx) {
        self.abandon(ctx);
    }
    fn alerts(&self, ctx: &Ctx) -> announce::Alerts {
        wizard::Wizard::alerts(self, ctx)
    }
}

impl Screen for history_view::HistoryView {
    fn act(&mut self, ctx: &mut Ctx, id: &str, number: i32, text: &str) {
        history_view::HistoryView::act(self, ctx, id, number, text);
    }
    fn told(&mut self, ctx: &mut Ctx, message: ToWindow) {
        history_view::HistoryView::told(self, ctx, message);
    }
}

struct Running<S> {
    ctx: Ctx,
    screen: S,
    meter: Meter,
    announcer: announce::Announcer,
    /// The last thing said aloud. The window shows it on a live region.
    said: String,
    /// The person used the window in this step, as against news arriving.
    used: bool,
}

impl<S> Running<S> {
    fn new(ctx: Ctx, screen: S, meter: Meter) -> Running<S> {
        Running {
            ctx,
            screen,
            meter,
            announcer: announce::Announcer::default(),
            said: String::new(),
            used: false,
        }
    }
}

type Step<S> = Rc<dyn Fn(&dyn Fn(&mut Running<S>))>;

/// A use of the window: which item, a number and some text.
type Act = Rc<dyn Fn(&str, i32, &str)>;

type News = Box<dyn Fn(Option<ToWindow>)>;

thread_local! {
    /// How news from the resident process reaches the window. `None` is the
    /// pipe closing, which is the resident process asking the window to go.
    static NEWS: RefCell<Option<News>> = const { RefCell::new(None) };
}

#[cfg(target_os = "linux")]
thread_local! {
    /// How an answer that could not be waited for reaches the window: the
    /// file dialog's, which arrives on another thread.
    static LATER: RefCell<Option<Act>> = const { RefCell::new(None) };
}

/// Bring the window to the front, as far as the OS lets a program do that.
/// A Wayland compositor lets a program ask and decides for itself: KWin
/// marks the window as wanting attention where it will not hand it the
/// keyboard.
fn raise<W: ComponentHandle>(ui: &W) {
    let _ = ui.window().show();
    #[cfg(target_os = "linux")]
    {
        use slint::winit_030::WinitWindowAccessor;
        let token = cadent::platform::linux::take_activation_token();
        ui.window().with_winit_window(|window| {
            window.set_minimized(false);
            match token.as_deref().map(|token| activate::with_token(window, token)) {
                Some(true) => cadent::info!("window: brought forward on the launcher's activation token"),
                Some(false) => {
                    cadent::info!("window: the activation token could not be used; asking instead");
                    window.focus_window();
                }
                None => window.focus_window(),
            }
        });
    }
    #[cfg(windows)]
    {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            IsIconic, SetForegroundWindow, ShowWindow, SW_RESTORE,
        };
        let handle = ui.window().window_handle();
        if let Ok(handle) = handle.window_handle() {
            if let RawWindowHandle::Win32(win32) = handle.as_raw() {
                let hwnd = win32.hwnd.get() as *mut core::ffi::c_void;
                unsafe {
                    if IsIconic(hwnd) != 0 {
                        ShowWindow(hwnd, SW_RESTORE);
                    }
                    SetForegroundWindow(hwnd);
                }
            }
        }
    }
}

/// Drive one window: use it, hear from the resident process, keep its looks
/// in step with the system, and leave when it is closed.
fn drive<S, W>(
    ui: W,
    running: Running<S>,
    linked: bool,
    paint: impl Fn(&W, &Running<S>) + 'static,
    copy: impl Fn(&W, &str) + 'static,
    wire: impl FnOnce(&W, Act),
    pending: Rc<RefCell<Pending>>,
) -> Result<(), slint::PlatformError>
where
    S: Screen + 'static,
    W: ComponentHandle + 'static,
    for<'a> Theme<'a>: slint::Global<'a, W>,
{
    let forced = std::env::var("CADENT_UI_LOOK").ok();
    let forced_scale = std::env::var("CADENT_UI_SCALE")
        .ok()
        .and_then(|value| value.parse::<f32>().ok());
    let running = Rc::new(RefCell::new(running));
    let weak = ui.as_weak();
    let step: Step<S> = {
        let running = running.clone();
        let pending = pending.clone();
        Rc::new(move |change: &dyn Fn(&mut Running<S>)| {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            let Ok(mut state) = running.try_borrow_mut() else {
                return;
            };
            let before = state.ctx.config.clone();
            change(&mut state);
            let restarted = std::mem::take(&mut state.used)
                .then(|| announce::restart(&before, &state.ctx.config))
                .flatten();
            let alerts = state.screen.alerts(&state.ctx);
            if let Some(words) = state.announcer.hear(alerts, restarted) {
                state.said = words;
            }
            state.ctx.peek();
            let mut system = sys::appearance();
            if let Some(scale) = forced_scale {
                system.text_scale = scale;
            }
            state.ctx.high_contrast = system.contrast.is_some() || forced.as_deref() == Some("contrast");
            let look = theme::look(&state.ctx.config.theme, &system, forced.as_deref());
            bridge::wear(&ui, &look);
            let wanted = state.screen.wants_meter();
            let device = state.ctx.config.input_device.clone();
            state.meter.follow(wanted, &device);
            paint(&ui, &state);
            let left = std::mem::take(&mut *pending.borrow_mut());
            if let Some(text) = left.copy {
                copy(&ui, &text);
            }
            if left.close {
                state.meter.stop();
                let _ = ui.window().hide();
                let _ = slint::quit_event_loop();
            }
        })
    };

    let act: Act = {
        let step = step.clone();
        Rc::new(move |id: &str, number: i32, text: &str| {
            step(&|state: &mut Running<S>| {
                state.used = true;
                state.screen.act(&mut state.ctx, id, number, text);
            });
        })
    };
    wire(&ui, act.clone());
    #[cfg(target_os = "linux")]
    LATER.with(|later| *later.borrow_mut() = Some(act.clone()));

    if let Ok(script) = std::env::var("CADENT_UI_DO") {
        for line in script.split(';').filter(|line| !line.trim().is_empty()) {
            let mut parts = line.splitn(3, ',');
            let id = parts.next().unwrap_or("").trim();
            let number = parts.next().and_then(|n| n.trim().parse().ok()).unwrap_or(0);
            act(id, number, parts.next().unwrap_or(""));
        }
    }
    step(&|_| {});

    let weak = ui.as_weak();
    let on_news = step.clone();
    NEWS.with(|news| {
        *news.borrow_mut() = Some(Box::new(move |message: Option<ToWindow>| match message {
            Some(message) => {
                let show = matches!(message, ToWindow::Show { .. });
                on_news(&|state: &mut Running<S>| state.screen.told(&mut state.ctx, message.clone()));
                if show {
                    if let Some(ui) = weak.upgrade() {
                        raise(&ui);
                    }
                }
            }
            None => {
                on_news(&|state: &mut Running<S>| {
                    state.screen.closing(&mut state.ctx);
                    state.meter.stop();
                });
                let _ = slint::quit_event_loop();
            }
        }));
    });
    if linked {
        let _ = std::thread::Builder::new()
            .name("cadent-settings-link".into())
            .spawn(|| {
                for line in std::io::stdin().lock().lines() {
                    let Ok(line) = line else {
                        break;
                    };
                    if let Some(message) = link::decode::<ToWindow>(&line) {
                        let _ = slint::invoke_from_event_loop(move || {
                            NEWS.with(|news| {
                                if let Some(news) = &*news.borrow() {
                                    news(Some(message));
                                }
                            });
                        });
                    }
                }
                let _ = slint::invoke_from_event_loop(|| {
                    NEWS.with(|news| {
                        if let Some(news) = &*news.borrow() {
                            news(None);
                        }
                    });
                });
            });
    }

    let on_close = step.clone();
    ui.window().on_close_requested(move || {
        on_close(&|state: &mut Running<S>| {
            state.screen.closing(&mut state.ctx);
            state.meter.stop();
        });
        let _ = slint::quit_event_loop();
        slint::CloseRequestResponse::HideWindow
    });

    let meter_timer = slint::Timer::default();
    let ticking = running.clone();
    meter_timer.start(slint::TimerMode::Repeated, Duration::from_millis(33), move || {
        if let Ok(state) = ticking.try_borrow() {
            state.meter.tick();
        }
    });
    let watch_timer = slint::Timer::default();
    let watching = step.clone();
    watch_timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(1000),
        move || {
            watching(&|_| {});
        },
    );
    let shown_timer = slint::Timer::default();
    let shown = running.clone();
    shown_timer.start(
        slint::TimerMode::SingleShot,
        Duration::from_millis(0),
        move || {
            if let Ok(mut state) = shown.try_borrow_mut() {
                state.ctx.shell.tell(ToResident::Shown);
            }
        },
    );
    #[cfg(target_os = "linux")]
    {
        let (weak, noted) = (ui.as_weak(), Rc::new(slint::Timer::default()));
        let stop = noted.clone();
        noted.start(
            slint::TimerMode::Repeated,
            Duration::from_millis(100),
            move || {
                let server = weak.upgrade().and_then(|ui| display_server(ui.window()));
                if let Some((server, parent)) = server {
                    cadent::info!(
                        "window: on {server}, drawn in software, {}",
                        if parent.is_empty() {
                            "with no name a portal can use"
                        } else {
                            "named for a portal's dialogs"
                        }
                    );
                    sys::dialogs_belong_to(parent);
                    stop.stop();
                }
            },
        );
    }
    if let Some(seconds) = std::env::var("CADENT_UI_QUIT_AFTER")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
    {
        let quit = slint::Timer::default();
        quit.start(slint::TimerMode::SingleShot, Duration::from_secs(seconds), || {
            let _ = slint::quit_event_loop();
        });
        std::mem::forget(quit);
    }

    if let Some(tabs) = std::env::var("CADENT_UI_TAB")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
    {
        let (weak, focus) = (ui.as_weak(), slint::Timer::default());
        focus.start(
            slint::TimerMode::SingleShot,
            Duration::from_millis(300),
            move || {
                if let Some(ui) = weak.upgrade() {
                    tab_inside(ui.window(), tabs);
                }
            },
        );
        std::mem::forget(focus);
    }

    if let Some(file) = std::env::var_os("CADENT_UI_SNAPSHOT").filter(|file| !file.is_empty()) {
        let (weak, snapshot) = (ui.as_weak(), slint::Timer::default());
        snapshot.start(
            slint::TimerMode::SingleShot,
            Duration::from_millis(snapshot_after_ms()),
            move || {
                if let Some(ui) = weak.upgrade() {
                    save_snapshot(ui.window(), std::path::Path::new(&file));
                }
            },
        );
        std::mem::forget(snapshot);
    }

    if let Some((x, y)) = std::env::var("CADENT_UI_AT").ok().and_then(|at| {
        let (x, y) = at.split_once(',')?;
        Some((x.trim().parse::<i32>().ok()?, y.trim().parse::<i32>().ok()?))
    }) {
        ui.window().set_position(slint::PhysicalPosition::new(x, y));
    }
    #[cfg(target_os = "macos")]
    let menu_timer = {
        let (weak, act, step) = (ui.as_weak(), act.clone(), step.clone());
        let about_page = (std::any::TypeId::of::<S>() == std::any::TypeId::of::<settings::Settings>())
            .then(|| settings::NAV.iter().position(|(id, _, _)| *id == "about"))
            .flatten();
        let timer = slint::Timer::default();
        timer.start(
            slint::TimerMode::SingleShot,
            Duration::from_millis(0),
            move || {
                let weak = weak.clone();
                let on_about: Option<Box<dyn Fn()>> = match about_page {
                    Some(page) => {
                        let act = act.clone();
                        Some(Box::new(move || act("nav", page as i32, "")))
                    }
                    None if linked => {
                        let step = step.clone();
                        Some(Box::new(move || {
                            step(&|state: &mut Running<S>| {
                                state.ctx.shell.tell(ToResident::Open {
                                    window: Window::Settings,
                                    pane: "about".into(),
                                })
                            })
                        }))
                    }
                    None => None,
                };
                mac_menu::install(
                    Box::new(move |command, command_held| {
                        if let Some(ui) = weak.upgrade() {
                            press(ui.window(), command, command_held);
                        }
                    }),
                    on_about,
                );
            },
        );
        timer
    };
    ui.show()?;
    slint::run_event_loop()?;
    #[cfg(target_os = "macos")]
    drop(menu_timer);
    drop((meter_timer, watch_timer, shown_timer));
    Ok(())
}

/// An Edit menu's command, given to the window as the keys of its shortcut.
/// The toolkit calls Command "control" on a Mac. When the menu was chosen
/// with the pointer nobody is holding Command, so it is pressed for the
/// length of the command; when the shortcut was typed, the window has seen
/// Command and Shift go down already.
#[cfg(target_os = "macos")]
fn press(window: &slint::Window, command: mac_menu::Edit, command_held: bool) {
    use slint::platform::{Key, WindowEvent};
    let (letter, shift) = command.key();
    let mut modifiers: Vec<SharedString> = Vec::new();
    if !command_held {
        modifiers.push(Key::Control.into());
        if shift {
            modifiers.push(Key::Shift.into());
        }
    }
    for text in &modifiers {
        let _ = window.dispatch_event_with_result(WindowEvent::KeyPressed { text: text.clone() });
    }
    let _ = window.dispatch_event_with_result(WindowEvent::KeyPressed { text: letter.into() });
    let _ = window.dispatch_event_with_result(WindowEvent::KeyReleased { text: letter.into() });
    for text in modifiers.iter().rev() {
        let _ = window.dispatch_event_with_result(WindowEvent::KeyReleased { text: text.clone() });
    }
}

/// Move the keyboard focus `tabs` controls on, inside this process: the
/// window is told it is active and that Tab was pressed, and the system is
/// sent nothing. With `CADENT_UI_TAB`, for a picture of the focus ring from a
/// window that is not in front.
fn tab_inside(window: &slint::Window, tabs: usize) {
    use slint::platform::{Key, WindowEvent};
    let _ = window.dispatch_event_with_result(WindowEvent::WindowActiveChanged(true));
    for _ in 0..tabs {
        let _ = window.dispatch_event_with_result(WindowEvent::KeyPressed {
            text: Key::Tab.into(),
        });
        let _ = window.dispatch_event_with_result(WindowEvent::KeyReleased {
            text: Key::Tab.into(),
        });
    }
}

/// How long a window waits before it writes its snapshot: long enough to
/// have drawn, or as long as `CADENT_UI_SNAPSHOT_AFTER_MS` says, for a
/// picture of what the window shows after something happened to it.
fn snapshot_after_ms() -> u64 {
    std::env::var("CADENT_UI_SNAPSHOT_AFTER_MS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(700)
}

/// For a capture where the screen cannot be read, as under a lock screen:
/// with `CADENT_UI_SNAPSHOT` naming a file, the window writes down its own
/// pixels, as the renderer drew them, a moment after it opens.
fn save_snapshot(window: &slint::Window, file: &std::path::Path) {
    let Ok(pixels) = window.take_snapshot() else {
        return;
    };
    let Ok(out) = std::fs::File::create(file) else {
        return;
    };
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(out), pixels.width(), pixels.height());
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    if let Ok(mut writer) = encoder.write_header() {
        let _ = writer.write_image_data(pixels.as_bytes());
    }
}

/// The display server the window is on, and the window as a portal wants it
/// named, once the window exists. An X window is named by its id. A Wayland
/// one is exported through `xdg-foreign` and named by the handle it is
/// given; where the compositor has none, a dialog over it has no parent.
#[cfg(target_os = "linux")]
fn display_server(window: &slint::Window) -> Option<(&'static str, String)> {
    use raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle};
    thread_local! {
        static EXPORTED: RefCell<Option<foreign::Exported>> = const { RefCell::new(None) };
    }
    let handle = window.window_handle();
    match handle.window_handle().ok()?.as_raw() {
        RawWindowHandle::Wayland(surface) => {
            let parent = match handle.display_handle().ok()?.as_raw() {
                RawDisplayHandle::Wayland(display) => {
                    let exported =
                        unsafe { foreign::export(display.display.as_ptr(), surface.surface.as_ptr()) };
                    let parent = exported.as_ref().map(foreign::Exported::parent);
                    EXPORTED.with(|kept| *kept.borrow_mut() = exported);
                    parent.unwrap_or_default()
                }
                _ => String::new(),
            };
            Some(("Wayland", parent))
        }
        RawWindowHandle::Xlib(x) => Some(("X11", format!("x11:{:x}", x.window))),
        RawWindowHandle::Xcb(x) => Some(("X11", format!("x11:{:x}", x.window.get()))),
        _ => Some(("a display server the toolkit did not name", String::new())),
    }
}

fn shared(text: &str) -> SharedString {
    SharedString::from(text)
}

/// For a test that must not take the keyboard from whoever is at the
/// machine: with `CADENT_UI_NO_ACTIVATE` set, a window opens without
/// becoming the active one. On Linux every window is also given Cadent's
/// desktop id, as its Wayland app id and as its X11 class, which is what a
/// launcher entry's `StartupWMClass` is matched against; the X11 instance is
/// the program's name. The toolkit's own way of naming a window leaves the
/// instance empty, so it is not used.
fn choose_backend() {
    let quiet = std::env::var_os("CADENT_UI_NO_ACTIVATE").is_some();
    #[cfg(target_os = "macos")]
    {
        let builder = i_slint_backend_winit::Backend::builder()
            .with_renderer_name("software")
            .with_event_loop_builder(mac_event_loop(quiet))
            .with_default_menu_bar(false);
        let builder = if quiet {
            builder.with_window_attributes_hook(|attributes| attributes.with_active(false))
        } else {
            builder
        };
        if let Ok(backend) = builder.build() {
            let _ = slint::platform::set_platform(Box::new(backend));
        }
    }
    #[cfg(not(target_os = "macos"))]
    choose_backend_elsewhere(quiet);
}

#[cfg(not(target_os = "macos"))]
fn choose_backend_elsewhere(quiet: bool) {
    if !quiet && !cfg!(any(target_os = "macos", target_os = "linux")) {
        return;
    }
    let selector = slint::BackendSelector::new();
    let selector = if quiet || cfg!(target_os = "linux") {
        selector.with_winit_window_attributes_hook(move |attributes| {
            let attributes = if quiet {
                attributes.with_active(false)
            } else {
                attributes
            };
            #[cfg(target_os = "linux")]
            let attributes = {
                use slint::winit_030::winit::platform::x11::WindowAttributesExtX11;
                attributes.with_name(cadent::platform::portal::app_id(), "cadent-settings")
            };
            attributes
        })
    } else {
        selector
    };
    let _ = selector.select();
}

/// The event loop of a Mac app that brings its own menu bar
/// (`mac_menu`), in place of the toolkit's, which has no Edit or Window menu.
/// The toolkit puts its own menu bar back each time a window becomes active
/// unless its backend is built with that switched off, which only the
/// backend's own builder can do; hence `choose_backend` on macOS.
/// With `quiet`, it is also an app that starts where it is: on macOS a
/// window that is not active is not enough, because an app comes to the
/// front as it starts and brings its window with it.
#[cfg(target_os = "macos")]
fn mac_event_loop(quiet: bool) -> slint::winit_030::EventLoopBuilder {
    use slint::winit_030::winit::event_loop::EventLoop;
    use slint::winit_030::winit::platform::macos::EventLoopBuilderExtMacOS;
    let mut builder = EventLoop::<slint::winit_030::SlintEvent>::with_user_event();
    builder.with_default_menu(false);
    if quiet {
        builder.with_activate_ignoring_other_apps(false);
    }
    builder
}

/// The resident process waits for its signals on a thread of its own and
/// so keeps them blocked everywhere else, and a process it starts inherits
/// that. A window must still end when it is asked to in the ordinary way.
#[cfg(unix)]
fn take_signals_again() {
    unsafe {
        let mut none: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut none);
        libc::sigprocmask(libc::SIG_SETMASK, &none, std::ptr::null_mut());
    }
}

fn main() -> Result<(), slint::PlatformError> {
    #[cfg(unix)]
    take_signals_again();
    let arguments = arguments();
    choose_backend();
    let data_dir = cadent::config::data_dir();
    let _ = std::fs::create_dir_all(&data_dir);
    cadent::log::init(&data_dir.join("cadent-settings.log"));
    let pending = Rc::new(RefCell::new(Pending::default()));
    let mut ctx = Ctx {
        facts: facts::facts(Os::current(), &arguments.session),
        session: arguments.session.clone(),
        config: Config::default(),
        on_disk: None,
        issues: Vec::new(),
        readable: true,
        standing: Standing {
            speech_ready: false,
            downloading: None,
            permission_granted: true,
            autostart: false,
        },
        linked: arguments.linked,
        devices: if std::env::var_os("CADENT_UI_NO_MIC").is_some() {
            Vec::new()
        } else {
            cadent::audio::input_devices()
        },
        machine: Machine {
            ram_gb: sys::ram_gb(),
            physical_cores: cadent::speech::physical_cores(),
            metal_gpu: cfg!(target_os = "macos"),
            work_area_aspect: sys::work_area_aspect(),
        },
        high_contrast: false,
        shell: Box::new(Outside {
            linked: arguments.linked,
            data_dir: data_dir.clone(),
            pending: pending.clone(),
        }),
        data_dir,
    };
    ctx.reload();
    cadent::info!(
        "window: {} (linked: {})",
        arguments.window.as_str(),
        arguments.linked
    );

    match arguments.window {
        Window::Settings => {
            let ui = SettingsWindow::new()?;
            let screen = settings::Settings::new(&mut ctx, &arguments.pane);
            let (items, banners, modal) = (
                bridge::Items::default(),
                bridge::Items::default(),
                bridge::Items::default(),
            );
            ui.set_items(items.model());
            ui.set_banners(banners.model());
            ui.set_modal(modal.model());
            ui.set_nav(ModelRc::new(VecModel::from(
                settings::NAV
                    .iter()
                    .map(|(id, title, group)| Nav {
                        id: shared(id),
                        title: shared(title),
                        group: shared(group),
                    })
                    .collect::<Vec<_>>(),
            )));
            let meter = Meter::new();
            ui.set_bars(ModelRc::from(meter.bars.clone()));
            let last_pane = RefCell::new(usize::MAX);
            drive(
                ui,
                Running::new(ctx, screen, meter),
                arguments.linked,
                move |ui: &SettingsWindow, state| {
                    items.set(state.screen.items(&state.ctx));
                    banners.set(state.screen.banners(&state.ctx));
                    let (title, cards) = state.screen.modal(&state.ctx);
                    modal.set(cards);
                    ui.set_modal_title(shared(&title));
                    ui.set_current(state.screen.pane as i32);
                    ui.set_paused(state.ctx.config.paused);
                    ui.set_footer(state.screen.footer(&state.ctx));
                    ui.set_announcement(shared(&state.said));
                    if last_pane.replace(state.screen.pane) != state.screen.pane {
                        ui.invoke_top();
                    }
                },
                |ui, text| {
                    ui.set_to_copy(shared(text));
                    ui.invoke_copy();
                },
                |ui, act| ui.on_act(move |id, number, text| act(&id, number, &text)),
                pending,
            )
        }
        Window::Wizard => {
            let ui = WizardWindow::new()?;
            let mut screen = wizard::Wizard::new(&ctx);
            match std::env::var("CADENT_UI_STEP").ok().as_deref() {
                Some("permission") => screen.jump_to_permission(),
                Some(page) => {
                    if let Ok(page) = page.parse::<usize>() {
                        screen.jump(page);
                    }
                }
                None => {}
            }
            let items = bridge::Items::default();
            ui.set_items(items.model());
            let meter = Meter::new();
            ui.set_bars(ModelRc::from(meter.bars.clone()));
            let last_step = RefCell::new(None);
            drive(
                ui,
                Running::new(ctx, screen, meter),
                arguments.linked,
                move |ui: &WizardWindow, state| {
                    let step = state.screen.step();
                    if last_step.replace(Some(step)) != Some(step) {
                        items.set(Vec::new());
                    }
                    items.set(state.screen.items(&state.ctx));
                    let frame = state.screen.frame();
                    ui.set_heading(shared(&frame.heading));
                    ui.set_dots(shared(&frame.dots));
                    ui.set_status(shared(&frame.status));
                    ui.set_can_back(frame.can_back);
                    ui.set_can_skip(frame.can_skip);
                    ui.set_can_next(frame.can_next);
                    ui.set_next_label(shared(frame.next_label));
                    ui.set_announcement(shared(&state.said));
                },
                |_, _| {},
                |ui, act| ui.on_act(move |id, number, text| act(&id, number, &text)),
                pending,
            )
        }
        Window::History => {
            let ui = HistoryWindow::new()?;
            let screen = history_view::HistoryView::default();
            let (items, modal) = (bridge::Items::default(), bridge::Items::default());
            ui.set_items(items.model());
            ui.set_modal(modal.model());
            drive(
                ui,
                Running::new(ctx, screen, Meter::new()),
                arguments.linked,
                move |ui: &HistoryWindow, state| {
                    items.set(state.screen.items(&state.ctx));
                    let (title, cards) = state.screen.modal();
                    modal.set(cards);
                    ui.set_modal_title(shared(&title));
                },
                |ui, text| {
                    ui.set_to_copy(shared(text));
                    ui.invoke_copy();
                },
                |ui, act| ui.on_act(move |id, number, text| act(&id, number, &text)),
                pending,
            )
        }
    }
}
