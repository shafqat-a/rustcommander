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

#[test]
fn end_and_page_down_focus_the_enabled_default_without_activating_it() {
    use rustcommander::dialog::{ButtonRole, DialogBuilder};

    let mut b = DialogBuilder::new("focus", "Focus", 40);
    let allow = b.checkbox("Enable Apply", false);
    let edit = b.edit("Name", "draft");
    let apply = b.button("Apply", ButtonRole::Accept);
    b.button("Cancel", ButtonRole::Cancel);
    b.link_disable(allow, apply);
    b.set_default(apply);
    let mut d = b.build();

    for shortcut in [BaseKey::End, BaseKey::PageDown] {
        assert!(matches!(d.on_key(Key::plain(shortcut)), WidgetOut::Stay));
        assert_eq!(d.focus(), Some(allow));
    }
    d.on_key(Key::char(' '));
    for shortcut in [BaseKey::End, BaseKey::PageDown] {
        d.on_key(Key::plain(BaseKey::Home));
        assert!(matches!(d.on_key(Key::plain(shortcut)), WidgetOut::Stay));
        assert_eq!(d.focus(), Some(apply));
    }
    d.on_key(Key::plain(BaseKey::BackTab));
    d.on_key(Key::plain(BaseKey::Home));
    d.on_key(Key::plain(BaseKey::End));
    assert_eq!(d.focus(), Some(edit));
    d.on_key(Key::char('!'));
    d.on_key(Key::plain(BaseKey::PageDown));
    assert_eq!(d.focus(), Some(apply));
    assert!(matches!(d.on_key(Key::plain(BaseKey::Enter)),
        WidgetOut::Done(rustcommander::widgets::Done::Dialog(result)) if result.texts == ["draft!"]));
}

#[test]
fn page_down_stays_in_an_open_choice_list_until_it_is_dismissed() {
    use rustcommander::dialog::DialogBuilder;
    let mut b = DialogBuilder::new("choice", "Choice", 40);
    let choice = b.combo("Mode", vec!["First".into(), "Second".into()], 0);
    b.ok_cancel();
    let mut d = b.build();
    d.on_key(Key::plain(BaseKey::F(4)));
    d.on_key(Key::plain(BaseKey::PageDown));
    assert_eq!(d.focus(), Some(choice));
    assert!(matches!(
        d.on_key(Key::plain(BaseKey::Esc)),
        WidgetOut::Stay
    ));
    d.on_key(Key::plain(BaseKey::PageDown));
    assert_ne!(d.focus(), Some(choice));
}

#[test]
fn direct_checkbox_keys_preserve_three_states_and_binary_result_order() {
    use rustcommander::dialog::DialogBuilder;
    use rustcommander::widgets::Done;

    let mut builder = DialogBuilder::new("flags", "Flags", 40);
    let parent = builder.three_state_checkbox("Parent", Some(true));
    let child = builder.checkbox("Dependent", true);
    builder.link_disable(parent, child);
    builder.three_state_checkbox("Second", Some(false));
    builder.ok_cancel();
    let mut dialog = builder.build();
    for (key, expected) in [('-', Some(false)), ('*', None), ('+', Some(true))] {
        dialog.on_key(Key::char(key));
        assert_eq!(dialog.enabled(child), expected != Some(false));
        let WidgetOut::Done(Done::Dialog(result)) = dialog.on_key(Key::plain(BaseKey::Enter))
        else {
            panic!("Enter must accept the draft");
        };
        assert_eq!(result.three_state_checks, [expected, Some(false)]);
        assert_eq!(result.checks, [true]);
    }
}

#[test]
fn tab_visits_selected_radios_and_arrows_browse_choices_before_space_selects() {
    use rustcommander::dialog::DialogBuilder;
    use rustcommander::widgets::Done;
    let mut b = DialogBuilder::new("radio", "Choices", 40);
    let start = b.checkbox("Start", false);
    let first = b.radio_group(&["One", "Two", "Three"].map(String::from), Some(1));
    let second = b.radio_group(&["Yes", "No"].map(String::from), None);
    b.set_disabled(first[0], true);
    b.ok_cancel();
    let mut d = b.build();
    d.on_key(Key::plain(BaseKey::Tab));
    assert_eq!(d.focus(), Some(first[1]));
    d.on_key(Key::plain(BaseKey::Up));
    assert_eq!(d.focus(), Some(start));
    d.on_key(Key::plain(BaseKey::Tab));
    d.on_key(Key::plain(BaseKey::Down));
    assert_eq!(d.focus(), Some(first[2]));
    let selected = |d: &mut rustcommander::dialog::Dialog| {
        let WidgetOut::Done(Done::Dialog(out)) = d.on_key(Key::plain(BaseKey::Enter)) else {
            panic!("missing dialog result");
        };
        out.radio_selections
    };
    assert_eq!(selected(&mut d), [Some(1), None]);
    d.on_key(Key::char(' '));
    d.on_key(Key::plain(BaseKey::Down));
    d.on_key(Key::char(' '));
    assert_eq!(selected(&mut d), [Some(2), Some(0)]);
    d.on_key(Key::plain(BaseKey::Tab));
    d.on_key(Key::plain(BaseKey::BackTab));
    assert_eq!(d.focus(), Some(second[0]));
    d.on_key(Key::plain(BaseKey::BackTab));
    assert_eq!(d.focus(), Some(first[2]));
}

