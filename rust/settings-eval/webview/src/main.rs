//! Cadent's General settings page as a page in the system webview (WebView2
//! on Windows), through `wry`.
//!
//! Evidence for one question: which toolkit the on-demand settings window
//! should use. It is the page only; nothing it shows is saved.
//!
//! `cadent-settings-webview [light|dark|contrast] [seconds-to-stay-open]`

#![cfg_attr(windows, windows_subsystem = "windows")]

use std::time::{Duration, Instant};
use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoop};
use tao::window::WindowBuilder;
use wry::WebViewBuilder;

const PAGE: &str = include_str!("general.html");

fn main() -> wry::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let theme = args.first().cloned().unwrap_or_else(|| "dark".into());
    let until = args
        .get(1)
        .and_then(|s| s.parse::<u64>().ok())
        .map(|seconds| Instant::now() + Duration::from_secs(seconds));
    let event_loop = EventLoop::new();
    let window = WindowBuilder::new()
        .with_title("Cadent Settings (webview)")
        .with_inner_size(LogicalSize::new(720.0, 700.0))
        .build(&event_loop)
        .expect("a window");
    let data_dir = std::env::temp_dir().join("cadent-settings-webview");
    let mut context = wry::WebContext::new(Some(data_dir));
    let _webview = WebViewBuilder::new_with_web_context(&mut context)
        .with_html(PAGE.replace("{{theme}}", &theme))
        .build(&window)?;
    event_loop.run(move |event, _, control_flow| {
        *control_flow = match until {
            Some(at) if Instant::now() >= at => ControlFlow::Exit,
            Some(_) => ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(250)),
            None => ControlFlow::Wait,
        };
        if let Event::WindowEvent {
            event: WindowEvent::CloseRequested,
            ..
        } = event
        {
            *control_flow = ControlFlow::Exit;
        }
    })
}
