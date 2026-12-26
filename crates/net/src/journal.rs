//! Remembers on disk what is not finished, in case the panel is killed.

use std::{
    fs, io,
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
};

use perigee_core::secret::Secret;
use rustix::process::geteuid;
use serde::{Deserialize, Serialize};

use crate::{TunnelError, config_file, default_routes::Detour, hook::Hook};

const FILE: &str = "perigee-recovery.json";
const UNREAD: &str = "unread";
const VERSION: u32 = 1;
const FOR_OTHERS: u32 = 0o077;
const OUR_NETWORK: &str = "/proc/self/ns/net";
/// No container has this setting, unless it shares the network of the computer.
/// That network lasts until the computer restarts.
const ONLY_IN_OWN_NETWORK: &str = "/proc/sys/net/core/dev_weight";
/// Counts from the start of the line in `/proc/1/stat` after the name.
const POSITION_OF_START: usize = 19;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub tunnel: Option<TunnelEntry>,
    /// Has begun, and nobody knows yet how it ends.
    pub hook: Option<String>,
    /// Why the tunnel waits for an administrator.
    pub attention: Option<String>,
}

/// A tunnel that exists, or is about to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TunnelEntry {
    pub interface: String,
    pub index: u32,
    pub is_filtered: bool,
    pub has_ipv6: bool,
    pub is_going_down: bool,
    /// What leads all traffic into the tunnel.
    pub detour: Option<Detour>,
    pub pre_down: Hook,
    pub post_down: Hook,
}

