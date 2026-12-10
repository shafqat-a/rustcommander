//! Linux whole removable drives. diskseq distinguishes replacement devices at
//! the same kernel path between listing and confirmation.
use std::{
    fs, io,
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Debug)]
pub(crate) struct Device {
    pub key: String,
    pub label: String,
    node: PathBuf,
    optical: bool,
}
fn property(path: &Path) -> String {
    fs::read_to_string(path)
        .unwrap_or_default()
        .trim()
        .to_owned()
}

fn detect(root: &Path) -> Vec<Device> {
    let mut devices = Vec::new();
    let Ok(entries) = fs::read_dir(root) else {
        return devices;
    };
    for entry in entries.flatten() {
        let Ok(sys) = entry.path().canonicalize() else {
            continue;
        };
        if sys.join("partition").exists() {
            continue;
        }
        let optical = property(&sys.join("device/type")) == "5";
        let usb = sys.ancestors().any(|a| {
            a.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
                n.strip_prefix("usb")
                    .is_some_and(|s| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit()))
            })
        });
        if !optical && !usb && property(&sys.join("removable")) != "1" {
            continue;
        }
        let name = entry.file_name();
        let model = property(&sys.join("device/model"));
        let node = Path::new("/dev").join(name);
        devices.push(Device {
            key: format!("{}:{}", sys.display(), property(&sys.join("diskseq"))),
            label: format!("{}  {}", node.display(), model)
                .trim_end()
                .to_owned(),
            node,
            optical,
        });
    }
    devices.sort_by(|a, b| a.node.cmp(&b.node));
    devices
}
pub(crate) fn devices() -> Vec<Device> {
    detect(Path::new("/sys/class/block"))
}

pub(crate) fn remove(key: &str) -> io::Result<()> {
    remove_at(Path::new("/sys/class/block"), key)
}

fn remove_at(root: &Path, key: &str) -> io::Result<()> {
    let disk = detect(root)
        .into_iter()
        .find(|d| d.key == key)
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "The selected device is no longer present",
            )
        })?;
    let result = if disk.optical {
        Command::new("eject")
            .arg("--no-unmount")
            .arg(disk.node)
            .output()?
    } else {
        Command::new("udisksctl")
            .args(["power-off", "--no-user-interaction", "--block-device"])
            .arg(disk.node)
            .output()?
    };
    if result.status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "Device removal failed ({}) {}",
            result.status,
            String::from_utf8_lossy(&result.stderr).trim()
        )))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn confirmed_devices_use_the_correct_helper_and_recheck_the_sequence() {
        use std::os::unix::fs::PermissionsExt;
        if let Some(path) = std::env::var_os("RC_TEST_REMOVAL") {
            let root = Path::new(&path);
            let sys = root.join("sys");
            let list = detect(&sys);
            let first = list.iter().find(|d| d.optical).unwrap();
            let second = list.iter().find(|d| !d.optical).unwrap();
            remove_at(&sys, &first.key).unwrap();
            assert_eq!(
                fs::read_to_string(root.join("calls")).unwrap(),
                "eject --no-unmount /dev/test-optical\n"
            );
            let error = remove_at(&sys, &second.key).unwrap_err();
            assert!(error.to_string().contains("test refusal"));
            let log = fs::read_to_string(root.join("calls")).unwrap();
            assert!(log.contains(
                "udisksctl power-off --no-user-interaction --block-device /dev/test-usb"
            ));
            fs::write(sys.join("test-usb/diskseq"), "2").unwrap();
            assert_eq!(
                remove_at(&sys, &second.key).unwrap_err().kind(),
                io::ErrorKind::NotFound
            );
            assert_eq!(fs::read_to_string(root.join("calls")).unwrap(), log);
            return;
        }
        let root = std::env::temp_dir().join(format!("rc-eject-{}", std::process::id()));
        for disk in ["test-optical", "test-usb"] {
            let sys = root.join("sys").join(disk);
            fs::create_dir_all(sys.join("device")).unwrap();
            fs::write(sys.join("removable"), "1").unwrap();
            fs::write(sys.join("diskseq"), "1").unwrap();
        }
        fs::write(root.join("sys/test-optical/device/type"), "5").unwrap();
        for helper in ["eject", "udisksctl"] {
            let bin = root.join(helper);
            fs::write(&bin,"#!/bin/sh\necho \"${0##*/} $*\" >> \"$RC_TEST_REMOVAL/calls\"\ncase \"$0\" in *udisksctl) echo 'test refusal' >&2; exit 1;; esac\n").unwrap();
            fs::set_permissions(bin, fs::Permissions::from_mode(0o700)).unwrap();
        }
        let child=Command::new("/proc/self/exe").args(["--exact","platform::hotplug::tests::confirmed_devices_use_the_correct_helper_and_recheck_the_sequence"])
            .env("RC_TEST_REMOVAL",&root).env("PATH",&root).output().unwrap();
        fs::remove_dir_all(root).unwrap();
        assert!(
            child.status.success(),
            "{}",
            String::from_utf8_lossy(&child.stdout)
        );
    }
    #[test]
    fn list_excludes_partitions_and_fixed_disks_and_identifies_a_replacement() {
        let root = std::env::temp_dir().join(format!("rc-sysblock-{}", std::process::id()));
        for (name, removable) in [("first", "1"), ("fixed", "0"), ("partition", "1")] {
            fs::create_dir_all(root.join(name)).unwrap();
            fs::write(root.join(name).join("removable"), removable).unwrap();
        }
        fs::write(root.join("partition/partition"), "1").unwrap();
        fs::write(root.join("first/diskseq"), "1").unwrap();
        let items = detect(&root);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].node, Path::new("/dev/first"));
        fs::write(root.join("first/diskseq"), "2").unwrap();
        assert_ne!(items[0].key, detect(&root)[0].key);
        fs::remove_dir_all(root).unwrap();
    }
}
