//! Gedik'in ayarlar penceresi.
//!
//! Servisten ve tepsiden ayrı bir programdır; yalnızca açıkken bellek kullanır.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod pages;
mod theme;
mod widgets;
mod worker;

use eframe::egui::{self, CentralPanel, IconData, Panel, ScrollArea, Vec2, ViewportBuilder};
use gedik::app::App;
use gedik::tray::icon::{self, Look};
use pages::{Page, Pages};
use worker::Worker;

/// Pencerenin ilk boyutu.
const WINDOW_SIZE: Vec2 = Vec2::new(880.0, 640.0);
/// Pencerenin küçültülebileceği en az boyut.
const MIN_SIZE: Vec2 = Vec2::new(640.0, 420.0);
/// Simgenin piksel boyu.
const ICON_SIZE: u8 = 128;
/// Bölüm listesinin genişliği.
const SIDEBAR: f32 = 208.0;
/// Bölüm içeriğinin en çok genişliği; uzun satırlar okunmayı zorlaştırır.
const CONTENT: f32 = 680.0;

/// Pencereyi açar.
fn main() -> eframe::Result {
    let size = u32::from(ICON_SIZE);
    let icon =
        IconData { rgba: icon::render(Look::Open, ICON_SIZE).concat(), width: size, height: size };
    let viewport = ViewportBuilder::default()
        .with_title("Gedik Ayarları")
        .with_app_id("gedik")
        .with_inner_size(WINDOW_SIZE)
        .with_min_inner_size(MIN_SIZE)
        .with_icon(icon);
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    eframe::run_native(
        "gedik-settings",
        options,
        Box::new(|creation| {
            theme::apply(&creation.egui_ctx);
            Ok(Box::new(Window::new(Worker::start(App::installed(), creation.egui_ctx.clone())?)))
        }),
    )
}

/// Açık pencere.
struct Window {
    /// Gedik'le konuşan parça.
    worker: Worker,
    /// Gösterilen bölüm.
    page: Page,
    /// Bölümlerin yazılmakta olan metinleri.
    pages: Pages,
}

impl Window {
    /// Pencereyi ilk bölümde açar; komut satırında bölüm adı varsa onunla başlar.
    fn new(worker: Worker) -> Self {
        let wanted = std::env::args().nth(1).unwrap_or_default();
        let page = Page::ALL.into_iter().find(|page| page.id() == wanted).unwrap_or(Page::Home);
        Self { worker, page, pages: Pages::default() }
    }
}

impl eframe::App for Window {
    /// Pencereyi çizer; yalnızca bir şey değişince veya kullanıcı dokununca çağrılır.
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        self.draw(ui);
    }
}

impl Window {
    /// Bölüm listesini, seçili bölümü ve bildirimi çizer.
    fn draw(&mut self, ui: &mut egui::Ui) {
        self.worker.receive();
        Panel::left("bolumler").resizable(false).exact_size(SIDEBAR).frame(theme::sidebar()).show(
            ui,
            |ui| {
                widgets::brand(ui, self.worker.state().look());
                for page in Page::ALL {
                    if widgets::nav_item(ui, page.title(), self.page == page).clicked() {
                        self.page = page;
                    }
                }
            },
        );
        CentralPanel::default().frame(theme::content()).show(ui, |ui| {
            // Kayıt kendi listesini kaydırır, diğer bölümler bütünüyle kayar.
            if self.page == Page::Queries {
                self.pages.show(self.page, ui, &mut self.worker);
            } else {
                ScrollArea::vertical().id_salt(self.page.id()).show(ui, |ui| {
                    ui.set_max_width(CONTENT.min(ui.available_width()));
                    self.pages.show(self.page, ui, &mut self.worker);
                });
            }
        });
        widgets::notice(ui.ctx(), self.worker.notice());
    }
}

/// Pencerenin, ekran açmadan yapılan testleri.
#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Role;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use gedik::store::{Settings, SettingsFolder, SiteGroup};
    use std::time::{Duration, Instant};

    /// Geçici ayarlarla açılmış pencere.
    struct Lab {
        /// Ayar dosyaları.
        folder: SettingsFolder,
        /// Pencere.
        harness: Harness<'static>,
        /// Klasör; test bitince silinir.
        _dir: tempfile::TempDir,
    }

    impl Lab {
        /// Pencereyi verilen bölümde açar.
        fn open(page: Page) -> Self {
            let dir = tempfile::tempdir().unwrap();
            let app = App::in_folder(dir.path());
            let mut window = None;
            let harness = Harness::builder().with_size(WINDOW_SIZE).build_ui(move |ui| {
                let window = window.get_or_insert_with(|| {
                    theme::apply(ui.ctx());
                    let worker = Worker::start(app.clone(), ui.ctx().clone()).unwrap();
                    Window { worker, page, pages: Pages::default() }
                });
                window.draw(ui);
            });
            Self { folder: SettingsFolder::new(dir.path().into()), harness, _dir: dir }
        }

        /// Ayarlar beklenen hâle gelene kadar pencereyi çalıştırır.
        fn wait(&mut self, what: &str, is_done: impl Fn(&SettingsFolder, &Settings) -> bool) {
            let start = Instant::now();
            while !is_done(&self.folder, &self.folder.load().unwrap_or_default()) {
                assert!(start.elapsed() < Duration::from_secs(5), "{what}");
                std::thread::sleep(Duration::from_millis(10));
                self.harness.step();
            }
            // Pencere yeni ayarı da göstersin.
            std::thread::sleep(Duration::from_millis(50));
            self.harness.step();
            self.harness.step();
        }

        /// Adı verilen kumandaya basar.
        fn press(&mut self, role: Role, name: &str) {
            self.harness.get_by_role_and_label(role, name).click();
            self.harness.step();
        }
    }

    /// Anahtarlar ve ekleme alanı ayar dosyalarını değiştirmeli.
    #[test]
    fn blocking_page_changes_settings() {
        let mut lab = Lab::open(Page::Blocking);
        lab.press(Role::Switch, "Adresleri engelle");
        lab.wait("engelleme açılmadı", |_, settings| settings.filter);
        lab.press(Role::Switch, "Adresleri engelle");
        lab.wait("engelleme kapanmadı", |_, settings| !settings.filter);
    }

    /// Sunucu kapatılabilmeli; tutamak seçiliyken ok tuşu sırayı değiştirmeli.
    #[test]
    fn dns_page_edits_the_list() {
        let mut lab = Lab::open(Page::Dns);
        lab.press(Role::Switch, "Google");
        lab.wait("sunucu kapanmadı", |_, settings| !settings.dns.entries()[1].on);
        lab.harness.get_by_label("Quad9: sırasını değiştir").focus();
        lab.harness.step();
        lab.harness.key_press(egui::Key::ArrowUp);
        lab.harness.step();
        lab.wait("sıra değişmedi", |_, settings| {
            settings.dns.entries()[1].server.to_string() == "quad9"
        });
    }

    /// Bütün bölümler hatasız çizilmeli ve listeden açılabilmeli.
    #[test]
    fn every_page_opens() {
        let mut lab = Lab::open(Page::Home);
        for page in Page::ALL {
            lab.press(Role::Button, page.title());
            lab.harness.step();
        }
        assert!(lab.folder.sites(SiteGroup::Excluded).unwrap().is_empty());
    }
}
