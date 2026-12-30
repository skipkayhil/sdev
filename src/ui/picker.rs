use frizbee::{Config, MatchIndices, Matcher};
use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    style::Style,
    text::{Line, Span},
    widgets::Widget,
};
use ratatui_widgets::{block::Block, borders::Borders};

struct Item<T>(String, T);

impl<T> AsRef<str> for Item<T> {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

pub struct Picker<T> {
    items: Vec<Item<T>>,
    matches: Vec<MatchIndices>,
}

const DARK_GRAY: Style = Style::new().dark_gray();

impl<T> Picker<T> {
    pub fn new(items: impl IntoIterator<Item = (String, T)>) -> Self {
        let mut picker = Self {
            items: items
                .into_iter()
                .map(|(label, data)| Item(label, data))
                .collect(),
            matches: Vec::new(),
        };
        picker.search("");
        picker
    }

    pub fn search(&mut self, query: &str) {
        self.matches =
            Matcher::from_query(query, &Config::default()).match_list_indices(&self.items);
    }

    pub fn len(&self) -> usize {
        self.matches.len()
    }

    pub fn get(&self, row: usize) -> Option<&T> {
        let matched = self.matches.get(row)?;
        Some(&self.items[matched.index as usize].1)
    }

    pub fn render(&self, selected_index: usize, area: Rect, buf: &mut Buffer) {
        let block = Block::default()
            .borders(Borders::BOTTOM)
            .border_style(DARK_GRAY);
        let inner = block.inner(area);
        Widget::render(block, area, buf);

        let gutter = 2.min(inner.width);
        for (index, matched) in (0..inner.height).zip(self.matches.iter()) {
            let row_is_selected = selected_index == index.into();

            let y = inner.bottom() - 1 - index;

            let base = if row_is_selected {
                Widget::render("> ", Rect::new(inner.x, y, gutter, 1), buf);

                Style::new()
            } else {
                DARK_GRAY
            };

            let label = Span::raw(self.items[matched.index as usize].as_ref());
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
