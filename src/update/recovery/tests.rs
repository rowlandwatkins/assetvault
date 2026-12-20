//! Synthetic directory swaps only. Never send a real installation to Trash.
use super::*;

struct Fixture {
    root: tempfile::TempDir,
    target: PathBuf,
    history: PathBuf,
}

fn app(dir: &Path, version: &str) {
    fs::create_dir_all(dir).unwrap();
    fs::write(dir.join("app"), version).unwrap();
}

impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let target = root.path().join("AssetVault.app");
        let history = root.path().join("receipt.json");
        app(&target, "0");
        Self {
            root,
            target,
            history,
        }
    }

    fn stage(&self, n: u32) -> PathBuf {
        let dir = self.root.path().join(format!(".assetvault-update-{n}"));
        #[cfg(target_os = "macos")]
        let path = dir.join("AssetVault.app");
        #[cfg(target_os = "linux")]
        let path = dir.join("candidate/AssetVault-linux-x86_64");
        #[cfg(windows)]
        let path = dir.join("candidate");
        app(&path, &n.to_string());
        path
    }

    fn swap(&self, n: u32) -> PathBuf {
        let staged = self.stage(n);
        let mut receipt = Receipt::prepare(&self.target, &staged, &n.to_string()).unwrap();
        receipt.previous = (n - 1).to_string();
        assert!(receipt.ready(&self.target, &staged));
        let old = self.root.path().join("old");
        fs::rename(&self.target, &old).unwrap();
        fs::rename(&staged, &self.target).unwrap();
        fs::rename(old, &receipt.backup).unwrap();
        let backup = receipt.backup.clone();
        let mut history = History::load(&self.history);
        history.pending = Some(receipt);
        history.save(&self.history).unwrap();
        backup
    }

    fn confirm(&self, version: &str) -> Option<Launch> {
        confirm(self.target.clone(), self.history.clone(), version)
    }

    #[cfg(unix)]
    fn chain(&self) -> Launch {
        self.swap(1);
        self.confirm("1")
            .unwrap()
            .retire_with(|_| panic!("first installation"));
        self.swap(2);
        self.confirm("2")
            .unwrap()
            .retire_with(|_| panic!("unmanaged backup"));
        self.swap(3);
        self.confirm("3").unwrap()
    }
}

#[test]
fn only_the_expected_version_and_installation_can_confirm_once() {
    let f = Fixture::new();
    let backup = f.swap(1);
    assert!(f.confirm("0").is_none());
    assert!(confirm(backup.clone(), f.history.clone(), "1").is_none());
    let launch = f.confirm("1").unwrap();
    assert!(launch.updated);
    assert_eq!(launch.current.backup, backup);
    assert!(!f.confirm("1").unwrap().updated);
    fs::rename(&backup, f.root.path().join("moved")).unwrap();
    app(&backup, "0");
    assert!(f.confirm("1").is_none());
}

#[test]
fn a_candidate_or_malformed_history_does_not_become_a_backup() {
    let f = Fixture::new();
    let staged = f.stage(1);
    let receipt = Receipt::prepare(&f.target, &staged, "1").unwrap();
    assert!(!receipt.available(&f.target));
    fs::write(&f.history, b"invalid").unwrap();
    assert!(f.confirm("1").is_none());
    fs::rename(&staged, f.root.path().join("moved")).unwrap();
    app(&staged, "1");
    assert!(!receipt.ready(&f.target, &staged));
}

#[cfg(unix)]
#[test]
fn only_an_older_verified_copy_is_selected_for_trash() {
    let f = Fixture::new();
    let launch = f.chain();
    let retained = launch.current.backup.clone();
    let mut sent = None;
    launch.retire_with(|p| sent = Some(p.to_owned()));
    let sent = sent.unwrap();
    assert_eq!(fs::read(sent.join("app")).unwrap(), b"1");
    assert_eq!(fs::read(retained.join("app")).unwrap(), b"2");
    assert_eq!(fs::read(f.target.join("app")).unwrap(), b"3");
    f.confirm("3")
        .unwrap()
        .retire_with(|_| panic!("duplicate cleanup"));
}

#[cfg(unix)]
#[test]
fn added_files_changed_contents_and_redirects_disable_cleanup() {
    for case in 0..6 {
        let f = Fixture::new();
        let launch = f.chain();
        let old = &launch.older.as_ref().unwrap().backup;
        match case {
            0 => fs::write(old.join("personal"), b"mine").unwrap(),
            1 => {
                let path = old.join("app");
                let time = path.metadata().unwrap().modified().unwrap();
                fs::write(&path, b"X").unwrap();
                fs::File::options()
                    .write(true)
                    .open(path)
                    .unwrap()
                    .set_modified(time)
                    .unwrap();
            }
            2 => fs::remove_dir_all(&launch.current.backup).unwrap(),
            3 => {
                let moved = f.root.path().join("redirect");
                fs::rename(old, &moved).unwrap();
                std::os::unix::fs::symlink(moved, old).unwrap();
            }
            4 => {
                f.swap(4);
            }
            _ => fs::write(launch.current.backup.join("app"), b"changed").unwrap(),
        }
        launch.retire_with(|_| panic!("unsafe retirement for case {case}"));
    }
}
