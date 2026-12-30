use frizbee::{Config, MatchIndices, Matcher, Pattern};
use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    style::Style,
    text::{Line, Span},
    widgets::Widget,
};
use ratatui_widgets::{block::Block, borders::Borders};

pub mod strategy;

pub type MatchStrategy = fn(labels: &[String], query: &[Pattern], matches: &mut Vec<MatchIndices>);

pub struct Picker<T> {
    labels: Vec<String>,
    items: Vec<T>,
    matches: Vec<MatchIndices>,
    selected_row: usize,
    strategy: MatchStrategy,
}

const DARK_GRAY: Style = Style::new().dark_gray();

impl<T> Picker<T> {
    pub fn new(items: impl IntoIterator<Item = (String, T)>) -> Self {
        let (labels, items) = items.into_iter().unzip();
        let mut picker = Self {
            labels,
            items,
            matches: Vec::new(),
            selected_row: 0,
            strategy: |_, _, _| {},
        };
        picker.search("");
        picker
    }

    pub fn with_strategy(mut self, strategy: MatchStrategy) -> Self {
        self.strategy = strategy;
        self.search("");
        self
    }

    pub fn search(&mut self, query: &str) {
        let mut matcher = Matcher::from_query(query, &Config::default());
        self.matches = matcher.match_list_indices(&self.labels);
        (self.strategy)(&self.labels, matcher.patterns(), &mut self.matches);
        self.select_row(self.selected_row);
    }

    fn select_row(&mut self, row: usize) {
        self.selected_row = row.min(self.matches.len().saturating_sub(1));
    }

    pub fn select_next(&mut self) {
        self.select_row(self.selected_row.saturating_add(1));
    }

    pub fn select_prev(&mut self) {
        self.selected_row = self.selected_row.saturating_sub(1);
    }

    pub fn selected(&self) -> Option<&T> {
        let matched = self.matches.get(self.selected_row)?;
        self.items.get(matched.index as usize)
    }

    pub fn render(&self, area: Rect, buf: &mut Buffer) {
        let block = Block::default()
            .borders(Borders::BOTTOM)
            .border_style(DARK_GRAY);
        let inner = block.inner(area);
        Widget::render(block, area, buf);

        let gutter = 2.min(inner.width);
        for (index, matched) in (0..inner.height).zip(self.matches.iter()) {
            let row_is_selected = self.selected_row == index.into();

            let y = inner.bottom() - 1 - index;

            let base = if row_is_selected {
                Widget::render("> ", Rect::new(inner.x, y, gutter, 1), buf);

                Style::new()
            } else {
                DARK_GRAY
            };

            let label = Span::raw(self.labels[matched.index as usize].as_str());
            let highlighted_label: Line = label
                .styled_graphemes(base)
                .map(|grapheme| {
                    // Frizbee reports bytes in the original label, including any control
                    // characters Ratatui skips when it renders the label.
                    let bytes = label.content.substr_range(grapheme.symbol).unwrap();
                    let hit = matched
                        .indices
                        .iter()
                        .any(|&i| bytes.contains(&(i as usize)));
                    Span::styled(grapheme.symbol, if hit { base.red() } else { base })
                })
                .collect();

            Widget::render(
                highlighted_label,
                Rect::new(inner.x + gutter, y, inner.width - gutter, 1),
                buf,
            );
        }
    }
}
