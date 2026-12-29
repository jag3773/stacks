//! Stacks: a fast, minimal Markdown note-taking app. apps/desktop/ARCHITECTURE.md maps the code.

// No console behind the window on Windows.
#![cfg_attr(windows, windows_subsystem = "windows")]
#![cfg_attr(test, allow(clippy::disallowed_methods))] // tests build their own folders

mod actions;
mod shell;
mod ui;
mod views;

use logic::lang;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // `stacks mcp` is a Model Context Protocol server on stdio: no window, no gpui.
    if args.first().map(String::as_str) == Some("mcp") {
        // Before any `tr`: the language of the library it serves is fixed here, once.
        if !lang::speak_english() {
            eprintln!("stacks mcp: the language was already fixed, texts may come in French");
        }
        std::process::exit(mcp::run(&args[1..]));
    }
    lang::speak(platform::locale::system_is_french());
    // The window has no console on Windows: the last panic is kept in the config folder.
    let report = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        platform::config::keep(
            platform::config::File::Crash,
            &format!("stacks {}\n{info}\n", env!("CARGO_PKG_VERSION")),
        );
        report(info);
    }));
    shell::run();
}
