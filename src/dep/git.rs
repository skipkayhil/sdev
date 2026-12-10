use std::{fs, io::stdout, path::PathBuf, sync::mpsc, thread, time::Duration};

use gix::Url;
use gix::interrupt::IS_INTERRUPTED;

use ratatui_core::style::{Color, Style, Stylize};
use ratatui_core::symbols;
use ratatui_core::{
    layout::{Alignment, Rect},
    terminal::{Frame, Terminal, TerminalOptions, Viewport},
    text::Line,
    widgets::Widget,
};

use ratatui_widgets::{gauge::LineGauge, paragraph::Paragraph};

use ratatui_crossterm::CrosstermBackend;
use ratatui_crossterm::crossterm::terminal::{disable_raw_mode, enable_raw_mode};

use crate::dep::{Dep, MeetResult, MetResult};
use crate::ui::ratinit::DefaultTerminal;

const MAX_PROGRESS_WIDTH: u16 = 100;
const PERCENT_WIDTH: u16 = 5;

enum FetchEvent {
    Url(Option<String>),
    Done,
}

fn render_progress(
    frame: &mut Frame,
    area: Rect,
    progress_tree: &gix::progress::prodash::tree::Root,
) {
    let mut tasks = Vec::new();
    progress_tree.sorted_snapshot(&mut tasks);

    let row_width = area.width.min(MAX_PROGRESS_WIDTH);

    for (i, (key, task)) in tasks.iter().enumerate().take(area.height as usize) {
        let row = Rect::new(area.x, area.y + i as u16, row_width, 1);
        let name = format!("{}{}", "  ".repeat(key.level() as usize + 1), task.name);

        let Some(fraction) = task.progress.as_ref().and_then(|p| p.fraction()) else {
            frame.render_widget(Paragraph::new(name), row);
            continue;
        };

        let fraction = fraction.clamp(0.0, 1.0);

        if row_width <= PERCENT_WIDTH {
            frame.render_widget(Paragraph::new(name), row);
            continue;
        }

        let gauge_width = row_width - PERCENT_WIDTH;
        let percent = (fraction * 100.0).floor() as u8;

        frame.render_widget(
            LineGauge::default()
                .label(name)
                .ratio(f64::from(fraction))
                .filled_style(Style::default().fg(Color::Green))
                .unfilled_style(Style::default().fg(Color::DarkGray))
                .filled_symbol(symbols::line::THICK_HORIZONTAL)
                .unfilled_symbol(symbols::line::THICK_HORIZONTAL),
            Rect::new(row.x, row.y, gauge_width, 1),
        );

        frame.render_widget(
            Paragraph::new(format!("{percent:>3}%")).alignment(Alignment::Right),
            Rect::new(row.x + gauge_width, row.y, PERCENT_WIDTH, 1),
        );
    }
}

pub struct Clone {
    url: Url,
    path: PathBuf,
}

impl Clone {
    pub fn new(url: Url, path: PathBuf) -> Self {
        Self { url, path }
    }

    fn run(&self, terminal: &mut DefaultTerminal) -> MeetResult {
        terminal.insert_before(1, |buf| {
            Line::from(vec!["dst ".dark_gray(), self.path.to_string_lossy().into()])
                .render(buf.area, buf);
        })?;

        let progress_tree = gix::progress::prodash::tree::Root::new();
        let worker_progress = progress_tree.clone();

        let (fetch_tx, fetch_rx) = mpsc::channel();

        let url = self.url.clone();
        let path = self.path.clone();

        let worker = thread::spawn(move || -> MeetResult {
            fs::create_dir_all(&path)?;

            let fetch_url_tx = fetch_tx.clone();

            let mut prepare_clone =
                gix::prepare_clone(url, &path)?.configure_remote(move |remote| {
                    let fetch_url = remote
                        .url(gix::remote::Direction::Fetch)
                        .map(ToString::to_string);

                    let _ = fetch_url_tx.send(FetchEvent::Url(fetch_url));

                    Ok(remote)
                });

            let fetch_progress = worker_progress.add_child("fetch");

            let (mut prepare_checkout, _) =
                prepare_clone.fetch_then_checkout(fetch_progress, &IS_INTERRUPTED)?;

            let _ = fetch_tx.send(FetchEvent::Done);

            let worktree_progress = worker_progress.add_child("checkout");

            prepare_checkout.main_worktree(worktree_progress, &IS_INTERRUPTED)?;

            Ok(())
        });

        let fetch_url = match fetch_rx.recv() {
            Ok(FetchEvent::Url(Some(url))) => url,
            _ => self.url.to_string(),
        };

        terminal.insert_before(1, |buf| {
            Line::from(vec!["src ".dark_gray(), fetch_url.into()]).render(buf.area, buf);
        })?;

        terminal.insert_before(1, |buf| {
            Line::default().render(buf.area, buf);
        })?;

        let spinner_frames = ["⣾", "⣽", "⣻", "⢿", "⡿", "⣟", "⣯", "⣷"];
        let mut spinner_index = 0;
        let mut fetch_done = false;
        let mut render_error = None;

        while !worker.is_finished() && render_error.is_none() {
            match fetch_rx.recv_timeout(Duration::from_millis(100)) {
                Ok(FetchEvent::Done) => {
                    fetch_done = true;

                    if let Err(err) = terminal.insert_before(1, |buf| {
                        Line::from(vec!["✓".green(), " fetch".into()]).render(buf.area, buf);
                    }) {
                        render_error = Some(anyhow::Error::from(err));
                        break;
                    }
                }
                Ok(FetchEvent::Url(_)) => {}
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }

            let draw_result = terminal.draw(|frame| {
                let area = frame.area();

                let progress_area = if fetch_done {
                    area
                } else {
                    let spinner = spinner_frames[spinner_index % spinner_frames.len()];

                    frame.render_widget(
                        Line::from(vec![spinner.cyan(), " fetch".into()]),
                        Rect::new(area.x, area.y, area.width, 1),
                    );

                    Rect::new(
                        area.x,
                        area.y.saturating_add(1),
                        area.width,
                        area.height.saturating_sub(1),
                    )
                };

                render_progress(frame, progress_area, &progress_tree);
            });

            spinner_index += 1;

            if let Err(err) = draw_result {
                render_error = Some(anyhow::Error::from(err));
                break;
            }
        }

        let worker_result = worker
            .join()
            .map_err(|_| anyhow::anyhow!("Git worker panicked"))?;

        if let Some(err) = render_error {
            return Err(err);
        }

        if !fetch_done {
            terminal.insert_before(1, |buf| {
                Line::from(vec!["✓".green(), " fetch".into()]).render(buf.area, buf);
            })?;
        }

        worker_result?;

        terminal.insert_before(1, |buf| {
            Line::from(vec!["✓".green(), " clone".into()]).render(buf.area, buf);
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
                viewport: Viewport::Inline(10),
            },
        )
        .expect("failed to initialize terminal");
        // END ratatui::init_with_options

        let result = self.run(&mut terminal);

        Clone::restore();

        result
    }
}
