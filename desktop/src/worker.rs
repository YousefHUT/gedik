//! Gedik'le arka planda konuşan parça; pencere hiçbir işi beklemez.

use eframe::egui::Context;
use gedik::app::App;
use gedik::control::Reply;
use gedik::domain::{DnsAddress, DnsServer, ServerReport, ServiceState, StatusReport};
use gedik::filter::{FilterReport, QueryEntry};
use gedik::store::{Settings, SiteGroup};
use gedik::tray::icon::Look;
use std::io;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};
use tokio::runtime::Builder;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::time::timeout;

/// Durumun yenilenme aralığı.
const REFRESH: Duration = Duration::from_secs(2);
/// Bildirimin ekranda kaldığı süre.
const NOTICE_TIME: Duration = Duration::from_secs(5);

/// Pencereden istenebilen işler.
pub enum Command {
    /// Gedik'i aç veya kapat.
    Toggle,
    /// Siteye bağlanmayı dene; ad boşsa şifreli DNS'i dene.
    Test(String),
    /// Adres engellemeyi aç veya kapat.
    Block(bool),
    /// Engelleme listelerini güncelle.
    UpdateLists,
    /// Listelerin yenilenme aralığını saat olarak değiştir.
    UpdateEvery(u32),
    /// Liste adresi ekle.
    AddList(String),
    /// Liste adresini sil.
    RemoveList(String),
    /// Siteyi verilen listeye ekle.
    AddSite(SiteGroup, String),
    /// Siteyi verilen listeden çıkar.
    RemoveSite(SiteGroup, String),
    /// Sorgu kaydını aç veya kapat.
    Record(bool),
    /// DNS sunucusunu aç veya kapat.
    SetDns(DnsServer, bool),
    /// DNS sunucusunu verilen sıraya taşı.
    MoveDns(DnsServer, usize),
    /// Kullanıcının DNS sunucusunu ekle.
    AddDns(String),
    /// Kullanıcının DNS sunucusunu sil.
    RemoveDns(DnsServer),
    /// Oturumla birlikte açılmayı aç veya kapat.
    StartWithSession(bool),
}

/// Pencerenin gösterdiği bütün bilgiler.
#[derive(Default)]
pub struct State {
    /// Servisin durumu; kapalıysa `None`.
    pub status: Option<StatusReport>,
    /// Kullanıcının ayarları.
    pub settings: Settings,
    /// Adres engellemenin durumu; servis kapalıysa `None`.
    pub filter: Option<FilterReport>,
    /// Kayıttaki sorular, yeniden eskiye.
    pub queries: Vec<QueryEntry>,
    /// Engelleme listelerinin adresleri.
    pub lists: Vec<String>,
    /// Engellenmeyen adresler.
    pub allowed: Vec<String>,
    /// Kullanıcının engellediği adresler.
    pub blocked: Vec<String>,
    /// Gedik'in dokunmadığı siteler.
    pub excluded: Vec<String>,
    /// Oturumla birlikte açılıp açılmadığı.
    pub starts_with_session: bool,
}

impl State {
    /// Duruma uygun simge görünümü.
    pub fn look(&self) -> Look {
        match self.status.map(|status| status.state) {
            None => Look::Closed,
            Some(ServiceState::Offline) => Look::Trouble,
            Some(ServiceState::Working | ServiceState::Checking) => Look::Open,
        }
    }

    /// Bilgileri servisten ve ayar dosyalarından okur.
    async fn read(app: &App) -> io::Result<Self> {
        let names = |group| -> io::Result<Vec<String>> {
            Ok(app.sites(group)?.iter().map(ToString::to_string).collect())
        };
        let settings = app.settings()?;
        let queries = if settings.record_queries { app.queries().await? } else { None };
        Ok(Self {
            status: app.status().await?,
            filter: app.filter_report().await?,
            queries: queries.unwrap_or_default(),
            lists: app.folder().lists()?.iter().map(ToString::to_string).collect(),
            allowed: names(SiteGroup::Allowed)?,
            blocked: names(SiteGroup::Blocked)?,
            excluded: names(SiteGroup::Excluded)?,
            starts_with_session: app.starts_with_session(),
            settings,
        })
    }
}