#[test]
fn dialog_edits_use_profile_word_boundaries_and_delete_unicode_words() {
    use rustcommander::{
        dialog::DialogBuilder,
        input,
        keys::Input,
        widgets::{Done, Modal},
    };
    let tmp = TestScratchDir::new();
    let mut app = App::fresh(tmp.0.clone(), tmp.0.clone());
    app.config.cmdline.word_dividers = "|".into();
    let mut b = DialogBuilder::new("edit", "Edit", 45);
    b.edit("", "猫.語|大阪");
    b.ok_cancel();
    app.modal.push(Modal::Dialog(b.build()));
    let ctrl = |key| Key {
        ctrl: true,
        ..Key::plain(key)
    };
    for key in [
        Key::plain(BaseKey::End),
        ctrl(BaseKey::Left),
        ctrl(BaseKey::Backspace),
    ] {
        input::on_input(&mut app, Input::Key(key));
    }
    let out = app
        .modal
        .last_mut()
        .unwrap()
        .on_key(Key::plain(BaseKey::Enter));
    assert!(matches!(out, WidgetOut::Done(Done::Dialog(r)) if r.texts == ["大阪"]));
    input::on_input(&mut app, Input::Key(ctrl(BaseKey::Delete)));
    let out = app
        .modal
        .last_mut()
        .unwrap()
        .on_key(Key::plain(BaseKey::Enter));
    assert!(matches!(out, WidgetOut::Done(Done::Dialog(r)) if r.texts == [""]));
}

#[test]
fn ctrl_arrows_open_combo_and_page_navigation_keeps_the_draft_until_confirmation() {
    use rustcommander::{
        dialog::DialogBuilder,
        input,
        keys::Input,
        widgets::{Done, Modal},
    };
    let tmp = TestScratchDir::new();
    let mut app = App::fresh(tmp.0.clone(), tmp.0.clone());
    app.rows = 5;
    let mut b = DialogBuilder::new("combo", "Combo", 36);
    b.combo("", (0..18).map(|i| i.to_string()).collect(), 1);
    b.ok_cancel();
    app.modal.push(Modal::Dialog(b.build()));
    let ctrl = |base| Key {
        ctrl: true,
        ..Key::plain(base)
    };
    for key in [
        ctrl(BaseKey::Up),
        Key::plain(BaseKey::PageDown),
        Key::plain(BaseKey::Esc),
    ] {
        input::on_input(&mut app, Input::Key(key));
    }
    assert!(app.modal.last().is_some(), "Escape dismisses the list");
    for key in [
        ctrl(BaseKey::Down),
        Key::plain(BaseKey::PageDown),
        Key::plain(BaseKey::Enter),
    ] {
        input::on_input(&mut app, Input::Key(key));
    }
    let out = app
        .modal
        .last_mut()
        .unwrap()
        .on_key(Key::plain(BaseKey::Enter));
    assert!(matches!(out, WidgetOut::Done(Done::Dialog(r)) if r.combos == [6]));
}

#[test]
fn fixed_editor_lines_split_join_and_leave_the_group_via_tab() {
    use rustcommander::{dialog::DialogBuilder, widgets::Done};
    use BaseKey::*;
    let mut b = DialogBuilder::new("edit-lines", "Command lines", 45);
    let lines = b.editor_lines(&["猫大阪", "third", ""]);
    let after = b.checkbox("After", false);
    b.ok_cancel();
    let mut d = b.build();
    for key in [Home, Right, Enter] {
        assert!(matches!(d.on_key(Key::plain(key)), WidgetOut::Stay));
    }
    assert_eq!(d.focus(), Some(lines[1]));
    let draft = |d: &mut rustcommander::dialog::Dialog| {
        let WidgetOut::Done(Done::Dialog(value)) = d.on_key(Key {
            ctrl: true,
            ..Key::plain(Enter)
        }) else {
            panic!("expected editor line values");
        };
        value.texts
    };
    assert_eq!(draft(&mut d), ["猫", "大阪", "third"]);
    d.on_key(Key::plain(Enter)); // no room for a fourth line
    assert_eq!(draft(&mut d), ["猫", "大阪", "third"]);
    d.on_key(Key::plain(Backspace));
    assert_eq!(draft(&mut d), ["猫大阪", "third", ""]);
    assert_eq!(d.focus(), Some(lines[0]));
    d.on_key(Key::plain(End));
    d.on_key(Key::plain(Delete));
    assert_eq!(draft(&mut d), ["猫大阪third", "", ""]);
    d.on_key(Key::plain(Tab));
    assert_eq!(d.focus(), Some(after));
    d.on_key(Key::plain(BackTab));
    assert_eq!(d.focus(), Some(lines[0]));
    d.on_key(Key::plain(PageDown));
    assert_eq!(d.focus(), Some(lines[2]));
    d.on_key(Key::plain(PageUp));
    assert_eq!(d.focus(), Some(lines[0]));
    d.on_key(Key {
        ctrl: true,
        ..Key::char('y')
    });
    assert_eq!(draft(&mut d), ["", "", ""]);
}

#[test]
fn dialog_paste_preserves_all_lines_in_a_single_edit() {
    use rustcommander::{dialog::DialogBuilder, widgets::Done};
    let mut b = DialogBuilder::new("paste", "Edit", 30);
    b.edit("", "old");
    b.ok_cancel();
    let mut dialog = b.build();
    dialog.paste("\r\n雪\r\n\n  second\nthird\r");
    assert!(
        matches!(dialog.on_key(Key::plain(BaseKey::Enter)), WidgetOut::Done(Done::Dialog(result)) if result.texts == ["雪   second third"])
    );
}
