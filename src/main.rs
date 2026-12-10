//! Process entry. The terminal session lives here so a panic can restore the console.

use std::io::{self, BufRead, Write};
use std::panic;
use std::time::Duration;

use rustcommander::platform::{self, console};
use rustcommander::{actions, draw, input, jobs, App};

fn main() {
    platform::init();
    let mut ui = match console::enter() {
        Ok(ui) => ui,
        Err(err) => {
            eprintln!("rustcommander: {err}");
            return;
        }
    };
    let previous = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        console::leave();
        previous(info);
    }));

    let mut app = App::boot();
    if let Ok(size) = ui.size() {
        input::on_input(&mut app, rustcommander::keys::Input::Resize(size.width, size.height));
    }

    let result = event_loop(&mut ui, &mut app);
    rustcommander::tree::flush(&mut app);
    if app.config.auto_save {
        let _ = app.save();
    }
    console::leave();
    if let Err(err) = result {
        eprintln!("rustcommander: {err}");
    }
}

fn event_loop(ui: &mut console::Ui, app: &mut App) -> io::Result<()> {
    loop {
        if let Some(maximize)=app.take_video_request(){console::maximize_window(maximize)?;}
        if app.quit {
            break;
        }
        if app.job.is_some() && !app.job.as_ref().is_some_and(|job| job.paused()) {
            let done = jobs::step(app);
            actions::finish_if_done(app, done);
        }
        actions::poll_job_prompt(app);
        let file_scroll_busy = input::poll_file_scrollbar(app, std::time::Instant::now());
        let tree_busy = rustcommander::tree::poll(app);
        let list_busy = match app.modal.last_mut() {
            Some(rustcommander::widgets::Modal::Dialog(dialog)) => dialog.poll_list_scrollbar(
                ratatui::layout::Rect::new(0, 0, app.cols, app.rows),
                std::time::Instant::now(),
            ),
            _ => false,
        };
        if let Some(cmd) = app.shell.take() {
            let _interrupt = console::ShellInterrupt::install()?;
            console::suspend();
            match cmd.execute(app) {
                Ok(code) => println!("\nExit code {code}"),
                Err(err) => println!("\n{err}"),
            }
            println!("Press Enter to return");
            let _ = io::stdout().flush();
            wait_enter();
            console::resume()?;
            app.refresh_both();
            ui.clear()?;
        }
        rustcommander::auxpanel::refresh(app);
        let scanning = rustcommander::auxpanel::advance(app);
        #[cfg(target_os = "linux")]
        if platform::native_messages::take_redraw() { ui.clear()?; }
        ui.draw(|frame| {
            draw::render(app, frame.area(), frame.buffer_mut());
        })?;
        console::set_title(&app.terminal_title());
        let timeout = if app.job.is_some() {
            Duration::from_millis(0)
        } else if scanning || tree_busy || list_busy || file_scroll_busy {
            Duration::from_millis(20)
        } else if app.config.show_clock {
            Duration::from_millis(200)
        } else {
            Duration::from_secs(1)
        };
        if input::poll_macro(app) { continue; }
        if let Some(event) = console::poll(timeout)? {
            input::on_input(app, event);
        }
    }
    Ok(())
}

fn wait_enter() {
    let mut line = String::new();
    let _ = io::stdin().lock().read_line(&mut line);
}
