//! Attribute editing for disk, temporary filesystem and Tree panels on Linux.
use crate::{
    actions,
    dialog::{DialogBuilder, DialogResult},
    filelist::Place,
    platform::file_attributes::{Changes, Snapshot},
    state::{App, PanelView},
    widgets::{Done, Modal, WidgetOut},
};
use chrono::{DateTime, SecondsFormat, Utc};

#[derive(Clone, Debug)]
pub(crate) struct Pending {
    targets: Vec<Snapshot>,
    readonly: Option<bool>,
    initial: [String; 5],
}

fn common<T: Eq + Copy>(values: impl IntoIterator<Item = T>) -> Option<T> {
    let mut values = values.into_iter();
    let first = values.next()?;
    values.all(|v| v == first).then_some(first)
}

fn stamp((seconds, nanos): (i64, i64)) -> Option<String> {
    DateTime::<Utc>::from_timestamp(seconds, nanos.try_into().ok()?)
        .map(|d| d.to_rfc3339_opts(SecondsFormat::AutoSi, true))
}

pub(crate) fn open(app: &mut App) {
    let side = app.active_side_mut();
    let entries = match side.view {
        PanelView::Files if matches!(side.files.place, Place::Dir(_) | Place::Temp { .. }) => {
            side.files.job_targets()
        }
        PanelView::Tree => match crate::tree::OperationTarget::capture(app, false) {
            Ok(Some(target)) => vec![target.entry],
            Ok(None) => return,
            Err(err) => {
                actions::warn(app, "File attributes", &err.to_string());
                return;
            }
        },
        _ => return,
    };
    if entries.is_empty() {
        return;
    }
    let mut targets = Vec::with_capacity(entries.len());
    for entry in entries {
        let path = &entry.info.path;
        match Snapshot::read(path) {
            Ok(target) => targets.push(target),
            Err(err) => {
                actions::warn(
                    app,
                    "File attributes",
                    &format!("{}: {err}", path.display()),
                );
                return;
            }
        }
    }
    let readonly = common(targets.iter().map(|t| t.mode & 0o222 == 0));
    let mode = common(targets.iter().map(|t| t.mode & 0o777))
        .map(|m| format!("{m:03o}"))
        .unwrap_or_default();
    let accessed = common(targets.iter().map(|t| t.accessed))
        .and_then(stamp)
        .unwrap_or_default();
    let modified = common(targets.iter().map(|t| t.modified))
        .and_then(stamp)
        .unwrap_or_default();
    let owner = common(targets.iter().map(|t| t.owner))
        .map(|v| v.to_string())
        .unwrap_or_default();
    let group = common(targets.iter().map(|t| t.group))
        .map(|v| v.to_string())
        .unwrap_or_default();
    let initial = [mode, accessed, modified, owner, group];
    let mut dialog = DialogBuilder::new("attr", "File attributes", 72);
    if let [one] = targets.as_slice() {
        dialog.label(&one.path.display().to_string());
    } else {
        dialog.label(&format!("{} selected items", targets.len()));
    }
    let read_only = match readonly {
        Some(value) => dialog.checkbox("&Read only", value),
        None => dialog.three_state_checkbox("&Read only", None),
    };
    let permissions = dialog.edit("Permissions (octal)", &initial[0]);
    if targets.iter().all(|t| t.symlink) {
        dialog.set_disabled(read_only, true);
        dialog.set_disabled(permissions, true);
    }
    dialog.label("Blank fields keep each item's value. Enter times in RFC 3339 format.");
    dialog.edit("Accessed", &initial[1]);
    dialog.edit("Modified", &initial[2]);
    dialog.edit("Owner (name or UID)", &initial[3]);
    dialog.edit("Group (name or GID)", &initial[4]);
    if targets.iter().any(|t| t.directory) {
        dialog.checkbox("Process sub&folders", false);
    }
    dialog.ok_cancel_with("&Set", "&Cancel");
    app.pending_attributes = Some(Pending {
        targets,
        readonly,
        initial,
    });
    app.modal.push(Modal::Dialog(dialog.build()));
}

