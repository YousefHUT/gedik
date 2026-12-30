//! Adres engelleme bölümü.

use crate::widgets::{self, ListEdit};
use crate::worker::{Command, Worker};
use eframe::egui::{Button, ComboBox, Role, Ui, WidgetInfo};
use gedik::store::{INTERVALS, SiteGroup};

/// Bölümün yazılmakta olan metinleri.
#[derive(Default)]
pub struct Blocking {
    /// Eklenecek liste adresi.
    list: String,
    /// İzin verilecek adres.
    allowed: String,
    /// Engellenecek adres.
    blocked: String,
}

impl Blocking {
    /// Bölümü çizer.
    pub fn show(&mut self, ui: &mut Ui, worker: &Worker) {
        let state = worker.state();
        let settings = &state.settings;
        widgets::title(
            ui,
            "Adres engelleme",
            "Listelerdeki adresler bu bilgisayardaki hiçbir uygulamada açılmaz.",
        );
        widgets::card(ui, "", |ui| {
            let status = match &state.filter {
                _ if !settings.filter => "Kapalı".to_owned(),
                Some(report) if report.is_on => report.text(),
                _ => "Gedik açılınca çalışacak".to_owned(),
            };
            let name = "Adresleri engelle";
            let changed =
                widgets::row(ui, name, &status, |ui| widgets::switch(ui, name, settings.filter));
            if let Some(on) = changed {
                worker.send(Command::Block(on));
            }
            widgets::divider(ui);
            widgets::row(ui, "Güncelleme aralığı", "Listeler bu sıklıkla yenilenir", |ui| {
                let hours = settings.update_hours;
                let label = INTERVALS.iter().find(|(value, _)| *value == hours).map_or_else(
                    || format!("{hours} saatte bir"),
                    |(_, label)| (*label).to_owned(),
                );
                let combo = ComboBox::from_id_salt("aralik")
                    .selected_text(label)
                    .width(150.0)
                    .show_ui(ui, |ui| {
                        for (value, label) in INTERVALS {
                            if ui.selectable_label(value == hours, label).clicked() {
                                worker.send(Command::UpdateEvery(value));
                            }
                        }
                    });
                combo.response.widget_info(|| {
                    WidgetInfo::labeled(Role::ComboBox, true, "Güncelleme aralığı")
                });
            });
            widgets::divider(ui);
            let detail = worker.busy().unwrap_or("Beklemeden denetler, değişen listeyi indirir");
            let can_update = settings.filter && state.status.is_some() && worker.busy().is_none();
            if widgets::row(ui, "Listeleri güncelle", detail, |ui| {
                ui.add_enabled(can_update, Button::new("Şimdi güncelle")).clicked()
            }) {
                worker.send(Command::UpdateLists);
            }
        });
        widgets::card(ui, "İNDİRİLEN LİSTELER", |ui| {
            let empty = "Liste yok; yalnızca aşağıda engellediğin adresler geçerli.";
            let hint = "https://… ile başlayan liste adresi";
            match widgets::editable_list(ui, &state.lists, empty, &mut self.list, hint) {
                Some(ListEdit::Add(url)) => worker.send(Command::AddList(url)),
                Some(ListEdit::Remove(url)) => worker.send(Command::RemoveList(url)),
                None => {}
            }
        });
        sites(ui, worker, SiteGroup::Allowed, &mut self.allowed);
        sites(ui, worker, SiteGroup::Blocked, &mut self.blocked);
    }
}

/// Bir site listesini kendi grubunda gösterir ve değişikliği uygular.
pub fn sites(ui: &mut Ui, worker: &Worker, group: SiteGroup, text: &mut String) {
    let state = worker.state();
    let (name, items, empty) = match group {
        SiteGroup::Allowed => {
            ("İZİN VERİLENLER", &state.allowed, "Buradaki adresler listede olsa da engellenmez.")
        }
        SiteGroup::Blocked => {
            ("ENGELLENENLER", &state.blocked, "Buradaki adresler listede olmasa da engellenir.")
        }
        SiteGroup::Excluded => {
            ("DOKUNULMAYAN SİTELER", &state.excluded, "Gedik buradaki sitelere hiç karışmaz.")
        }
    };
    widgets::card(ui, name, |ui| {
        match widgets::editable_list(ui, items, empty, text, "example.com") {
            Some(ListEdit::Add(site)) => worker.send(Command::AddSite(group, site)),
            Some(ListEdit::Remove(site)) => worker.send(Command::RemoveSite(group, site)),
            None => {}
        }
    });
}
