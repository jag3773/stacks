//! What is scanned: the one place that decides whether a file or a folder is indexed, only listed, or
//! left alone. The scan, the watcher, the file tree and the index all ask `ScanPolicy::judge`.

use std::path::Path;

use logic::path::VaultPath;

/// The kind of folder a vault is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Profile {
    /// A folder of notes: everything visible in it is the user's.
    Notes,
    /// A home folder or a tree of projects: dependencies, builds and system folders are left out.
    // ponytail: only its list of folders is set. `.gitignore`, links scoped by project and the system
    // trash come when home folders are supported for good.
    Folders,
}

/// What is known of an entry of the disk when it is judged. `path` is where it is in the vault.
#[derive(Clone, Copy, Debug)]
pub struct EntryInfo<'a> {
    pub path: &'a VaultPath,
    pub folder: bool,
    pub size: u64,
    /// Reached through a symbolic link that leaves the vault.
    pub outside_root: bool,
    /// On another disk than the vault's folder.
    pub other_device: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// A note to read, or a folder to go into.
    Index,
    /// Known by its name, never read.
    ListOnly,
    /// Not scanned, not watched, not searched. It can still be browsed to and opened.
    Skip,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScanPolicy {
    pub profile: Profile,
    /// Folders left out by name, wherever they are.
    pub skip_names: Vec<String>,
    /// Indexed even if a rule says no.
    pub include: Vec<VaultPath>,
    /// Never scanned, whatever else is said.
    pub exclude: Vec<VaultPath>,
    /// Go through symbolic links that leave the vault.
    pub follow_outside_root: bool,
    /// Go into other disks mounted in the vault.
    pub cross_devices: bool,
    /// Notes larger than this are listed and not read.
    pub max_indexed_bytes: u64,
}

/// Folders that hold what programs made, not what the user wrote.
const MADE_BY_PROGRAMS: [&str; 10] =
    ["node_modules", "target", "vendor", "venv", "__pycache__", "dist", "build", "Library", "Applications", "AppData"];

impl ScanPolicy {
    pub fn new(profile: Profile) -> ScanPolicy {
        let notes = profile == Profile::Notes;
        ScanPolicy {
            profile,
            skip_names: if notes { Vec::new() } else { MADE_BY_PROGRAMS.map(String::from).to_vec() },
            include: Vec::new(),
            exclude: Vec::new(),
            follow_outside_root: notes,
            cross_devices: notes,
            max_indexed_bytes: 5_000_000,
        }
    }

    /// The policy of the vault at `root`: `Folders` for the home folder and what holds it.
    pub fn for_root(root: &Path) -> ScanPolicy {
        ScanPolicy::new(profile_of(root, platform::config::home().as_deref()))
    }

    pub fn judge(&self, entry: &EntryInfo) -> Verdict {
        let path = entry.path;
        if self.exclude.iter().any(|out| path.is_in(out)) {
            return Verdict::Skip;
        }
        let wanted = self.include.iter().any(|kept| path.is_in(kept));
        // The way to a folder that is asked for: gone through, its own files still judged one by one.
        let on_the_way = entry.folder && self.include.iter().any(|kept| kept.is_in(path));
        if !wanted && !on_the_way && self.left_out(entry) {
            return Verdict::Skip;
        }
        match () {
            () if entry.folder => Verdict::Index,
            () if path.is_note() && entry.size <= self.max_indexed_bytes => Verdict::Index,
            () if path.is_note() || self.profile == Profile::Notes => Verdict::ListOnly,
            // The other files of a home folder are countless: only those the app shows.
            () if logic::files::is_file_shown(Path::new(path.name())) => Verdict::ListOnly,
            () => Verdict::Skip,
        }
    }

    fn left_out(&self, entry: &EntryInfo) -> bool {
        let folders = if entry.folder { entry.path.clone() } else { entry.path.parent() };
        entry.path.is_hidden()
            || (entry.outside_root && !self.follow_outside_root)
            || (entry.other_device && !self.cross_devices)
            || (!self.skip_names.is_empty()
                && folders.as_str().split('/').any(|part| self.skip_names.iter().any(|name| name == part)))
    }
}

