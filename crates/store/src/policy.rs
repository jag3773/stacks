//! What is scanned: the one place that decides whether a file or a folder is indexed, only listed, or
//! left alone. The scan, the watcher, the file tree and the index all ask `ScanPolicy::judge`.

use std::path::Path;

use logic::{
    path::VaultPath,
    sync::filter::{self, Rules},
};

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
    /// Not scanned, not watched, not searched, and not in the lists: the guide (`book/src/vault.md`) says which
    /// folders. Opened as a vault of its own, such a folder shows its notes.
    Skip,
}

#[derive(Clone, Debug, PartialEq)]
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
    /// The vault is open for sync: these rules take the place of all of the above. Hidden files are seen, `.obsidian` may
    /// be written, and no link is followed. Set by `ScanPolicy::for_sync` alone.
    pub(crate) sync: Option<Rules>,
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
            sync: None,
        }
    }

    /// What sync sees: whatever `rules` let through.
    pub fn for_sync(rules: Rules) -> ScanPolicy {
        ScanPolicy { sync: Some(rules), follow_outside_root: false, ..ScanPolicy::new(Profile::Notes) }
    }

    /// The policy of the vault at `root`: `Folders` for the home folder and what holds it.
    pub fn for_root(root: &Path) -> ScanPolicy {
        ScanPolicy::new(if platform::config::holds_home(root) { Profile::Folders } else { Profile::Notes })
    }

    pub fn judge(&self, entry: &EntryInfo) -> Verdict {
        let path = entry.path;
        if let Some(rules) = &self.sync {
            return match () {
                () if pruned(rules, &if entry.folder { path.clone() } else { path.parent() }) => Verdict::Skip,
                () if entry.folder => Verdict::Index,
                () if may_sync(rules, path) => Verdict::ListOnly,
                () => Verdict::Skip,
            };
        }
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

/// The rules leave out everything in `folder`, by its own name or that of a folder it is in.
pub(crate) fn pruned(rules: &Rules, folder: &VaultPath) -> bool {
    let mut at = folder.clone();
    while !at.is_root() {
        if rules.prunes(&at) {
            return true;
        }
        at = at.parent();
    }
    false
}

/// The rules let the file through, or would if it had another size: a change to it may matter.
pub(crate) fn may_sync(rules: &Rules, file: &VaultPath) -> bool {
    [0, u64::MAX].iter().any(|size| rules.judge(file, *size) == filter::Verdict::Synced)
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
    fn a_vault_open_for_sync_follows_the_rules_and_nothing_else() {
        let sync = |lines: &[&str]| ScanPolicy::for_sync(Rules::parse(lines).unwrap());
        let usual = sync(&[".git", ".obsidian/", "*.tmp", "larger:1KB"]);
        assert_eq!(judge(&usual, "a/.hidden", true), Verdict::Index);
        assert_eq!(judge(&usual, "a/.hidden/x.bin", false), Verdict::ListOnly);
        for folder in [".git", ".git/objects/ab", ".obsidian/plugins"] {
            assert_eq!(judge(&usual, folder, true), Verdict::Skip, "{folder}");
        }
        assert_eq!(judge(&usual, ".git/objects/ab/cdef", false), Verdict::Skip);
        assert_eq!(judge(&usual, "a/x.tmp", false), Verdict::Skip);
        // No rule, no exception.
        for folder in [".git", ".trash", ".obsidian", "node_modules"] {
            assert_eq!(judge(&sync(&[]), folder, true), Verdict::Index, "{folder}");
        }
        // One file of it comes back: the folder is gone into.
        assert_eq!(judge(&sync(&[".obsidian/", "!/.obsidian/app.json"]), ".obsidian", true), Verdict::Index);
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
}
