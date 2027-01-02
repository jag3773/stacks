use std::{env, path::Path};

use logic::lang::tr;

const CAPTURE_KEYS: &str = "<Super><Shift>n";
const GNOME_KEYS: &str = "org.gnome.settings-daemon.plugins.media-keys";
const GNOME_PATH: &str = "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/stacks-capture/";

#[derive(Debug, PartialEq)]
pub enum Shortcut {
    Bound(String),
    Unbound(String),
    Manual(String),
}

pub fn capture_shortcut(exe: &Path) -> Shortcut {
    let exe = exe.to_string_lossy();
    let command = if exe.contains(' ') { format!("'{exe}' --capture") } else { format!("{exe} --capture") };
    let gnome = !cfg!(any(test, feature = "testing"))
        && env::var("XDG_CURRENT_DESKTOP").is_ok_and(|desktop| desktop.contains("GNOME"));
    gnome.then(|| gnome_shortcut(&command)).flatten().unwrap_or(Shortcut::Manual(command))
}

fn gsettings(args: &[&str]) -> Option<String> {
    let out = crate::command("gsettings").args(args).stdin(std::process::Stdio::null()).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn gnome_shortcut(command: &str) -> Option<Shortcut> {
    let entry = format!("{GNOME_KEYS}.custom-keybinding:{GNOME_PATH}");
    let list = gsettings(&["get", GNOME_KEYS, "custom-keybindings"])?;
    let quoted = |text: &str| format!("'{}'", text.replace('\'', "\\'"));
    let Some(longer) = with_keybinding(&list, GNOME_PATH) else {
        gsettings(&["set", &entry, "command", &quoted(command)])?;
        let keys = gsettings(&["get", &entry, "binding"])?;
        let keys = keys.trim_matches('\'');
        return Some(if keys.is_empty() {
            Shortcut::Unbound(spell_keys(CAPTURE_KEYS))
        } else {
            Shortcut::Bound(spell_keys(keys))
        });
    };
    let wanted = format!("'{}'", CAPTURE_KEYS.to_lowercase());
    let others = list
        .split('\'')
        .skip(1)
        .step_by(2)
        .filter_map(|path| gsettings(&["get", &format!("{GNOME_KEYS}.custom-keybinding:{path}"), "binding"]));
    let taken = gsettings(&["list-recursively"]).is_some_and(|all| all.to_lowercase().contains(&wanted))
        || others.into_iter().any(|keys| keys.to_lowercase() == wanted);
    gsettings(&["set", &entry, "name", &quoted(tr("Stacks: capture", "Stacks : capture"))])?;
    gsettings(&["set", &entry, "command", &quoted(command)])?;
    if !taken {
        gsettings(&["set", &entry, "binding", &quoted(CAPTURE_KEYS)])?;
    }
    gsettings(&["set", GNOME_KEYS, "custom-keybindings", &longer])?;
    Some(if taken { Shortcut::Unbound(spell_keys(CAPTURE_KEYS)) } else { Shortcut::Bound(spell_keys(CAPTURE_KEYS)) })
}

fn with_keybinding(list: &str, path: &str) -> Option<String> {
    let mut paths: Vec<&str> = list.split('\'').skip(1).step_by(2).collect();
    if paths.contains(&path) {
        return None;
    }
    paths.push(path);
    Some(format!("[{}]", paths.iter().map(|p| format!("'{p}'")).collect::<Vec<_>>().join(", ")))
}

fn spell_keys(keys: &str) -> String {
    let parts = keys.split(['<', '>']).filter(|part| !part.is_empty()).map(|part| match part {
        "Shift" => tr("Shift", "Maj").to_string(),
        "Primary" | "Control" => "Ctrl".to_string(),
        _ => {
            let mut chars = part.chars();
            chars.next().map(|first| first.to_uppercase().chain(chars).collect()).unwrap_or_default()
        }
    });
    parts.collect::<Vec<_>>().join("+")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gnome_shortcut_list_gains_the_capture_once() {
        let path = "/org/gnome/x/stacks-capture/";
        assert_eq!(with_keybinding("@as []", path).as_deref(), Some("['/org/gnome/x/stacks-capture/']"));
        assert_eq!(
            with_keybinding("['/org/gnome/x/custom0/', '/org/gnome/x/custom1/']", path).as_deref(),
            Some("['/org/gnome/x/custom0/', '/org/gnome/x/custom1/', '/org/gnome/x/stacks-capture/']")
        );
        assert_eq!(with_keybinding("['/org/gnome/x/custom0/', '/org/gnome/x/stacks-capture/']", path), None);
    }

    #[test]
    fn gnome_keys_are_spelled_like_the_others() {
        assert_eq!(spell_keys("<Super><Shift>n"), "Super+Shift+N");
        assert_eq!(spell_keys("<Primary><Alt>space"), "Ctrl+Alt+Space");
        assert_eq!(spell_keys("F9"), "F9");
    }

    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "needs GNOME on the machine"]
    fn gnome_shortcut_is_registered() {
        use crate::scratch::TempDir;
        use std::fs;
        let dir = TempDir::new("gsettings");
        unsafe {
            std::env::set_var("GSETTINGS_BACKEND", "keyfile");
            std::env::set_var("XDG_CONFIG_HOME", &*dir);
        }
        assert_eq!(gnome_shortcut("/usr/bin/stacks --capture"), Some(Shortcut::Bound("Super+Shift+N".into())));
        let saved = fs::read_to_string(dir.join("glib-2.0/settings/keyfile")).unwrap();
        assert!(
            saved.contains("command='/usr/bin/stacks --capture'") && saved.contains("binding='<Super><Shift>n'"),
            "{saved}"
        );
        gsettings(&["set", &format!("{GNOME_KEYS}.custom-keybinding:{GNOME_PATH}"), "binding", "<Super>F9"]).unwrap();
        assert_eq!(gnome_shortcut("/opt/stacks --capture"), Some(Shortcut::Bound("Super+F9".into())));
        let saved = fs::read_to_string(dir.join("glib-2.0/settings/keyfile")).unwrap();
        assert!(
            saved.contains("command='/opt/stacks --capture'") && saved.matches("stacks-capture").count() == 2,
            "{saved}"
        );
    }
}