impl TunnelEntry {
    pub fn without_hooks(self) -> Self {
        Self {
            pre_down: Hook::default(),
            post_down: Hook::default(),
            ..self
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Page {
    version: u32,
    place: Place,
    /// When the first program of the container started.
    container_start: Option<String>,
    #[serde(flatten)]
    entry: Entry,
}

/// Interfaces and firewall rules do not outlive the network they are in.
#[derive(PartialEq, Eq, Serialize, Deserialize)]
struct Place {
    boot: String,
    network: String,
}

impl Place {
    fn here() -> io::Result<Self> {
        let boot = fs::read_to_string("/proc/sys/kernel/random/boot_id")?;
        let network = fs::read_link(OUR_NETWORK)?;
        Ok(Self {
            boot: boot.trim().to_owned(),
            network: network.to_string_lossy().into_owned(),
        })
    }
}

/// Absent if it says nothing about the network, because the first program is in
/// another one.
fn container_start() -> Option<String> {
    let network = fs::read_link("/proc/1/ns/net").ok()?;
    if network != fs::read_link(OUR_NETWORK).ok()? {
        return None;
    }
    let about = fs::read_to_string("/proc/1/stat").ok()?;
    let (_, after_name) = about.rsplit_once(')')?;
    let start = after_name.split_whitespace().nth(POSITION_OF_START)?;
    Some(start.to_owned())
}

#[derive(Debug)]
pub struct Journal {
    path: PathBuf,
    written: Option<Entry>,
    is_unread: bool,
    is_same_network: bool,
}

impl Journal {
    pub fn new(directory: &Path) -> Self {
        Self {
            path: directory.join(FILE),
            written: None,
            is_unread: false,
            is_same_network: false,
        }
    }

    /// Does nothing while something is there that could not be read, because it
    /// may still be needed.
    pub fn write(&mut self, entry: &Entry) -> Result<(), TunnelError> {
        if self.is_unread || self.written.as_ref() == Some(entry) {
            return Ok(());
        }
        self.written = None;
        self.replace(entry).map_err(|error| self.failure(&error))?;
        self.written = Some(entry.clone());
        Ok(())
    }

    fn replace(&self, entry: &Entry) -> io::Result<()> {
        if *entry == Entry::default() {
            return match fs::remove_file(&self.path) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
                _ => Ok(()),
            };
        }
        let page = Page {
            version: VERSION,
            place: Place::here()?,
            container_start: container_start(),
            entry: entry.clone(),
        };
        let text = serde_json::to_string(&page)?;
        config_file::write(&self.path, &Secret::new(text))
    }

    /// What was not finished, as far as it still matters here.
    pub fn read(&mut self) -> Result<Entry, TunnelError> {
        let result = self.read_page();
        self.is_unread = result.is_err();
        result.map_err(|error| self.failure(&error))
    }

    /// Whether what was read is certainly about this network. A new container can
    /// have the same network number as the old one.
    pub fn is_same_network(&self) -> bool {
        self.is_same_network
    }

    pub fn is_unread(&self) -> bool {
        self.is_unread
    }

    /// Keeps what could not be read in another file, and begins a new one.
    pub fn set_unread_aside(&mut self) -> Result<(), TunnelError> {
        if self.is_unread {
            let aside = self.path.with_extension(UNREAD);
            fs::rename(&self.path, aside).map_err(|error| self.failure(&error))?;
            self.is_unread = false;
        }
        Ok(())
    }

    fn read_page(&mut self) -> io::Result<Entry> {
        let about = match fs::symlink_metadata(&self.path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Entry::default()),
            about => about?,
        };
        // It contains commands, so nobody else may have written it.
        let is_ours = about.uid() == geteuid().as_raw() || about.uid() == 0;
        let is_private = about.permissions().mode() & FOR_OTHERS == 0;
        if !about.is_file() || !is_ours || !is_private {
            return Err(io::Error::other("others can change it"));
        }
        let page: Page = serde_json::from_str(&fs::read_to_string(&self.path)?)?;
        if page.version != VERSION {
            return Err(io::Error::other("it comes from another version"));
        }
        let is_here = page.place == Place::here()?;
        let start = container_start();
        let is_same_container = start.is_some() && start == page.container_start;
        self.is_same_network =
            is_here && (is_same_container || Path::new(ONLY_IN_OWN_NETWORK).exists());
        Ok(if is_here {
            page.entry
        } else {
            Entry {
                attention: page.entry.attention,
                ..Entry::default()
            }
        })
    }

    fn failure(&self, error: &io::Error) -> TunnelError {
        TunnelError::Failed(format!("Could not use {}: {error}", self.path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry() -> Entry {
        Entry {
            tunnel: Some(TunnelEntry {
                interface: "wg0".to_owned(),
                index: 7,
                is_filtered: true,
                has_ipv6: true,
                is_going_down: false,
                detour: None,
                pre_down: Hook::default(),
                post_down: Hook::default(),
            }),
            hook: Some("PostUp".to_owned()),
            attention: Some("Look".to_owned()),
        }
    }

    #[test]
    fn what_is_written_can_be_read_after_a_crash() {
        let folder = tempfile::tempdir().unwrap();
        let read = || Journal::new(folder.path()).read().unwrap();
        assert_eq!(read(), Entry::default());
        let mut journal = Journal::new(folder.path());
        journal.write(&entry()).unwrap();
        assert_eq!(read(), entry());
        journal.write(&Entry::default()).unwrap();
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 0);
        journal.write(&Entry::default()).unwrap();
    }

    #[test]
    fn a_new_network_only_leaves_what_an_administrator_must_know() {
        let folder = tempfile::tempdir().unwrap();
        let mut journal = Journal::new(folder.path());
        journal.write(&entry()).unwrap();
        for (now, before) in [("boot", "\"boot\":\""), ("network", "\"network\":\"")] {
            let text = fs::read_to_string(&journal.path).unwrap();
            let changed = text.replace(before, &format!("{before}x"));
            assert_ne!(changed, text, "{now}");
            fs::write(&journal.path, changed).unwrap();
            let expected = Entry {
                attention: entry().attention,
                ..Entry::default()
            };
            assert_eq!(journal.read().unwrap(), expected, "{now}");
            fs::write(&journal.path, text).unwrap();
        }
    }

    #[test]
    fn what_others_could_have_written_is_refused() {
        let folder = tempfile::tempdir().unwrap();
        let mut journal = Journal::new(folder.path());
        journal.write(&entry()).unwrap();
        fs::set_permissions(&journal.path, fs::Permissions::from_mode(0o620)).unwrap();
        assert!(journal.read().is_err());

        let elsewhere = folder.path().join("elsewhere");
        fs::rename(&journal.path, &elsewhere).unwrap();
        fs::set_permissions(&elsewhere, fs::Permissions::from_mode(0o600)).unwrap();
        std::os::unix::fs::symlink(&elsewhere, &journal.path).unwrap();
        assert!(journal.read().is_err());
    }

    #[test]
    fn unreadable_text_and_other_versions_are_refused() {
        let folder = tempfile::tempdir().unwrap();
        let mut journal = Journal::new(folder.path());
        journal.write(&entry()).unwrap();
        let text = fs::read_to_string(&journal.path).unwrap();
        for changed in ["", "{}", &text.replace("\"version\":1", "\"version\":2")] {
            fs::write(&journal.path, changed).unwrap();
            assert!(journal.read().is_err(), "{changed}");
        }
    }

    #[test]
    fn a_failed_write_is_repeated() {
        let folder = tempfile::tempdir().unwrap();
        let directory = folder.path().join("missing");
        let mut journal = Journal::new(&directory);
        assert!(journal.write(&entry()).is_err());
        fs::create_dir(&directory).unwrap();
        journal.write(&entry()).unwrap();
        assert_eq!(journal.read().unwrap(), entry());
    }
}
