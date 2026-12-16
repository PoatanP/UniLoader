//! The Microsoft sign-in window, like the official launcher's. It runs in
//! its own process (`uniloader --sign-in URL REDIRECT`) so its event loop
//! doesn't clash with the main window's. When Microsoft redirects to
//! REDIRECT, the full URL is printed to stdout and the process exits 0;
//! closing the window exits 2.

use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::window::WindowBuilder;
use wry::{PageLoadEvent, WebContext, WebViewBuilder};

pub fn run(url: &str, redirect: &str) -> ! {
    let event_loop = EventLoopBuilder::<String>::with_user_event().build();
    let window = match WindowBuilder::new()
        .with_title("Sign in with Microsoft")
        .with_inner_size(LogicalSize::new(520.0, 680.0))
        .with_resizable(true)
        .build(&event_loop)
    {
        Ok(w) => w,
        Err(_) => std::process::exit(3),
    };
    // Keep the sign-in browser's data with UniLoader's, not next to the exe.
    let mut context = WebContext::new(Some(uniloader_core::paths::data_dir().join("webview")));
    let (p1, p2) = (event_loop.create_proxy(), event_loop.create_proxy());
    let (r1, r2) = (redirect.to_string(), redirect.to_string());
    let webview = WebViewBuilder::new_with_web_context(&mut context)
        .with_url(url)
        .with_navigation_handler(move |u: String| {
            if u.starts_with(&r1) {
                let _ = p1.send_event(u);
                false
            } else {
                true
            }
        })
        .with_on_page_load_handler(move |ev, u| {
            if matches!(ev, PageLoadEvent::Started) && u.starts_with(&r2) {
                let _ = p2.send_event(u);
            }
        })
        .build(&window);
    // No WebView2 runtime: let the app fall back to the code sign-in.
    let Ok(webview) = webview else { std::process::exit(3) };
    event_loop.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        let _ = &webview;
        match event {
            Event::UserEvent(u) => {
                println!("{u}");
                std::process::exit(0)
            }
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => std::process::exit(2),
            _ => {}
        }
    });
}
