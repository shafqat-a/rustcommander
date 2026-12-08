use rustcommander::platform::{env, fs};
use rustcommander::{
    actions,
    keys::{BaseKey, Key},
    widgets::WidgetOut,
    App,
};
use std::{
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};
struct TestScratchDir(PathBuf);
impl TestScratchDir {
    fn new() -> Self {
        let p = env::temp_dir().join(format!(
            "rc-e1-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
}
impl Drop for TestScratchDir {
    fn drop(&mut self) {
        fs::remove_tree(&self.0).unwrap();
    }
}

#[test]
fn checkbox_enter_activates_the_default_button_in_autocomplete() {
    let tmp = TestScratchDir::new();
    let mut app = App::fresh(tmp.0.clone(), tmp.0.clone());
    actions::run_menu(&mut app, "opt.complete");
    let out = app
        .modal
        .last_mut()
        .unwrap()
        .on_key(Key::plain(BaseKey::Enter));
    assert!(
        matches!(out, WidgetOut::Done(_)),
        "Enter should accept from a checkbox"
    );
}

#[test]
fn default_can_follow_cancel_and_disabled_controls_never_activate() {
    use rustcommander::dialog::{ButtonRole, DialogBuilder};
    use rustcommander::widgets::Done;
    let mut builder = DialogBuilder::new("sample", "Focus", 48);
    builder.label("Choose");
    let skip = builder.checkbox("&Disabled", false);
    builder.set_disabled(skip, true);
    let check = builder.checkbox("&Enabled", false);
    let cancel = builder.button("&Cancel", ButtonRole::Cancel);
    let apply = builder.button("&Apply", ButtonRole::Accept);
    builder.set_default(apply);
    let mut d = builder.build();
    assert_eq!(d.focus(), Some(check));
    d.on_key(Key::char('d'));
    assert_eq!(d.checks(), vec![false, false]);
    d.on_key(Key::char(' '));
    assert_eq!(d.checks(), vec![false, true]);
    d.on_key(Key::plain(BaseKey::Tab));
    assert_eq!(d.focus(), Some(cancel));
    let mut ctrl = Key::plain(BaseKey::Enter);
    ctrl.ctrl = true;
    assert!(
        matches!(d.on_key(ctrl),WidgetOut::Done(Done::Dialog(result)) if result.control==apply && result.checks==vec![false,true])
    );
    assert!(matches!(
        d.on_key(Key::plain(BaseKey::Enter)),
        WidgetOut::Cancel
    ));
    d.on_key(Key::plain(BaseKey::BackTab));
    assert_eq!(d.focus(), Some(check));
    d.on_key(Key::plain(BaseKey::BackTab));
    assert_eq!(d.focus(), Some(apply));
}

#[test]
fn disabled_default_keeps_the_dialog_open_and_escape_discards_draft() {
    use rustcommander::dialog::{ButtonRole, DialogBuilder};
    let mut b = DialogBuilder::new("example", "Apply", 40);
    let switch = b.checkbox("&Enable changes", false);
    let apply = b.button("&Apply", ButtonRole::Accept);
    b.link_disable(switch, apply);
    b.set_default(apply);
    let mut d = b.build();
    assert!(!d.enabled(apply));
    assert!(matches!(
        d.on_key(Key::plain(BaseKey::Enter)),
        WidgetOut::Stay
    ));
    d.on_key(Key::char(' '));
    assert!(d.enabled(apply));
    assert!(matches!(
        d.on_key(Key::plain(BaseKey::F(10))),
        WidgetOut::Cancel
    ));
}

#[test]
fn builder_ok_cancel_adds_a_separator_and_two_keyboard_stops() {
    use rustcommander::dialog::{Control, DialogBuilder};
    use rustcommander::widgets::Done;
    let mut builder = DialogBuilder::new("confirm", "Apply", 32);
    builder.label("Proceed?");
    builder.ok_cancel_with("&Apply", "&Back");
    let mut dialog = builder.build();
    assert_eq!(
        dialog
            .items()
            .filter(|(_, i)| i.control == Control::Separator)
            .count(),
        1
    );
    let apply = dialog.focus().unwrap();
    assert!(
        matches!(dialog.on_key(Key::plain(BaseKey::Enter)),WidgetOut::Done(Done::Dialog(result)) if result.control==apply)
    );
    dialog.on_key(Key::plain(BaseKey::Tab));
    assert_ne!(dialog.focus(), Some(apply));
    assert!(matches!(dialog.on_key(Key::char(' ')), WidgetOut::Cancel));
}
