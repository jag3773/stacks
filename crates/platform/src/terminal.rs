use std::{env, path::Path};

fn terminals(os: &str, dir: &str, preferred: Option<&str>) -> Vec<(String, Vec<String>)> {
    let command = |program: &str, args: &[&str]| (program.to_string(), args.iter().map(|a| a.to_string()).collect());
    match os {
        "macos" => vec![command("open", &["-a", "Terminal", dir])],
        "windows" => vec![command("wt", &["-d", dir]), command("cmd", &["/c", "start", "cmd"])],
        _ => {
            let mut all: Vec<_> = preferred.iter().map(|p| command(p, &[])).collect();
            all.extend([
                command("xdg-terminal-exec", &[]),
                command("x-terminal-emulator", &[]),
                command("gnome-terminal", &["--working-directory", dir]),
                command("ptyxis", &["--new-window", "-d", dir]),
                command("kgx", &["--working-directory", dir]),
                command("konsole", &["--workdir", dir]),
                command("kitty", &[]),
                command("alacritty", &[]),
                command("foot", &[]),
                command("wezterm", &["start", "--cwd", dir]),
                command("xterm", &[]),
            ]);
            all
        }
    }
}

pub fn open_terminal(dir: &Path) -> bool {
    let preferred = env::var("TERMINAL").ok().filter(|t| !t.trim().is_empty());
    let found = terminals(env::consts::OS, &dir.to_string_lossy(), preferred.as_deref());
    !cfg!(any(test, feature = "testing"))
        && found.into_iter().any(|(program, args)| {
            let child = crate::command(&program).args(args).current_dir(dir).stdin(std::process::Stdio::null()).spawn();
            child.map(|mut child| std::thread::spawn(move || child.wait())).is_ok()
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_terminal_of_the_system() {
        let programs =
            |os, preferred| terminals(os, "/coffre", preferred).into_iter().map(|(p, _)| p).collect::<Vec<_>>();
        assert_eq!(
            terminals("macos", "/coffre", None),
            [("open".to_string(), vec!["-a".to_string(), "Terminal".into(), "/coffre".into()])]
        );
        assert_eq!(programs("windows", Some("kitty")), ["wt", "cmd"]);
        assert_eq!(programs("linux", Some("foot"))[..2], ["foot", "xdg-terminal-exec"]);
        assert_eq!(programs("linux", None)[0], "xdg-terminal-exec");
        let gnome = terminals("linux", "/coffre", None).into_iter().find(|(p, _)| p == "gnome-terminal").unwrap();
        assert_eq!(gnome.1, ["--working-directory", "/coffre"]);
    }
}
