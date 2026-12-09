//! Native, non-focusable custom items receive clipped drawing bounds and local mouse coordinates.
use super::{Control, Dialog, DialogBuilder, ItemId};
use crate::{palette::Palette, widgets::WidgetOut};
use ratatui::{buffer::Buffer, layout::Rect};
use std::{any::Any, fmt::Debug, ops::Deref, sync::Arc};

pub trait UserControl: Any + Debug + Send + Sync {
    fn size(&self) -> (u16, u16);
    fn render(
        &self,
        dialog: &Dialog,
        bounds: Rect,
        first_row: usize,
        buf: &mut Buffer,
        palette: &Palette,
    );
    fn click(&self, dialog: &Dialog, column: usize, row: usize) -> WidgetOut;
}

#[derive(Clone, Debug)]
pub struct UserItem(Arc<dyn UserControl>);

impl Deref for UserItem {
    type Target = dyn UserControl;
    fn deref(&self) -> &Self::Target {
        self.0.as_ref()
    }
}

impl PartialEq for UserItem {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}
impl Eq for UserItem {}

impl UserItem {
    pub(super) fn new(control: impl UserControl) -> Self {
        Self(Arc::new(control))
    }
    pub fn downcast_ref<T: UserControl>(&self) -> Option<&T> {
        (self.0.as_ref() as &dyn Any).downcast_ref::<T>()
    }
}
impl DialogBuilder {
    pub fn user_control(&mut self, control: impl UserControl) -> ItemId {
        self.push("", Control::User(UserItem::new(control)))
    }
}
