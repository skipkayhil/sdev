use std::fs;
use std::path::PathBuf;

use gix::Url;
use gix::interrupt::IS_INTERRUPTED;
use gix::progress::Discard;
use ratatui_core::{
    style::Stylize,
    terminal::{TerminalOptions, Viewport},
    text::Line,
    widgets::Widget,
};
use ratatui_widgets::paragraph::Paragraph;

use crate::dep::{Dep, MeetResult, MetResult};
use crate::ui::ratinit::DefaultTerminal;

use ratatui_core::terminal::Terminal;
use ratatui_crossterm::CrosstermBackend;
use ratatui_crossterm::crossterm::terminal::{disable_raw_mode, enable_raw_mode};
use std::io::stdout;

pub struct Clone {
    url: Url,
    path: PathBuf,
}

impl Clone {
    pub fn new(url: Url, path: PathBuf) -> Self {
        Clone { url, path }
    }

    fn run(&self, terminal: &mut DefaultTerminal) -> MeetResult {
        terminal.insert_before(1, |buf| {
            Line::from(vec!["src".dark_gray(), format!(" {}", self.url).into()])
                .render(buf.area, buf);
        })?;
        terminal.insert_before(1, |buf| {
            Line::from(vec![
                "dst".dark_gray(),
                format!(" {}", self.path.to_string_lossy()).into(),
            ])
            .render(buf.area, buf);
        })?;

        fs::create_dir_all(&self.path)?;

        let mut prepare_clone = gix::prepare_clone(self.url.clone(), &self.path)?;

        terminal.draw(|f| {
            f.render_widget("cloning...", f.area());
        })?;

        let (mut prepare_checkout, _) =
            prepare_clone.fetch_then_checkout(Discard, &IS_INTERRUPTED)?;

        terminal.insert_before(1, |buf| {
            Line::from(vec!["✓".green(), " fetched".into()]).render(buf.area, buf);
        })?;

        terminal.draw(|f| {
            f.render_widget("checking out...", f.area());
        })?;

        prepare_checkout.main_worktree(Discard, &IS_INTERRUPTED)?;

        terminal.insert_before(1, |buf| {
            Paragraph::new(Line::from(vec!["✓".green(), " cloned".into()])).render(buf.area, buf);
        })?;

        Ok(())
    }

    fn restore() {
        if let Err(err) = disable_raw_mode() {
            std::eprintln!("failed to restore terminal: {err}");
        }
    }
}

impl Dep for Clone {
    fn met(&self) -> MetResult {
        Ok(self.path.join(".git").is_dir().into())
    }

    fn meet(&self) -> MeetResult {
        // BEG ratatui::init_with_options except panic hook doesn't LeaveAlternateScreen
        // BEG set_panic_hook();
        {
            let hook = std::panic::take_hook();

            std::panic::set_hook(Box::new(move |info| {
                Clone::restore();
                hook(info);
            }));
        }
        // END set_panic_hook();
        enable_raw_mode()?;
        let backend = CrosstermBackend::new(stdout());
        let mut terminal = Terminal::with_options(
            backend,
            TerminalOptions {
                viewport: Viewport::Inline(5),
            },
        )
        .expect("failed to initialize terminal");
        // END ratatui::init_with_options

        let result = self.run(&mut terminal);

        Clone::restore();

        result
    }
}
