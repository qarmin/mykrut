//! The mounted file systems by what stands behind them, read from the table of the kernel without touching them: a server
//! that is gone never answers. A search does not walk into servers and what the kernel makes up (`/proc`, `/sys`), and
//! listing the folder of a server takes no thread of the shared pool.

use std::{
    collections::HashSet,
    os::unix::ffi::OsStringExt as _,
    path::{Path, PathBuf},
};

const MOUNT_TABLE: &str = "/proc/self/mountinfo";
/// Of a line of the table: where it is mounted, and what stands before the type of the file system.
const MOUNT_POINT_FIELD: usize = 4;
const TYPE_MARK: &str = "-";

const MADE_UP: [&str; 18] = [
    "binfmt_misc",
    "bpf",
    "cgroup",
    "cgroup2",
    "configfs",
    "debugfs",
    "devpts",
    "devtmpfs",
    "efivarfs",
    "fusectl",
    "hugetlbfs",
    "mqueue",
    "proc",
    "pstore",
    "rpc_pipefs",
    "securityfs",
    "sysfs",
    "tracefs",
];
/// `autofs` is a place where a server is mounted once somebody looks into it.
const SERVERS: [&str; 10] = [
    "autofs", "nfs", "nfs4", "cifs", "smb3", "smbfs", "ceph", "afs", "ncpfs", "9p",
];
/// Programs behind a FUSE mount are mostly servers too (sshfs, rclone, gvfs), but for these.
const FUSE: &str = "fuse.";
const LOCAL_FUSE: [&str; 6] = ["mergerfs", "encfs", "gocryptfs", "cryfs", "bindfs", "unionfs"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Behind {
    Disk,
    Server,
    Kernel,
}

impl Behind {
    fn of(kind: &str) -> Self {
        if MADE_UP.contains(&kind) {
            return Self::Kernel;
        }
        let server = SERVERS.contains(&kind)
            || kind
                .strip_prefix(FUSE)
                .is_some_and(|program| !LOCAL_FUSE.contains(&program));
        if server { Self::Server } else { Self::Disk }
    }
}

/// The table writes a blank as `\040`.
fn unescaped(field: &str) -> PathBuf {
    let raw = field.as_bytes();
    let mut bytes = Vec::with_capacity(raw.len());
    let mut at = 0;
    while let Some(&byte) = raw.get(at) {
        let code = (byte == b'\\')
            .then(|| field.get(at + 1..at + 4))
            .flatten()
            .and_then(|digits| u8::from_str_radix(digits, 8).ok());
        bytes.push(code.unwrap_or(byte));
        at += if code.is_some() { 4 } else { 1 };
    }
    std::ffi::OsString::from_vec(bytes).into()
}

pub struct MountTable(Vec<(PathBuf, Behind)>);

impl MountTable {
    pub fn read() -> Self {
        Self::parse(&String::from_utf8_lossy(
            &std::fs::read(MOUNT_TABLE).unwrap_or_default(),
        ))
    }

    fn parse(table: &str) -> Self {
        let mounts = table.lines().filter_map(|line| {
            let mut fields = line.split(' ');
            let at = fields.nth(MOUNT_POINT_FIELD)?;
            let kind = fields.skip_while(|field| *field != TYPE_MARK).nth(1)?;
            Some((unescaped(at), Behind::of(kind)))
        });
        Self(mounts.collect())
    }

    /// Whether `path`, as it is written, is on a server. A link that leads to one is not followed.
    pub fn on_server(&self, path: &Path) -> bool {
        #[cfg(test)]
        if SERVER_IN_TEST.with_borrow(|server| server.as_ref().is_some_and(|server| path.starts_with(server))) {
            return true;
        }
        // of two mounts at one place the later one covers the other
        self.0
            .iter()
            .filter(|(at, _)| path.starts_with(at))
            .max_by_key(|(at, _)| at.components().count())
            .is_some_and(|(_, behind)| *behind == Behind::Server)
    }

    /// The folders below `root` a search leaves out, as a walk from `root` names them.
    pub fn left_out(&self, root: &Path) -> HashSet<PathBuf> {
        let real = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
        self.left_out_from(root, &real)
    }

    /// [`Self::left_out`], `real` being `root` without links.
    fn left_out_from(&self, root: &Path, real: &Path) -> HashSet<PathBuf> {
        self.0
            .iter()
            .filter(|(_, behind)| *behind != Behind::Disk)
            .filter_map(|(at, _)| at.strip_prefix(real).ok())
            .filter(|inside| !inside.as_os_str().is_empty())
            .map(|inside| root.join(inside))
            .collect()
    }
}

#[cfg(test)]
thread_local! {
    /// A folder the tests of this thread take for the mount of a server.
    pub static SERVER_IN_TEST: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: &str = "\
22 28 0:21 / /proc rw,nosuid shared:12 - proc proc rw
23 28 0:22 / /sys rw,nosuid shared:7 - sysfs sysfs rw
28 1 259:2 / / rw,relatime shared:1 - ext4 /dev/nvme0n1p2 rw
90 28 259:4 / /home/me/Projekty rw,relatime shared:40 - ext4 /dev/nvme1n1 rw
91 28 0:50 / /home/me/My\\040NAS rw,relatime shared:41 - cifs //nas/public rw
92 28 0:51 / /home/me/box rw,relatime - fuse.sshfs me@box: rw
93 28 0:52 / /home/me/Private rw,relatime - fuse.gocryptfs /home/me/.p rw
";

    #[test]
    fn servers_and_made_up_folders_are_left_out_but_other_disks_are_not() {
        let from = |root: &str| {
            let mut found: Vec<PathBuf> = MountTable::parse(TABLE)
                .left_out_from(Path::new(root), Path::new(root))
                .into_iter()
                .collect();
            found.sort();
            found
        };
        let paths = |list: &[&str]| -> Vec<PathBuf> { list.iter().map(PathBuf::from).collect() };
        assert_eq!(from("/home/me"), paths(&["/home/me/My NAS", "/home/me/box"]));
        assert_eq!(from("/"), paths(&["/home/me/My NAS", "/home/me/box", "/proc", "/sys"]));
        assert_eq!(
            from("/home/me/box"),
            paths(&[]),
            "the folder the search starts in is searched"
        );
        let linked = MountTable::parse(TABLE).left_out_from(Path::new("/link"), Path::new("/home/me"));
        assert!(linked.contains(Path::new("/link/box")));
    }

    #[test]
    fn the_root_of_this_machine_leaves_out_what_the_kernel_makes_up() {
        assert!(MountTable::read().left_out(Path::new("/")).contains(Path::new("/proc")));
    }

    #[test]
    fn a_path_is_on_a_server_when_the_nearest_mount_above_it_is_one() {
        let nested = format!("{TABLE}94 91 259:5 / /home/me/My\\040NAS/disk rw - ext4 /dev/sdb1 rw\n");
        let table = MountTable::parse(&nested);
        assert!(table.on_server(Path::new("/home/me/My NAS")));
        assert!(table.on_server(Path::new("/home/me/box/deep/file")));
        assert!(!table.on_server(Path::new("/home/me/My NAS/disk/file")));
        assert!(!table.on_server(Path::new("/home/me/My NAS 2")));
        assert!(!table.on_server(Path::new("/home/me/Private/file")));
        assert!(!table.on_server(Path::new("/proc/self")));
    }
}
