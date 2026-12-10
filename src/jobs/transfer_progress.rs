//! Far copy counters and the cancellable directory preflight for the progress dialog.
use super::*;
use std::collections::HashMap;

#[derive(Debug, Default, Clone, Copy)]
pub(super) struct Amount {
    pub(super) items: u64,
    pub(super) bytes: u64,
}
impl Amount {
    fn add(&mut self, other: Self) {
        self.items = self.items.saturating_add(other.items);
        self.bytes = self.bytes.saturating_add(other.bytes);
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct Totals {
    pub(super) amount: Amount,
    pending: Vec<(PathBuf, Vec<PathBuf>)>,
    directories: HashMap<PathBuf, Amount>,
}
impl Totals {
    pub(super) fn new(
        nodes: &[Node],
        follow: bool,
        filter: Option<&TransferFilter>,
    ) -> Option<Self> {
        let mut totals = Self::default();
        for node in nodes {
            if let Node::File { src, .. } | Node::Dir { src, .. } = node {
                if filter.is_some_and(|f| fs::metadata(src).is_ok_and(|info| !f.includes(&info))) {
                    continue;
                }
            }
            match node {
                Node::Dir { src, .. } => totals.pending.push((src.clone(), Vec::new())),
                Node::File { src, .. } => totals.amount.add(file_amount(src, follow)),
                _ => return None,
            }
        }
        Some(totals)
    }

    pub(super) fn scan_one(
        &mut self,
        follow: bool,
        filter: Option<&TransferFilter>,
        moving: bool,
        volume: Option<&Path>,
        mounts: &[PathBuf],
    ) -> io::Result<Option<String>> {
        let Some((dir, ancestors)) = self.pending.pop() else {
            return Ok(None);
        };
        let real = fs::get_long_path_name(&dir)?;
        if moving && mounts.iter().any(|m| m.starts_with(&real)) {
            return Err(io::Error::other("source contains a mounted directory"));
        }
        if volume.is_some_and(|v| {
            crate::tree::volume_root(&real, mounts) != v
                || mounts.iter().any(|m| m != &real && m.starts_with(&real))
        }) {
            return Err(io::Error::other(
                "tree transfer would cross a mount boundary",
            ));
        }
        if ancestors
            .iter()
            .any(|parent| fs::get_long_path_name(parent).is_ok_and(|p| p == real))
        {
            return Err(io::Error::other("symbolic link loop"));
        }
        let mut lineage = ancestors;
        lineage.push(dir.clone());
        let mut amount = Amount { items: 1, bytes: 0 };
        for item in fs::read_transfer_directory(&dir)? {
            if filter.is_some_and(|f| !f.includes(&item)) {
                continue;
            }
            if item.is_dir && (follow || !item.is_symlink) {
                self.pending.push((item.path, lineage.clone()));
            } else {
                amount.add(Amount {
                    items: 1,
                    bytes: if item.is_symlink {
                        if follow {
                            fs::file_len(&item.path)?
                        } else {
                            0
                        }
                    } else {
                        item.size
                    },
                });
            }
        }
        self.amount.add(amount);
        for parent in lineage {
            self.directories.entry(parent).or_default().add(amount);
        }
        Ok(self
            .pending
            .last()
            .map(|(directory, _)| directory.display().to_string()))
    }
    pub(super) fn directory(&self, path: &Path) -> Amount {
        self.directories.get(path).copied().unwrap_or_default()
    }
    pub(super) fn skip(&mut self, path: &Path, follow: bool) {
        self.amount.items = self.amount.items.saturating_sub(1);
        self.amount.bytes = self
            .amount
            .bytes
            .saturating_sub(file_amount(path, follow).bytes);
    }
}

use std::io;
fn file_amount(path: &Path, follow: bool) -> Amount {
    let bytes = fs::metadata(path).map_or(0, |info| {
        if !info.is_symlink {
            info.size
        } else if follow {
            fs::file_len(path).unwrap_or(0)
        } else {
            0
        }
    });
    Amount { items: 1, bytes }
}

pub(super) fn percent(bytes: u64, total: u64) -> u64 {
    let completed = bytes.min(total);
    if total == 0 {
        return 0;
    }
    if completed == total {
        return 100;
    }
    if total <= (1_u64 << f64::MANTISSA_DIGITS) {
        return (completed as f64 / total as f64 * 100.0) as u64;
    }
    (completed / (total / 100)).min(99)
}

fn counter(label: &str, other: &str, current: u64, total: Option<u64>, width: usize) -> String {
    use unicode_width::UnicodeWidthStr;
    let label_width = label.width().max(other.width()) + 1;
    let value = crate::interf::thousands(current);
    let value = total.map_or_else(
        || value.clone(),
        |n| format!("{value} / {}", crate::interf::thousands(n)),
    );
    let gap = width.saturating_sub(label_width + value.width());
    format!(
        "{}{}{value}",
        crate::interf::pad_fit(label, label_width, false),
        " ".repeat(gap)
    )
}

impl Transfer {
    pub(crate) fn progress_rows(&self, width: usize) -> Vec<String> {
        let mut rows = vec![self.current.clone(), format!("To {}", self.dest_hint)];
        let mut bytes = self.bytes;
        if let Some(active) = &self.active {
            let active = active.lock().unwrap();
            let copied = active.source_transferred();
            bytes = bytes.saturating_add(copied);
            rows.push(format!(
                "Current file: {}%",
                percent(copied, active.source_size())
            ));
        }
        let items_label = crate::lang::msg("MCopyFilesTotalInfo");
        let bytes_label = crate::lang::msg("MCopyBytesTotalInfo");
        let total = self.totals.as_ref().map(|s| s.amount);
        rows.push(counter(
            &items_label,
            &bytes_label,
            self.files,
            total.map(|n| n.items),
            width,
        ));
        rows.push(counter(
            &bytes_label,
            &items_label,
            bytes,
            total.map(|n| n.bytes),
            width,
        ));
        if let Some(n) = total {
            rows.push(format!("Total: {}%", percent(bytes, n.bytes)));
        }
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn counters_align_labels_and_values_with_optional_totals() {
        assert_eq!(counter("Files", "Octets", 12, None, 14), "Files       12");
        assert_eq!(
            counter("Octets", "Files", 12, Some(2000), 5),
            "Octets 12 / 2 000"
        );
        assert_eq!(
            counter("界", "Bytes", 1000, Some(12000), 22),
            "界      1 000 / 12 000"
        );
    }
    #[test]
    fn current_and_total_percent_clamp_without_overflow() {
        assert_eq!(percent(9, 0), 0);
        assert_eq!(percent(17, 16), 100);
        assert_eq!(percent(u64::MAX - 1, u64::MAX), 99);
        assert_eq!(percent(1, 3), 33);
    }
}
