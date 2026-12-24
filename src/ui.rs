use eframe::egui::{
    self, Align, Color32, CornerRadius, FontId, Key, Layout, RichText, Stroke, Vec2,
};

const BG: Color32 = Color32::from_rgb(18, 20, 25);
const PANEL: Color32 = Color32::from_rgb(25, 28, 35);
const MUTED: Color32 = Color32::from_rgb(144, 153, 169);
const ACCENT: Color32 = Color32::from_rgb(126, 181, 255);

/// Show the application or project picker and return the selected source index.
pub fn choose(projects: bool, items: Vec<crate::Item>) -> Result<Option<usize>, String> {
    let (sender, receiver) = std::sync::mpsc::channel();
    let title = if projects {
        "Nido · Progetti"
    } else {
        "Nido · Applicazioni"
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_app_id("nido")
            .with_title(title)
            .with_inner_size([760.0, 520.0])
            .with_min_inner_size([600.0, 400.0])
            .with_transparent(false)
            .with_decorations(false),
        ..Default::default()
    };
    eframe::run_native(
        title,
        options,
        Box::new(move |_cc| Ok(Box::new(Launcher::new(projects, items, sender)))),
    )
    .map_err(|e| format!("could not open Nido launcher: {e}"))?;
    Ok(receiver.try_recv().ok().flatten())
}

struct Launcher {
    projects: bool,
    items: Vec<crate::Item>,
    query: String,
    selected: usize,
    sender: std::sync::mpsc::Sender<Option<usize>>,
    sent: bool,
}

impl Launcher {
    fn new(
        projects: bool,
        items: Vec<crate::Item>,
        sender: std::sync::mpsc::Sender<Option<usize>>,
    ) -> Self {
        Self {
            projects,
            items,
            query: String::new(),
            selected: 0,
            sender,
            sent: false,
        }
    }

    fn matches(&self) -> Vec<(usize, i32)> {
        let query = self.query.trim().to_lowercase();
        let mut rows: Vec<_> = self
            .items
            .iter()
            .enumerate()
            .filter_map(|(i, item)| {
                let score = fuzzy_score(&query, &format!("{} {}", item.name, item.detail))?;
                Some((i, score))
            })
            .collect();
        rows.sort_by(|a, b| {
            b.1.cmp(&a.1).then_with(|| {
                self.items[a.0]
                    .name
                    .to_lowercase()
                    .cmp(&self.items[b.0].name.to_lowercase())
            })
        });
        rows
    }

    fn finish(&mut self, value: Option<usize>, ctx: &egui::Context) {
        if !self.sent {
            let _ = self.sender.send(value);
            self.sent = true;
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }
}

impl eframe::App for Launcher {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let rows = self.matches();
        self.selected = self.selected.min(rows.len().saturating_sub(1));
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.finish(None, &ctx);
            return;
        }
        if ctx.input(|i| i.key_pressed(Key::ArrowDown)) && !rows.is_empty() {
            self.selected = (self.selected + 1).min(rows.len() - 1);
        }
        if ctx.input(|i| i.key_pressed(Key::ArrowUp)) {
            self.selected = self.selected.saturating_sub(1);
        }
        if ctx.input(|i| i.key_pressed(Key::Enter)) {
            if let Some((index, _)) = rows.get(self.selected) {
                self.finish(Some(*index), &ctx);
                return;
            }
        }

