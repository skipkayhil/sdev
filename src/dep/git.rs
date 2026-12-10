use std::{
    fs,
    io::stdout,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU8, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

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

const FETCH_NOT_DONE: u8 = 0;
const FETCH_DONE: u8 = 1;
const FETCH_WRITTEN: u8 = 2;

const MAX_PROGRESS_WIDTH: u16 = 100;
const PERCENT_WIDTH: u16 = 5;

fn render_progress(
    frame: &mut Frame,
    area: Rect,
    progress_tree: &gix::progress::prodash::tree::Root,
) {
    let mut tasks = Vec::new();
    progress_tree.sorted_snapshot(&mut tasks);

    let row_width = area.width.min(MAX_PROGRESS_WIDTH);

    for (i, (key, task)) in tasks.iter().enumerate() {
        if i >= area.height as usize {
            break;
        }

        let row = Rect::new(area.x, area.y + i as u16, row_width, 1);

        let indent = "  ".repeat(key.level() as usize + 1);
        let name = format!("{indent}{}", task.name);

        if let Some(fraction) = task.progress.as_ref().and_then(|p| p.fraction()) {
            let fraction = fraction.clamp(0.0, 1.0);
            let percent = (fraction * 100.0).floor() as u8;

            if row_width > PERCENT_WIDTH {
                let gauge_width = row_width - PERCENT_WIDTH;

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
            } else {
                frame.render_widget(Paragraph::new(name), row);
            }
        } else {
            frame.render_widget(Paragraph::new(name), row);
        }
    }
}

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
            Line::from(vec![
                "dst".dark_gray(),
                format!(" {}", self.path.to_string_lossy()).into(),
            ])
            .render(buf.area, buf);
        })?;

        let progress_tree = gix::progress::prodash::tree::Root::new();
        let worker_progress = progress_tree.clone();

        let fetch_state = Arc::new(AtomicU8::new(FETCH_NOT_DONE));
        let worker_fetch_state = Arc::clone(&fetch_state);

        let (fetch_url_tx, fetch_url_rx) = mpsc::sync_channel(1);

        let url = self.url.clone();
        let path = self.path.clone();

        let worker = thread::spawn(move || -> MeetResult {
            fs::create_dir_all(&path)?;

            let mut prepare_clone =
                gix::prepare_clone(url, &path)?.configure_remote(move |remote| {
                    let fetch_url = remote
                        .url(gix::remote::Direction::Fetch)
                        .map(ToString::to_string);

                    let _ = fetch_url_tx.send(fetch_url);

                    Ok(remote)
                });

            let fetch_progress = worker_progress.add_child("fetch");

            let (mut prepare_checkout, _) =
                prepare_clone.fetch_then_checkout(fetch_progress, &IS_INTERRUPTED)?;

            worker_fetch_state.store(FETCH_DONE, Ordering::Release);

            let worktree_progress = worker_progress.add_child("checkout");

            prepare_checkout.main_worktree(worktree_progress, &IS_INTERRUPTED)?;

            Ok(())
        });

        let fetch_url = fetch_url_rx
            .recv()
            .ok()
            .flatten()
            .unwrap_or_else(|| self.url.to_string());

        terminal.insert_before(1, |buf| {
            Line::from(vec!["src".dark_gray(), format!(" {fetch_url}").into()])
                .render(buf.area, buf);
        })?;

        terminal.insert_before(1, |buf| {
            Line::default().render(buf.area, buf);
        })?;

        let spinner_frames = ["⣾", "⣽", "⣻", "⢿", "⡿", "⣟", "⣯", "⣷"];
        let mut spinner_index = 0;

        let mut render_error = None;

        while !worker.is_finished() {
            if fetch_state
                .compare_exchange(
                    FETCH_DONE,
                    FETCH_WRITTEN,
                    Ordering::AcqRel,
                    Ordering::Acquire,
                )
                .is_ok()
            {
                if let Err(err) = terminal.insert_before(1, |buf| {
                    Line::from(vec!["✓".green(), " fetch".into()]).render(buf.area, buf);
                }) {
                    fetch_state.store(FETCH_DONE, Ordering::Release);
                    render_error = Some(anyhow::Error::from(err));
                    break;
                }
            }

            let fetch_done = fetch_state.load(Ordering::Acquire) >= FETCH_DONE;

            let draw_result = terminal.draw(|frame| {
                let area = frame.area();

                let progress_area = if fetch_done {
                    area
                } else {
                    let spinner = spinner_frames[spinner_index % spinner_frames.len()];

                    frame.render_widget(
                        Paragraph::new(Line::from(vec![spinner.cyan(), " fetch".into()])),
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

            thread::sleep(Duration::from_millis(100));
        }

        let worker_result = worker
            .join()
            .map_err(|_| anyhow::anyhow!("Git worker panicked"))?;

        if let Some(err) = render_error {
            return Err(err);
        }

        if fetch_state.load(Ordering::Acquire) != FETCH_WRITTEN {
            terminal.insert_before(1, |buf| {
                Line::from(vec!["✓".green(), " fetch".into()]).render(buf.area, buf);
            })?;
        }

        worker_result?;

        terminal.insert_before(1, |buf| {
            Paragraph::new(Line::from(vec!["✓".green(), " clone".into()])).render(buf.area, buf);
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