/// Kısa süre gösterilen bildirim.
pub struct Notice {
    /// Metni.
    pub text: String,
    /// Bir sorunu anlatıp anlatmadığı.
    pub is_problem: bool,
    /// Kaybolacağı an.
    until: Instant,
}

/// Arka plandan pencereye gelen haber.
enum News {
    /// Bilgilerin yeni hâli.
    State(Box<State>),
    /// Süren işin adı; iş bitince `None`.
    Busy(Option<&'static str>),
    /// Bağlantı denemesinin sonucu.
    Tested(String),
    /// Bildirim metni ve sorun olup olmadığı.
    Notice(String, bool),
}

/// Pencerenin arka planla bağlantısı.
pub struct Worker {
    /// İşlerin gönderildiği kanal.
    commands: UnboundedSender<Command>,
    /// Haberlerin geldiği kanal.
    news: Receiver<News>,
    /// Son bilinen bilgiler.
    state: State,
    /// Süren işin adı.
    busy: Option<&'static str>,
    /// Son bağlantı denemesinin sonucu.
    tested: Option<String>,
    /// Gösterilen bildirim.
    notice: Option<Notice>,
}

impl Worker {
    /// Arka plan iş parçacığını başlatır.
    pub fn start(app: App, context: Context) -> io::Result<Self> {
        let (commands, receiver) = unbounded_channel();
        let (sender, news) = channel();
        let runtime = Builder::new_current_thread().enable_all().build()?;
        std::thread::spawn(move || {
            runtime.block_on(run(app, receiver, &Reporter { sender, context }));
        });
        let state = State::default();
        Ok(Self { commands, news, state, busy: None, tested: None, notice: None })
    }

    /// Bir işin yapılmasını ister.
    pub fn send(&self, command: Command) {
        let _ = self.commands.send(command);
    }

    /// Son bilinen bilgiler.
    pub fn state(&self) -> &State {
        &self.state
    }

    /// Süren işin adı.
    pub fn busy(&self) -> Option<&'static str> {
        self.busy
    }

    /// Son bağlantı denemesinin sonucu.
    pub fn tested(&self) -> Option<&str> {
        self.tested.as_deref()
    }

    /// Süresi dolmamış bildirim.
    pub fn notice(&self) -> Option<&Notice> {
        self.notice.as_ref().filter(|notice| Instant::now() < notice.until)
    }

    /// Biriken haberleri işler.
    pub fn receive(&mut self) {
        while let Ok(news) = self.news.try_recv() {
            match news {
                News::State(state) => self.state = *state,
                News::Busy(busy) => self.busy = busy,
                News::Tested(text) => self.tested = Some(text),
                News::Notice(text, is_problem) => {
                    let until = Instant::now() + NOTICE_TIME;
                    self.notice = Some(Notice { text, is_problem, until });
                }
            }
        }
    }
}

/// Haberleri pencereye ileten ve yeniden çizdiren parça.
struct Reporter {
    /// Haber kanalı.
    sender: Sender<News>,
    /// Pencerenin çizim ortamı.
    context: Context,
}

impl Reporter {
    /// Haberi gönderir.
    fn tell(&self, news: News) {
        if matches!(news, News::Notice(..)) {
            // Süre dolunca bildirimin silinmesi için bir kez daha çizilir.
            self.context.request_repaint_after(NOTICE_TIME + Duration::from_millis(50));
        }
        let _ = self.sender.send(news);
        self.context.request_repaint();
    }
}

