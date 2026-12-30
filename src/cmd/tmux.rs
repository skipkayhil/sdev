use std::path::Path;

use clap::ValueEnum;
use ratatui_crossterm::crossterm::event::{self, KeyCode, KeyEventKind};
use walkdir::WalkDir;

use crate::repo::GitRepo;
use crate::shell::tmux::{Session, list_sessions};
use crate::ui::picker::{Picker, strategy::rank_paths};
use crate::ui::ratinit::{self, DefaultTerminal};

mod ui;

#[derive(Clone, Copy, ValueEnum)]
pub enum Mode {
    Repos,
    Sessions,
}

struct App {
    mode: Mode,
    repo_picker: Picker<GitRepo>,
    session_picker: Picker<Session>,
    search: String,
    selected: usize,
}

impl App {
    fn try_new(mode: Mode, root: &Path) -> anyhow::Result<Self> {
        let repos = list_repositories(root);

        let sessions = list_sessions()?
            .into_iter()
            .map(|session| (session.name_str().into(), session));

        Ok(Self {
            mode,
            repo_picker: Picker::new(repos).with_strategy(rank_paths),
            session_picker: Picker::new(sessions),
            search: String::new(),
            selected: 0,
        })
    }

    fn select(&mut self, row: usize) {
        let count = match self.mode {
            Mode::Repos => self.repo_picker.len(),
            Mode::Sessions => self.session_picker.len(),
        };
        self.selected = row.min(count.saturating_sub(1));
    }

    fn update_search(&mut self) {
        match self.mode {
            Mode::Repos => self.repo_picker.search(&self.search),
            Mode::Sessions => self.session_picker.search(&self.search),
        }
        self.select(self.selected);
    }

    fn run(&mut self, terminal: &mut DefaultTerminal) -> anyhow::Result<bool> {
        loop {
            terminal.draw(|frame| ui::render(self, frame))?;

            if let event::Event::Key(key) = event::read()?
                && key.kind == KeyEventKind::Press
            {
                match key.code {
                    KeyCode::Esc => return Ok(false),
                    KeyCode::Enter => return Ok(true),
                    KeyCode::Up => self.select(self.selected.saturating_add(1)),
                    KeyCode::Down => self.select(self.selected.saturating_sub(1)),
                    KeyCode::Char(key) => {
                        self.search.push(key);
                        self.update_search();
                    }
                    KeyCode::Backspace => {
                        self.search.pop();
                        self.update_search();
                    }
                    KeyCode::Tab => {
                        self.mode = match self.mode {
                            Mode::Repos => Mode::Sessions,
                            Mode::Sessions => Mode::Repos,
                        };
                        self.update_search();
                    }
                    _ => (),
                }
            }
        }
    }
}

fn list_repositories(root: &Path) -> Vec<(String, GitRepo)> {
    let mut repos = Vec::new();
    let mut entries = WalkDir::new(root).into_iter();
    while let Some(Ok(entry)) = entries.next() {
        if entry.path().join(".git").read_dir().is_ok() {
            entries.skip_current_dir();
            if let Some(name) = entry.file_name().to_str() {
                let repo = GitRepo::new(name.into(), entry.path().into());
                let label = repo.relative_path(root).to_string_lossy().into_owned();
                repos.push((label, repo));
            }
        }
    }
    repos
}

pub fn run(mode: Mode, config: crate::Config) -> anyhow::Result<()> {
    let mut terminal = ratinit::init();

    let mut app = App::try_new(mode, &config.root)?;
    let chosen = app.run(&mut terminal);

    ratinit::restore();

    if chosen? {
        match app.mode {
            Mode::Repos => {
                if let Some(repo) = app.repo_picker.get(app.selected) {
                    Session::find_or_create_in(repo.name(), repo.path())?.attach_or_switch()?;
                }
            }
            Mode::Sessions => {
                if let Some(session) = app.session_picker.get(app.selected) {
                    session.attach_or_switch()?;
                }
            }
        }
    }
    Ok(())
}