impl Pending {
    fn changes(&self, result: &DialogResult) -> Result<Changes, String> {
        let changed = |i: usize| {
            let value = result.texts[i].trim();
            (!value.is_empty() && value != self.initial[i]).then_some(value)
        };
        let perm = changed(0)
            .map(|s| {
                if s.len() == 3 && s.bytes().all(|b| (b'0'..=b'7').contains(&b)) {
                    u32::from_str_radix(s, 8).ok()
                } else {
                    None
                }
                .ok_or_else(|| "Enter three octal permission digits (000 to 777).".to_string())
            })
            .transpose()?;
        let time = |i, label| {
            changed(i)
                .map(|s| {
                    let d = DateTime::parse_from_rfc3339(s).map_err(|_| {
                        format!("{label}: enter an RFC 3339 timestamp with a time zone.")
                    })?;
                    crate::platform::file_attributes::timestamp(
                        d.timestamp(),
                        d.timestamp_subsec_nanos(),
                    )
                    .ok_or_else(|| {
                        format!("{label}: this time cannot be represented by the filesystem.")
                    })
                })
                .transpose()
        };
        let requested = match self.readonly {
            Some(_) => Some(result.checks[0]),
            None => result.three_state_checks[0],
        };
        let id = |i, label, group| {
            changed(i)
                .map(|value| {
                    crate::platform::file_attributes::account_id(value, group)
                        .map_err(|err| format!("{label}: {err}"))
                })
                .transpose()
        };
        Ok(Changes {
            owner: id(3, "Owner", false)?,
            group: id(4, "Group", true)?,
            read_only: requested.filter(|&value| Some(value) != self.readonly),
            permissions: perm,
            accessed: time(1, "Accessed")?,
            modified: time(2, "Modified")?,
        })
    }
}

// Both keyboard and mouse dispatch here before dismissing the dialog, so a
// validation error retains the original edit buffers and captured targets.
pub(crate) fn finish(app: &mut App, outcome: &WidgetOut) -> bool {
    if !matches!(app.modal.last(), Some(Modal::Dialog(dialog)) if dialog.id == "attr") {
        return false;
    }
    let changes = match outcome {
        WidgetOut::Cancel => None,
        WidgetOut::Done(Done::Dialog(result)) => {
            let Some(pending) = &app.pending_attributes else {
                return false;
            };
            match pending.changes(result) {
                Ok(changes) => Some((
                    changes,
                    pending.targets.iter().any(|t| t.directory)
                        && result.checks.last() == Some(&true),
                )),
                Err(err) => {
                    actions::warn(app, "File attributes", &err);
                    return true;
                }
            }
        }
        _ => return false,
    };
    app.modal.pop();
    let pending = app.pending_attributes.take();
    if let (Some((changes, recursive)), Some(pending)) = (changes, pending) {
        if changes.read_only.is_none()
            && changes.permissions.is_none()
            && changes.accessed.is_none()
            && changes.modified.is_none()
            && changes.owner.is_none()
            && changes.group.is_none()
        {
            return true;
        }
        let mut errors = Vec::new();
        for target in &pending.targets {
            target.apply(&changes, recursive, &mut errors);
        }
        let paths: std::collections::HashSet<_> =
            pending.targets.iter().map(|t| t.path.as_path()).collect();
        for side in [&mut app.left, &mut app.right] {
            if !matches!(side.files.place, Place::Dir(_) | Place::Temp { .. }) {
                continue;
            }
            for entry in &mut side.files.entries {
                if paths.contains(entry.info.path.as_path())
                    || (recursive && paths.iter().any(|p| entry.info.path.starts_with(p)))
                {
                    let _ = crate::platform::fs::refresh_attribute_fields(&mut entry.info);
                }
            }
            side.files.rebuild_view();
        }
        if !errors.is_empty() {
            actions::warn(app, "File attributes", &errors.join("\n"));
        }
    }
    true
}