        let visuals = ctx.style_of(egui::Theme::Dark).visuals.clone();
        ctx.set_visuals(egui::Visuals {
            panel_fill: BG,
            window_fill: PANEL,
            override_text_color: Some(Color32::from_rgb(232, 236, 244)),
            ..visuals
        });
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(BG).inner_margin(22))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(if self.projects { "◈" } else { "⌕" })
                            .size(25.0)
                            .color(ACCENT),
                    );
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(if self.projects {
                                "Progetti"
                            } else {
                                "Applicazioni"
                            })
                            .font(FontId::proportional(20.0))
                            .strong(),
                        );
                        ui.label(RichText::new("Nido launcher").size(11.0).color(MUTED));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new("ESC  chiudi     ↑ ↓  seleziona     ↵  apri")
                                .size(11.0)
                                .color(MUTED),
                        );
                    });
                });
                ui.add_space(18.0);
                let response = ui.add_sized(
                    [ui.available_width(), 46.0],
                    egui::TextEdit::singleline(&mut self.query)
                        .hint_text(if self.projects {
                            "Cerca un progetto…"
                        } else {
                            "Cerca un'applicazione…"
                        })
                        .font(FontId::proportional(16.0)),
                );
                if self.query.is_empty() {
                    response.request_focus();
                }
                ui.add_space(14.0);
                let available = ui.available_height();
                let preview_width = if self.projects { 224.0 } else { 0.0 };
                ui.horizontal_top(|ui| {
                    let list_width = (ui.available_width()
                        - if self.projects {
                            preview_width + 16.0
                        } else {
                            0.0
                        })
                    .max(180.0);
                    ui.allocate_ui_with_layout(
                        Vec2::new(list_width, available),
                        Layout::top_down(Align::Min),
                        |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt("launcher-results")
                                .show(ui, |ui| {
                                    if rows.is_empty() {
                                        ui.add_space(26.0);
                                        ui.vertical_centered(|ui| {
                                            ui.label(
                                                RichText::new("Nessun risultato")
                                                    .size(15.0)
                                                    .color(MUTED),
                                            );
                                        });
                                    }
                                    for (position, (index, _)) in rows.iter().enumerate() {
                                        let item = &self.items[*index];
                                        let active = position == self.selected;
                                        let frame = if active {
                                            egui::Frame::new()
                                                .fill(Color32::from_rgb(38, 48, 64))
                                                .stroke(Stroke::new(1.0, ACCENT))
                                        } else {
                                            egui::Frame::new()
                                                .fill(PANEL)
                                                .stroke(Stroke::new(1.0, Color32::TRANSPARENT))
                                        };
                                        let response = frame
                                            .corner_radius(CornerRadius::same(9))
                                            .inner_margin(egui::Margin::symmetric(12, 9))
                                            .show(ui, |ui| {
                                                ui.set_min_width((list_width - 26.0).max(120.0));
                                                ui.horizontal(|ui| {
                                                    ui.label(
                                                        RichText::new(if self.projects {
                                                            "▣"
                                                        } else {
                                                            "●"
                                                        })
                                                        .color(if active { ACCENT } else { MUTED })
                                                        .size(15.0),
                                                    );
                                                    ui.vertical(|ui| {
                                                        ui.label(
                                                            RichText::new(&item.name)
                                                                .strong()
                                                                .size(14.0),
                                                        );
                                                        if !item.detail.trim().is_empty() {
                                                            ui.label(
                                                                RichText::new(&item.detail)
                                                                    .size(11.0)
                                                                    .color(MUTED),
                                                            );
                                                        }
                                                    });
                                                });
                                            })
                                            .response
                                            .interact(egui::Sense::click());
                                        if position == self.selected {
                                            response.scroll_to_me(Some(Align::Center));
                                        }
                                        if response.clicked() {
                                            self.selected = position;
                                        }
                                        if response.double_clicked() {
                                            self.finish(Some(*index), &ctx);
                                        }
                                        ui.add_space(5.0);
                                    }
                                });
                        },
                    );
                    if self.projects {
                        ui.allocate_ui_with_layout(
                            Vec2::new(preview_width, available),
                            Layout::top_down(Align::Min),
                            |ui| {
                                egui::Frame::new()
                                    .fill(PANEL)
                                    .stroke(Stroke::new(1.0, Color32::from_rgb(43, 48, 58)))
                                    .corner_radius(CornerRadius::same(10))
                                    .inner_margin(14)
                                    .show(ui, |ui| {
                                        ui.label(
                                            RichText::new("ANTEPRIMA LAYOUT")
                                                .size(10.0)
                                                .strong()
                                                .color(MUTED),
                                        );
                                        ui.add_space(12.0);
                                        let preview = ui
                                            .available_size_before_wrap()
                                            .x
                                            .min(ui.available_size_before_wrap().y)
                                            .max(100.0);
                                        let (rect, _) = ui.allocate_exact_size(
                                            Vec2::new(ui.available_width(), preview),
                                            egui::Sense::hover(),
                                        );
                                        if let Some((index, _)) = rows.get(self.selected) {
                                            if let Some(layout) = &self.items[*index].layout {
                                                paint_layout(ui, layout, rect, 0);
                                            } else {
                                                placeholder(ui, rect, "Nessun layout");
                                            }
                                        } else {
                                            placeholder(ui, rect, "Seleziona un progetto");
                                        }
                                        ui.add_space(10.0);
                                        if let Some((index, _)) = rows.get(self.selected) {
                                            ui.label(
                                                RichText::new(&self.items[*index].name)
                                                    .strong()
                                                    .size(13.0),
                                            );
                                            ui.label(
                                                RichText::new(&self.items[*index].detail)
                                                    .size(10.0)
                                                    .color(MUTED),
                                            );
                                        }
                                    });
                            },
                        );
                    }
                });
            });
    }
}

