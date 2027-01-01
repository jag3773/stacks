#![cfg_attr(windows, windows_subsystem = "windows")]
#![cfg_attr(test, allow(clippy::disallowed_methods))]

mod actions;
mod shell;
mod ui;
mod views;

use logic::lang;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("mcp") {
        if !lang::speak_english() {
            eprintln!("stacks mcp: the language was already fixed, texts may come in French");
        }
        std::process::exit(mcp::run(&args[1..]));
    }
    lang::speak(platform::locale::system_is_french());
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
