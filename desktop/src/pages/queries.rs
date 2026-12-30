//! Sorgu kaydı bölümü.

use crate::theme::{ACCENT, STONE_SOFT, TROUBLE};
use crate::widgets;
use crate::worker::{Command, Worker};
use eframe::egui::{Align, Button, Layout, RichText, ScrollArea, TextEdit, Ui};
use gedik::cli::log_line;
use gedik::clock::local_time;
use gedik::filter::{QueryEntry, Verdict};
use gedik::store::SiteGroup;

/// Bir satırın yüksekliği.
const ROW: f32 = 28.0;

/// Bölümün süzme ayarları.
#[derive(Default)]
pub struct Queries {
    /// Aranan metin.
    search: String,
    /// Yalnızca engellenenlerin gösterilip gösterilmediği.
    only_blocked: bool,
}

impl Queries {
    /// Bölümü çizer.
    pub fn show(&mut self, ui: &mut Ui, worker: &Worker) {
        let state = worker.state();
        let is_on = state.settings.record_queries;
        widgets::title(
            ui,
            "Sorgu kaydı",
            "Bir servis çalışmıyorsa kaydı aç, servisi yeniden dene ve engellenen adrese izin ver.",
        );
        widgets::card(ui, "", |ui| {
            let detail = "Son 1000 sorgu yalnızca bellekte durur, kapatınca silinir";
            let name = "Sorguları kaydet";
            if let Some(on) = widgets::row(ui, name, detail, |ui| widgets::switch(ui, name, is_on))
            {
                worker.send(Command::Record(on));
            }
        });
        if !is_on {
            return;
        }
        ui.add_space(6.0);
        let wanted = self.search.trim().to_lowercase();
        let shown: Vec<&QueryEntry> = state
            .queries
            .iter()
            .filter(|entry| !self.only_blocked || entry.verdict.is_blocked())
            .filter(|entry| entry.name.contains(&wanted))
            .collect();
        ui.horizontal(|ui| {
            let search = TextEdit::singleline(&mut self.search)
                .hint_text("Adres ara")
                .margin(eframe::egui::Margin::symmetric(10, 8))
                .desired_width(200.0);
            ui.add(search);
            if let Some(on) = widgets::switch(ui, "Yalnızca engellenenler", self.only_blocked) {
                self.only_blocked = on;
            }
            ui.label("Yalnızca engellenenler");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.add_enabled(!shown.is_empty(), Button::new("Kopyala")).clicked() {
                    let lines: Vec<_> = shown.iter().rev().map(|entry| log_line(entry)).collect();
                    ui.ctx().copy_text(lines.join("\n"));
                }
            });
        });
        if shown.is_empty() {
            ui.add_space(20.0);
            let is_running = state.status.is_some();
            let text = if is_running { "Gösterilecek sorgu yok" } else { "Gedik kapalı" };
            ui.vertical_centered(|ui| ui.label(RichText::new(text).color(STONE_SOFT)));
            return;
        }
        ui.spacing_mut().item_spacing.y = 0.0;
        ScrollArea::vertical().auto_shrink(false).show_rows(ui, ROW, shown.len(), |ui, range| {
            for entry in &shown[range] {
                line(ui, worker, entry);
            }
        });
    }
}

/// Tek bir sorguyu tarih, karar, ad ve yapılabilecek işle gösterir.
fn line(ui: &mut Ui, worker: &Worker, entry: &QueryEntry) {
    let (word, color) = match entry.verdict {
        Verdict::Passed => ("geçti", STONE_SOFT),
        Verdict::Allowed => ("izinli", ACCENT),
        Verdict::BlockedByList | Verdict::BlockedByUser => ("engellendi", TROUBLE),
    };
    ui.allocate_ui_with_layout(
        eframe::egui::vec2(ui.available_width(), ROW),
        Layout::left_to_right(Align::Center),
        |ui| {
            let time = RichText::new(local_time(entry.time)).monospace().color(STONE_SOFT);
            ui.label(time);
            ui.add_space(8.0);
            ui.add_sized(
                [84.0, ROW],
                eframe::egui::Label::new(RichText::new(word).monospace().color(color)),
            )
            .on_hover_text(entry.verdict.text());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let (text, group) = if entry.verdict.is_blocked() {
                    ("İzin ver", SiteGroup::Allowed)
                } else {
                    ("Engelle", SiteGroup::Blocked)
                };
                ui.spacing_mut().button_padding = eframe::egui::vec2(10.0, 2.0);
                ui.spacing_mut().interact_size.y = 22.0;
                if ui
                    .add(Button::new(RichText::new(text).small()).frame_when_inactive(false))
                    .clicked()
                {
                    worker.send(Command::AddSite(group, entry.name.clone()));
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.add(
                        eframe::egui::Label::new(RichText::new(&entry.name).monospace()).truncate(),
                    );
                });
            });
        },
    );
}
