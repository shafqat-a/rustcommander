//! Process entry. The terminal session lives here so a panic can restore the console.

use std::io::{self, BufRead, Write};
use std::panic;
use std::time::Duration;

use rustcommander::platform::{self, console, path, process};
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
        if app.quit {
            break;
        }
        if app.job.is_some() && !app.job.as_ref().is_some_and(|job| job.paused()) {
            let done = jobs::step(app);
            actions::finish_if_done(app, done);
        }
        actions::poll_job_prompt(app);
        let tree_busy = rustcommander::tree::poll(app);
        if let Some(cmd) = app.shell.take() {
            console::suspend();
            match process::run_inherit(&cmd.line, &cmd.cwd) {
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
        ui.draw(|frame| {
            draw::render(app, frame.area(), frame.buffer_mut());
        })?;
        let title = format!("rustcommander - {}", path::display(&app.work_dir()));
        console::set_title(&title);
        let timeout = if app.job.is_some() {
            Duration::from_millis(0)
        } else if scanning || tree_busy {
            Duration::from_millis(20)
        } else if app.config.show_clock {
            Duration::from_millis(200)
        } else {
            Duration::from_secs(1)
        };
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
