//! Owned panel data for providers which have no host filesystem paths.
use super::{new_item_id, up_entry, Entry, ItemSource};
use crate::filefilterparams::DEFAULT_SORT_GROUP;
use crate::platform::fs::FileInfo;
use std::collections::HashSet;
use std::fmt;
use std::sync::{Mutex, MutexGuard};

/// Keys are unique within a provider and remain stable across refreshes and renames.
#[derive(Clone, Debug)]
pub struct ProviderData {
    pub key: u64,
    pub user_data: Option<Vec<u8>>,
    pub virtual_path: Option<String>,
}

#[derive(Clone, Debug)]
pub struct PanelItem {
    pub data: ProviderData,
    /// The panel uses this metadata directly. A provider path belongs in `virtual_path`.
    pub info: FileInfo,
    pub description: String,
    pub selected: bool,
}

impl PanelItem {
    pub fn new(key: u64, name: impl Into<String>) -> Self {
        Self {
            data: ProviderData {
                key,
                user_data: None,
                virtual_path: None,
            },
            info: FileInfo {
                name: name.into(),
                ..Default::default()
            },
            description: String::new(),
            selected: false,
        }
    }
}

#[derive(Clone, Debug)]
pub struct PanelListing {
    pub add_parent: bool,
    /// Unsorted panel order, before visibility and sorting settings are applied.
    pub items: Vec<PanelItem>,
}

pub trait PanelProvider: fmt::Debug {
    #[cfg(target_os = "linux")]
    fn native_panel(&self) -> Option<&crate::platform::native_panel::NativePanel> {
        None
    }
    fn process_key(&self, _app: &mut crate::App, _key: crate::keys::Key) -> bool {
        false
    }
    fn set_directory(&self, _dir: &str, _key: Option<u64>) -> bool {
        false
    }
    fn veto_close(&self) -> bool {
        false
    }
    fn has_parent_directory(&self) -> bool {
        false
    }
    fn title(&self) -> &str;
    fn listing(&self) -> Result<PanelListing, String>;
    /// All currently marked keys in source order, after a selection gesture or reload.
    fn selection_changed(&self, selected_keys: &[u64]);
}

#[derive(Debug)]
pub struct MemoryPanel {
    title: String,
    state: Mutex<MemoryState>,
}

#[derive(Debug)]
struct MemoryState {
    listing: PanelListing,
    selected_keys: Vec<u64>,
}

impl MemoryPanel {
    fn state(&self) -> MutexGuard<'_, MemoryState> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub fn new(title: impl Into<String>, listing: PanelListing) -> Self {
        Self {
            title: title.into(),
            state: Mutex::new(MemoryState {
                listing,
                selected_keys: Vec::new(),
            }),
        }
    }

    pub fn replace(&self, listing: PanelListing) {
        self.state().listing = listing;
    }

    pub fn selected_keys(&self) -> Vec<u64> {
        self.state().selected_keys.clone()
    }
}

impl PanelProvider for MemoryPanel {
    fn title(&self) -> &str {
        &self.title
    }

    fn listing(&self) -> Result<PanelListing, String> {
        Ok(self.state().listing.clone())
    }

    fn selection_changed(&self, selected_keys: &[u64]) {
        self.state().selected_keys = selected_keys.to_vec();
    }
}

pub(crate) fn entries(provider: &dyn PanelProvider) -> Result<Vec<Entry>, String> {
    let listing = provider.listing()?;
    let mut keys = HashSet::new();
    let mut entries = Vec::with_capacity(listing.items.len() + usize::from(listing.add_parent));
    if listing.add_parent {
        entries.push(up_entry());
    }
    let mut have_parent = listing.add_parent;
    for (position, mut item) in listing.items.into_iter().enumerate() {
        if !keys.insert(item.data.key) {
            return Err(format!("duplicate provider item key {}", item.data.key));
        }
        item.info.is_dir |= item.info.attributes.directory;
        item.info.attributes.directory = item.info.is_dir;
        if item.info.name == ".." && item.info.is_dir {
            if !have_parent {
                entries.push(up_entry());
                have_parent = true;
            }
            continue;
        }
        item.info.path.clear();
        entries.push(Entry {
            id: new_item_id(),
            info: item.info,
            description: item.description,
            selected: item.selected,
            prev_selected: false,
            is_up: false,
            inner: None,
            source: ItemSource::Plugin,
            provider: Some(item.data),
            original_position: position,
            sort_group: DEFAULT_SORT_GROUP,
        });
    }
    Ok(entries)
}