/// Pencere kapanana kadar işleri yapar ve bilgileri yeniler.
async fn run(app: App, mut commands: UnboundedReceiver<Command>, reporter: &Reporter) {
    loop {
        match State::read(&app).await {
            Ok(state) => reporter.tell(News::State(Box::new(state))),
            Err(error) => reporter.tell(News::Notice(error.to_string(), true)),
        }
        let command = match timeout(REFRESH, commands.recv()).await {
            Err(_) => continue,
            Ok(None) => return,
            Ok(Some(command)) => command,
        };
        reporter.tell(News::Busy(Some(command.busy_text())));
        let result = perform(&app, command, reporter).await;
        reporter.tell(News::Busy(None));
        match result {
            Ok(Some(text)) => reporter.tell(News::Notice(text, false)),
            Ok(None) => {}
            Err(error) => reporter.tell(News::Notice(error.to_string(), true)),
        }
    }
}

impl Command {
    /// İş sürerken gösterilen yazı.
    fn busy_text(&self) -> &'static str {
        match self {
            Self::Test(_) => "Deneniyor…",
            Self::UpdateLists => "Listeler güncelleniyor…",
            _ => "Uygulanıyor…",
        }
    }
}

/// Tek bir işi yapar; kullanıcıya söylenecek bir şey varsa metnini döner.
async fn perform(app: &App, command: Command, reporter: &Reporter) -> io::Result<Option<String>> {
    let already = |added: bool| (!added).then(|| "Zaten listede".to_owned());
    match command {
        Command::Toggle => {
            let is_on = app.status().await?.is_some();
            if is_on { app.turn_off().await } else { app.turn_on().await }?;
        }
        Command::Test(site) => {
            let text = if site.trim().is_empty() {
                describe(app.refresh().await?)
            } else {
                match app.test_site(&site).await? {
                    Some(result) => format!("{}: {}", site.trim(), result.text()),
                    None => describe(None),
                }
            };
            reporter.tell(News::Tested(text));
        }
        Command::Block(on) => drop(app.change_settings(|settings| settings.filter = on).await?),
        Command::UpdateLists => {
            let report = app.update_lists().await?;
            if let Some(problem) = report.and_then(|report| report.problem) {
                return Err(io::Error::other(problem));
            }
            return Ok(Some("Listeler güncel".to_owned()));
        }
        Command::UpdateEvery(hours) => {
            app.change_settings(|settings| settings.update_hours = hours).await?;
        }
        Command::AddList(url) => return app.add_list(&url).await.map(already),
        Command::RemoveList(url) => drop(app.remove_list(&url).await?),
        Command::AddSite(group, site) => return app.add_site(group, &site).await.map(already),
        Command::RemoveSite(group, site) => drop(app.remove_site(group, &site).await?),
        Command::Record(on) => {
            app.change_settings(|settings| settings.record_queries = on).await?;
        }
        Command::SetDns(server, on) => drop(app.edit_dns(|dns| dns.set_on(&server, on)).await?),
        Command::MoveDns(server, position) => {
            app.edit_dns(|dns| {
                dns.move_to(&server, position);
                Ok(())
            })
            .await?;
        }
        Command::AddDns(text) => {
            let address: DnsAddress = text.parse().map_err(io::Error::other)?;
            let mut added = false;
            app.edit_dns(|dns| {
                added = dns.add(address);
                Ok(())
            })
            .await?;
            return Ok(already(added));
        }
        Command::RemoveDns(server) => drop(app.edit_dns(|dns| dns.remove(&server)).await?),
        Command::StartWithSession(on) => app.set_starts_with_session(on)?,
    }
    Ok(None)
}

/// Şifreli DNS denemesinin sonucunu, sorunlu sunucularla birlikte anlatır.
fn describe(reply: Option<Reply>) -> String {
    let Some(reply) = reply else {
        return "Önce Gedik'i aç".to_owned();
    };
    let line = |server: &ServerReport| {
        format!("\n{}: {}", server.address, server.problem.as_deref().unwrap_or("çalışıyor"))
    };
    let head = match reply.status.state {
        ServiceState::Working => "Şifreli DNS çalışıyor".to_owned(),
        _ => reply.status.text(),
    };
    head + &reply.servers.iter().map(line).collect::<String>()
}