fn fuzzy_score(query: &str, text: &str) -> Option<i32> {
    if query.is_empty() {
        return Some(0);
    }
    let text = text.to_lowercase();
    let mut score = 0;
    let mut cursor = 0;
    let mut previous = None;
    for wanted in query.chars() {
        let found = text[cursor..]
            .char_indices()
            .find(|(_, ch)| *ch == wanted)?;
        let at = cursor + found.0;
        score += if previous == Some(at) { 12 } else { 2 };
        if at == 0
            || text
                .as_bytes()
                .get(at.wrapping_sub(1))
                .is_some_and(|c| !c.is_ascii_alphanumeric())
        {
            score += 8;
        }
        previous = Some(at + wanted.len_utf8());
        cursor = at + wanted.len_utf8();
    }
    Some(score - text.len().min(i32::MAX as usize) as i32 / 20)
}

#[cfg(test)]
mod tests {
    use super::fuzzy_score;

    #[test]
    fn fuzzy_search_matches_subsequences_and_prefers_adjacent_letters() {
        assert!(fuzzy_score("nix", "nixOS").is_some());
        assert!(fuzzy_score("nxs", "nixOS").is_some());
        assert!(fuzzy_score("xyz", "nixOS").is_none());
        assert!(
            fuzzy_score("nix", "nixOS").unwrap() > fuzzy_score("nix", "network index x").unwrap()
        );
    }

    #[test]
    fn empty_query_matches_everything() {
        assert_eq!(fuzzy_score("", "anything"), Some(0));
    }
}

fn placeholder(ui: &egui::Ui, rect: egui::Rect, text: &str) {
    ui.painter()
        .rect_filled(rect, 7.0, Color32::from_rgb(20, 23, 29));
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        text,
        FontId::proportional(11.0),
        MUTED,
    );
}

fn paint_layout(ui: &egui::Ui, layout: &crate::projects::Layout, rect: egui::Rect, depth: usize) {
    let painter = ui.painter();
    if depth > 12 {
        placeholder(ui, rect, "…");
        return;
    }
    match layout {
        crate::projects::Layout::Leaf(name) => {
            painter.rect_filled(rect, 6.0, Color32::from_rgb(41, 58, 79));
            painter.rect_stroke(
                rect,
                6.0,
                Stroke::new(1.0, Color32::from_rgb(82, 119, 160)),
                egui::StrokeKind::Inside,
            );
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                name,
                FontId::proportional(11.0),
                Color32::from_rgb(218, 231, 248),
            );
        }
        crate::projects::Layout::Split {
            axis,
            ratio,
            first,
            second,
        } => {
            let ratio = ratio.clamp(0.12, 0.88);
            let gap = 5.0;
            let (a, b) = if axis == "x" {
                let cut = rect.left() + (rect.width() - gap) * ratio;
                (
                    egui::Rect::from_min_max(rect.min, egui::pos2(cut, rect.bottom())),
                    egui::Rect::from_min_max(egui::pos2(cut + gap, rect.top()), rect.max),
                )
            } else {
                let cut = rect.top() + (rect.height() - gap) * ratio;
                (
                    egui::Rect::from_min_max(rect.min, egui::pos2(rect.right(), cut)),
                    egui::Rect::from_min_max(egui::pos2(rect.left(), cut + gap), rect.max),
                )
            };
            paint_layout(ui, first, a, depth + 1);
            paint_layout(ui, second, b, depth + 1);
        }
    }
}
