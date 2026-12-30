//! Genel ayarlar bölümü.

use super::blocking::sites;
use crate::theme::STONE_SOFT;
use crate::widgets;
use crate::worker::{Command, Worker};
use eframe::egui::{RichText, Ui};
use gedik::store::SiteGroup;

/// Bölümün yazılmakta olan metinleri.
#[derive(Default)]
pub struct General {
    /// Dokunulmayacak site.
    excluded: String,
}

impl General {
    /// Bölümü çizer.
    pub fn show(&mut self, ui: &mut Ui, worker: &Worker) {
        widgets::title(ui, "Genel", "Açılış ve Gedik'in karışmayacağı siteler.");
        widgets::card(ui, "", |ui| {
            let (name, is_on) = ("Oturum açılınca başlat", worker.state().starts_with_session);
            let detail = "Bilgisayarı açtığında Gedik de açılır";
            if let Some(on) = widgets::row(ui, name, detail, |ui| widgets::switch(ui, name, is_on))
            {
                worker.send(Command::StartWithSession(on));
            }
        });
        sites(ui, worker, SiteGroup::Excluded, &mut self.excluded);
        ui.add_space(16.0);
        let version = format!("Gedik {} · github.com/YousefHUT/gedik", env!("CARGO_PKG_VERSION"));
        ui.label(RichText::new(version).small().color(STONE_SOFT));
    }
}
