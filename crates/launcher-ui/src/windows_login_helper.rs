use std::io::Write;
use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoop};
use tao::window::WindowBuilder;
use wry::WebViewBuilder;

const HELPER_FLAG: &str = "--kova-login-helper";

const EPIC_SCRIPT: &str = r#"
(function() {
  function scan() {
    var text = document.body ? (document.body.innerText || document.body.textContent || '') : '';
    if (text.indexOf('authorizationCode') !== -1 && window.ipc && window.ipc.postMessage) {
      window.ipc.postMessage(text);
    }
  }
  window.addEventListener('load', scan);
  setInterval(scan, 500);
})();
"#;

pub fn run_if_requested() -> Option<i32> {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() != Some(HELPER_FLAG) {
        return None;
    }
    let start_url = args
        .next()
        .unwrap_or_else(|| "https://auth.gog.com/".to_string());
    let title = args.next().unwrap_or_else(|| "Sign in".to_string());
    Some(match run_login_window(start_url, title) {
        Ok(()) => 0,
        Err(err) => {
            eprintln!("login helper failed: {err}");
            1
        }
    })
}

fn is_gog_success(url: &str) -> bool {
    url.starts_with("https://embed.gog.com/on_login_success") && url.contains("code=")
}

fn finish(payload: &str) -> ! {
    let line: String = payload
        .chars()
        .map(|c| if c == '\n' || c == '\r' { ' ' } else { c })
        .collect();
    println!("{line}");
    let _ = std::io::stdout().flush();
    std::process::exit(0);
}

fn run_login_window(
    start_url: String,
    title: String,
) -> Result<(), Box<dyn std::error::Error>> {
    let event_loop = EventLoop::new();
    let window = WindowBuilder::new()
        .with_title(title)
        .with_inner_size(LogicalSize::new(960.0, 720.0))
        .build(&event_loop)?;

    let builder = WebViewBuilder::new()
        .with_url(start_url)
        .with_navigation_handler(|url| {
            if is_gog_success(&url) {
                finish(&url);
            }
            true
        })
        .with_initialization_script(EPIC_SCRIPT)
        .with_ipc_handler(|request| {
            let body = request.body();
            if body.contains("authorizationCode") {
                finish(body);
            }
        });

    let _webview = builder.build(&window)?;

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        if let Event::WindowEvent {
            event: WindowEvent::CloseRequested,
            ..
        } = event
        {
            *control_flow = ControlFlow::Exit;
        }
    });
}