fn profile_of(root: &Path, home: Option<&Path>) -> Profile {
    let real = |path: &Path| std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    match home {
        Some(home) if real(home).starts_with(real(root)) => Profile::Folders,
        _ => Profile::Notes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn judge(policy: &ScanPolicy, path: &str, folder: bool) -> Verdict {
        let path = VaultPath::new(path).unwrap();
        policy.judge(&EntryInfo { path: &path, folder, size: 10, outside_root: false, other_device: false })
    }

    #[test]
    fn a_vault_of_notes_leaves_out_only_what_is_hidden() {
        let notes = ScanPolicy::new(Profile::Notes);
        for folder in ["Refs", "node_modules", "Library", "build"] {
            assert_eq!(judge(&notes, folder, true), Verdict::Index, "{folder}");
        }
        assert_eq!(judge(&notes, "a/b.md", false), Verdict::Index);
        assert_eq!(judge(&notes, "a/b.MD", false), Verdict::Index);
        assert_eq!(judge(&notes, "a/b.pdf", false), Verdict::ListOnly);
        for hidden in [".obsidian", ".trash", "a/.git"] {
            assert_eq!(judge(&notes, hidden, true), Verdict::Skip, "{hidden}");
        }
        assert_eq!(judge(&notes, ".trash/a.md", false), Verdict::Skip);
        assert_eq!(judge(&notes, "a/.hidden.md", false), Verdict::Skip);
    }

    #[test]
    fn a_home_folder_leaves_out_what_programs_made() {
        let home = ScanPolicy::new(Profile::Folders);
        for name in MADE_BY_PROGRAMS {
            assert_eq!(judge(&home, name, true), Verdict::Skip, "{name}");
            assert_eq!(judge(&home, &format!("work/app/{name}"), true), Verdict::Skip, "{name}");
            assert_eq!(judge(&home, &format!("work/{name}/x/README.md"), false), Verdict::Skip, "{name}");
        }
        assert_eq!(judge(&home, "Documents", true), Verdict::Index);
        assert_eq!(judge(&home, "work/app/README.md", false), Verdict::Index);
        // A note may be called like such a folder.
        assert_eq!(judge(&home, "Documents/target.md", false), Verdict::Index);
        assert_eq!(judge(&home, "Documents/a.pdf", false), Verdict::ListOnly);
        assert_eq!(judge(&home, "work/app/main.rs", false), Verdict::Skip);
    }

    #[test]
    fn what_is_asked_for_wins_over_the_rules() {
        let path = |s: &str| VaultPath::new(s).unwrap();
        let mut home = ScanPolicy::new(Profile::Folders);
        home.include = vec![path("Library/Notes")];
        home.exclude = vec![path("Music"), path("Library/Notes/old")];
        assert_eq!(judge(&home, "Library", true), Verdict::Index, "the way in");
        assert_eq!(judge(&home, "Library/a.md", false), Verdict::Skip);
        assert_eq!(judge(&home, "Library/Notes/a.md", false), Verdict::Index);
        assert_eq!(judge(&home, "Library/Notes/old", true), Verdict::Skip);
        assert_eq!(judge(&home, "Music", true), Verdict::Skip);
    }

    #[test]
    fn size_links_and_disks_count() {
        let path = VaultPath::new("a.md").unwrap();
        let entry = EntryInfo { path: &path, folder: false, size: 5_000_001, outside_root: false, other_device: false };
        let (notes, home) = (ScanPolicy::new(Profile::Notes), ScanPolicy::new(Profile::Folders));
        assert_eq!((notes.judge(&entry), home.judge(&entry)), (Verdict::ListOnly, Verdict::ListOnly));
        for entry in
            [EntryInfo { size: 1, outside_root: true, ..entry }, EntryInfo { size: 1, other_device: true, ..entry }]
        {
            assert_eq!((notes.judge(&entry), home.judge(&entry)), (Verdict::Index, Verdict::Skip));
        }
    }

    #[test]
    fn a_home_and_what_holds_it_are_not_vaults_of_notes() {
        let home = Some(Path::new("/nowhere/home/ada"));
        for (root, profile) in [
            ("/nowhere/home/ada", Profile::Folders),
            ("/nowhere/home", Profile::Folders),
            ("/", Profile::Folders),
            ("/nowhere/home/ada/Notes", Profile::Notes),
            ("/nowhere/home/adam", Profile::Notes),
        ] {
            assert_eq!(profile_of(Path::new(root), home), profile, "{root}");
        }
        assert_eq!(profile_of(Path::new("/"), None), Profile::Notes);
    }
}
