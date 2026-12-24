//! The file systems a search does not walk into from the folder it starts in: what the kernel makes up (`/proc`, `/sys`)
//! and servers, where every folder is a round trip and a dead one never answers. Other disks are searched.

use std::{
    collections::HashSet,
    os::unix::ffi::OsStringExt as _,
    path::{Path, PathBuf},
};

const MOUNT_TABLE: &str = "/proc/self/mountinfo";
/// Of a line of the table: where it is mounted, and what stands before the type of the file system.
const MOUNT_POINT_FIELD: usize = 4;
const TYPE_MARK: &str = "-";

const MADE_UP: [&str; 19] = [
    "autofs",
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
const SERVERS: [&str; 9] = ["nfs", "nfs4", "cifs", "smb3", "smbfs", "ceph", "afs", "ncpfs", "9p"];
/// Programs behind a FUSE mount are mostly servers too (sshfs, rclone, gvfs), but for these.
const FUSE: &str = "fuse.";
const LOCAL_FUSE: [&str; 6] = ["mergerfs", "encfs", "gocryptfs", "cryfs", "bindfs", "unionfs"];

fn is_left_out(kind: &str) -> bool {
    MADE_UP.contains(&kind)
        || SERVERS.contains(&kind)
        || kind
            .strip_prefix(FUSE)
            .is_some_and(|program| !LOCAL_FUSE.contains(&program))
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

/// The folders of `table` below `root` that are left out, as a walk from `root` names them; `real` is `root` without
/// links.
fn left_out_of(table: &str, root: &Path, real: &Path) -> HashSet<PathBuf> {
    table
        .lines()
        .filter_map(|line| {
            let mut fields = line.split(' ');
            let at = fields.nth(MOUNT_POINT_FIELD)?;
            let kind = fields.skip_while(|field| *field != TYPE_MARK).nth(1)?;
            if !is_left_out(kind) {
                return None;
            }
            let inside = unescaped(at).strip_prefix(real).ok()?.to_path_buf();
            (!inside.as_os_str().is_empty()).then(|| root.join(inside))
        })
        .collect()
}

pub fn left_out(root: &Path) -> HashSet<PathBuf> {
    let table = std::fs::read(MOUNT_TABLE).unwrap_or_default();
    let real = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    left_out_of(&String::from_utf8_lossy(&table), root, &real)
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
            let mut found: Vec<PathBuf> = left_out_of(TABLE, Path::new(root), Path::new(root))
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
        let linked = left_out_of(TABLE, Path::new("/link"), Path::new("/home/me"));
        assert!(linked.contains(Path::new("/link/box")));
    }

    #[test]
    fn the_root_of_this_machine_leaves_out_what_the_kernel_makes_up() {
        assert!(left_out(Path::new("/")).contains(Path::new("/proc")));
    }
}
