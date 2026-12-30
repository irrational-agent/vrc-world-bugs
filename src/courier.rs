//! Carries the reports to the server that collects them for the author of the world, and brings back which bugs are
//! fixed and what the author has answered.
//!
//! Nothing is sent until the person has agreed to it and the program has a key. A report goes only if its world collects
//! reports on that server and it has a comment.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant, SystemTime};

use anyhow::Result;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

use crate::language::{say, tr};
use crate::store::{Report, Status, Store};

pub const SERVER: &str = "https://bugs.irrational-agent.dev";
/// The version of the text to which the person agrees. The server knows it too.
const AGREEMENT: u32 = 3;
/// Grows when the program starts to understand something new in the news from the server.
const KNOWS: u32 = 2;
/// How often to ask what the author has fixed or answered.
const ASK_EVERY: Duration = Duration::from_secs(300);
const LOOK_EVERY: Duration = Duration::from_secs(5);
const FIRST_RETRY: Duration = Duration::from_secs(30);
const LAST_RETRY: Duration = Duration::from_secs(900);

/// Kept in a file of its own, because it lets in to the server.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Access {
    pub key: Option<String>,
}

/// What the server already has.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Sync {
    /// The last change on the server that is known here.
    revision: u64,
    /// How much the program that wrote this could understand. Older ones passed over the answers and the issues, so
    /// everything is asked for once more after them.
    knows: u32,
    reports: BTreeMap<String, Sent>,
    /// Deleted here, but not there yet.
    deleted: BTreeSet<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Sent {
    content: String,
    /// The status on which both sides agreed last. It shows who has changed it since.
    status: Status,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub enum State {
    /// The person has not agreed to send reports.
    #[default]
    NoKey,
    /// There was no talk with the server yet.
    Connecting,
    Fine,
    Offline,
    Refused(Refusal),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    UnknownKey,
    /// Only those who got a key from the author may send.
    Closed,
    TooMany,
    Full,
    /// The report is no longer on the server.
    Gone,
    Other,
}

impl Refusal {
    fn new(reason: &str) -> Self {
        match reason {
            "unknown_key" | "no_key" => Self::UnknownKey,
            "closed" => Self::Closed,
            "too_many" => Self::TooMany,
            "full" => Self::Full,
            "unknown_report" => Self::Gone,
            _ => Self::Other,
        }
    }

    pub fn text(self) -> &'static str {
        match self {
            Self::UnknownKey => tr("Сервер не приймає цей ключ.", "The server does not accept this key."),
            Self::Closed => tr(
                "Автор світу поки приймає звіти лише від тих, кому дав ключ. Звіт можна вивантажити у файл і передати самому.",
                "For now the author of the world takes reports only from people who got a key. You can export a report into a file and hand it over yourself.",
            ),
            Self::TooMany => tr(
                "На сьогодні надіслано забагато. Решту програма надішле пізніше.",
                "Too much has been sent today. The program will send the rest later.",
            ),
            Self::Full => tr(
                "На сервері закінчилося місце. Програма спробує ще раз пізніше.",
                "The server has run out of space. The program will try again later.",
            ),
            Self::Gone | Self::Other => tr("Сервер не прийняв звіт.", "The server did not accept the report."),
        }
    }
}

/// Where one report is on its way to the author.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delivery {
    /// Nothing to say: sending is off, or the world does not collect reports on the server.
    Aside,
    NeedsComment,
    Waiting,
    Sent,
    Refused,
}

/// A world that collects reports on the server.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Place {
    pub id: String,
    pub name: String,
}

#[derive(Default)]
struct Inner {
    access: Access,
    sending: bool,
    sync: Sync,
    state: State,
    worlds: Vec<Place>,
    /// Have changed since they were sent.
    waiting: BTreeSet<String>,
    /// What the server has turned down goes again only after a change.
    refused: HashMap<String, String>,
    /// Somebody wants a round now.
    called: bool,
}

impl Inner {
    fn collects(&self, id: &str) -> bool {
        self.worlds.iter().any(|world| world.id == id)
    }
}

pub struct Courier {
    store: Arc<Store>,
    home: PathBuf,
    server: String,
    /// How long a report rests after the last change before it goes.
    quiet: Duration,
    agent: ureq::Agent,
    inner: Mutex<Inner>,
    bell: Condvar,
    /// Shows a message, or just repaints the window.
    tell: Box<dyn Fn(Option<String>) + Send + std::marker::Sync>,
}

enum Trouble {
    Offline,
    Refused(Refusal),
}

impl From<ureq::Error> for Trouble {
    fn from(_: ureq::Error) -> Self {
        Self::Offline
    }
}

type Answer<T> = std::result::Result<T, Trouble>;

#[derive(Deserialize)]
struct Failure {
    error: String,
}

#[derive(Deserialize)]
struct Me {
    worlds: Vec<Place>,
}

#[derive(Deserialize)]
struct NewKey {
    key: String,
}

#[derive(Deserialize)]
struct Missing {
    missing: Vec<String>,
}

#[derive(Deserialize)]
struct News {
    reports: Vec<Item>,
    revision: u64,
    more: bool,
}

#[derive(Deserialize)]
struct Item {
    report: Head,
    status: Status,
    answer: Option<Words>,
    #[serde(default)]
    issue: Option<String>,
}

#[derive(Deserialize)]
struct Head {
    id: String,
}

#[derive(Deserialize)]
struct Words {
    text: String,
}

#[derive(Deserialize)]
struct Nothing {}

impl Courier {
    pub fn new(
        store: Arc<Store>,
        home: &Path,
        server: String,
        quiet: Duration,
        sending: bool,
        tell: impl Fn(Option<String>) + Send + std::marker::Sync + 'static,
    ) -> Arc<Self> {
        let tls = TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build();
        let config = ureq::Agent::config_builder()
            .tls_config(tls)
            .http_status_as_error(false)
            .max_redirects(0)
            .user_agent(concat!("world-bugs/", env!("CARGO_PKG_VERSION")))
            .timeout_connect(Some(Duration::from_secs(15)))
            .timeout_global(Some(Duration::from_secs(180)))
            .build();
        let access: Access = read(&home.join("server.json"));
        let state = if access.key.is_some() { State::Connecting } else { State::NoKey };
        let mut sync: Sync = read(&home.join("sync.json"));
        if std::mem::replace(&mut sync.knows, KNOWS) < KNOWS {
            sync.revision = 0;
        }
        let inner = Inner { access, sending, sync, state, ..Default::default() };
        Arc::new(Self {
            store,
            home: home.to_owned(),
            server,
            quiet,
            agent: config.new_agent(),
            inner: Mutex::new(inner),
            bell: Condvar::new(),
            tell: Box::new(tell),
        })
    }

    pub fn state(&self) -> State {
        self.inner.lock().unwrap().state.clone()
    }

    pub fn has_key(&self) -> bool {
        self.inner.lock().unwrap().access.key.is_some()
    }

    /// How many reports are on their way.
    pub fn waiting(&self) -> usize {
        self.inner.lock().unwrap().waiting.len()
    }

    pub fn worlds(&self) -> Vec<Place> {
        self.inner.lock().unwrap().worlds.clone()
    }

    pub fn delivery(&self, report: &Report) -> Delivery {
        let inner = self.inner.lock().unwrap();
        let sent = inner.sync.reports.contains_key(&report.id);
        let collected = report.world.as_ref().is_some_and(|w| inner.collects(&w.id));
        if inner.access.key.is_none() || (!sent && (!inner.sending || !collected)) {
            Delivery::Aside
        } else if inner.refused.contains_key(&report.id) {
            Delivery::Refused
        } else if !sent && report.comment.trim().is_empty() {
            Delivery::NeedsComment
        } else if inner.sending && (!sent || inner.waiting.contains(&report.id)) {
            Delivery::Waiting
        } else {
            Delivery::Sent
        }
    }

    pub fn set_sending(&self, sending: bool) {
        self.call(|inner| inner.sending = sending);
    }

    /// The person has deleted the report, so it goes from the server too.
    pub fn deleted(&self, id: &str) {
        self.call(|inner| {
            if inner.sync.reports.remove(id).is_some() {
                inner.sync.deleted.insert(id.to_owned());
                self.save(&inner.sync);
            }
        });
    }

    fn call(&self, change: impl FnOnce(&mut Inner)) {
        let mut inner = self.inner.lock().unwrap();
        change(&mut inner);
        inner.called = true;
        self.bell.notify_all();
    }

    /// Asks the server for a key after the person has agreed to send reports.
    pub fn join(&self) -> std::result::Result<(), String> {
        let answer = self.ask::<NewKey>("POST", "/api/keys", None, Some(&serde_json::json!({ "agreed": AGREEMENT })));
        self.accept(answer.map(|a| a.key))
    }

    /// Takes a key that the author of the world has given.
    pub fn use_key(&self, key: &str) -> std::result::Result<(), String> {
        let key = key.trim().to_owned();
        let known = self.ask::<Me>("GET", "/api/me", Some(&key), None);
        self.accept(known.map(|_| key))
    }

    fn accept(&self, key: Answer<String>) -> std::result::Result<(), String> {
        let key = key.map_err(|trouble| match trouble {
            Trouble::Offline => offline().to_owned(),
            Trouble::Refused(refusal) => refusal.text().to_owned(),
        })?;
        let access = Access { key: Some(key) };
        write(&self.home.join("server.json"), &access).map_err(|e| format!("{e:#}"))?;
        self.call(|inner| {
            inner.access = access;
            inner.state = State::Connecting;
        });
        Ok(())
    }

    // ---- Rounds ----

    /// Works until the program ends.
    pub fn run(&self) {
        let mut asked: Option<Instant> = None;
        let mut retry: Option<(Instant, Duration)> = None;
        loop {
            let (key, called) = {
                let mut inner = self.inner.lock().unwrap();
                (inner.access.key.clone(), std::mem::take(&mut inner.called))
            };
            if let Some(key) = key {
                let rested = called || retry.is_none_or(|(at, _)| Instant::now() >= at);
                let due = asked.is_none_or(|at| at.elapsed() >= ASK_EVERY);
                if rested && (due || called || self.has_work()) {
                    let before = self.state();
                    let state = match self.round(&key, due) {
                        Ok(()) => {
                            retry = None;
                            if due {
                                asked = Some(Instant::now());
                            }
                            State::Fine
                        }
                        Err(trouble) => {
                            let pause = retry.map_or(FIRST_RETRY, |(_, pause)| (pause * 2).min(LAST_RETRY));
                            retry = Some((Instant::now() + pause, pause));
                            match trouble {
                                Trouble::Offline => State::Offline,
                                Trouble::Refused(refusal) => State::Refused(refusal),
                            }
                        }
                    };
                    let mut inner = self.inner.lock().unwrap();
                    // A key that was given meanwhile has not been tried yet.
                    if inner.access.key.as_ref() == Some(&key) {
                        inner.state = state.clone();
                    }
                    drop(inner);
                    if state != before {
                        (self.tell)(None);
                    }
                }
            }
            let inner = self.inner.lock().unwrap();
            drop(self.bell.wait_timeout_while(inner, LOOK_EVERY.min(self.quiet), |inner| !inner.called));
        }
    }

    fn has_work(&self) -> bool {
        let ready = !self.outgoing().is_empty();
        let inner = self.inner.lock().unwrap();
        ready || !inner.sync.deleted.is_empty()
    }

    /// Reports that may go now, with the mark of their content.
    fn outgoing(&self) -> Vec<(Report, String)> {
        let reports = self.store.all();
        let mut inner = self.inner.lock().unwrap();
        let before = inner.waiting.clone();
        inner.waiting.clear();
        let mut ready = Vec::new();
        for report in reports {
            let sent = inner.sync.reports.get(&report.id);
            let collected = report.world.as_ref().is_some_and(|w| inner.collects(&w.id));
            if !collected || (sent.is_none() && report.comment.trim().is_empty()) {
                continue;
            }
            let content = self.content(&report);
            let same = sent.is_some_and(|s| s.content == content);
            let agreed = sent.is_some_and(|s| s.status == report.status);
            // A report that is on the server keeps its status there even if new ones are not sent.
            if (same || !inner.sending) && (agreed || sent.is_none()) {
                continue;
            }
            if inner.refused.get(&report.id).is_some_and(|refused| *refused == content) {
                continue;
            }
            inner.refused.remove(&report.id);
            inner.waiting.insert(report.id.clone());
            let changed = self.store.changed_at(report.number).and_then(|at| at.elapsed().ok());
            if changed.is_none_or(|rest| rest >= self.quiet) {
                ready.push((report, content));
            }
        }
        let changed = inner.waiting != before;
        drop(inner);
        if changed {
            (self.tell)(None);
        }
        ready
    }

    /// Differs after any change that the person makes except that of the status, also when a picture was replaced by another
    /// with the same name.
    fn content(&self, report: &Report) -> String {
        let mut hash = Sha256::new();
        let own = Report { status: Status::Open, ..report.own() };
        hash.update(serde_json::to_vec(&own).unwrap_or_default());
        for path in self.pictures(report) {
            let about = path.metadata().ok();
            let written = about.as_ref().and_then(|m| m.modified().ok()).unwrap_or(SystemTime::UNIX_EPOCH);
            let written = written.duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_millis();
            hash.update(format!("{} {written};", about.map_or(0, |m| m.len())));
        }
        hex(&hash.finalize())
    }

    fn pictures(&self, report: &Report) -> impl Iterator<Item = PathBuf> {
        let folder = self.store.folder(report.number);
        report.pictures().map(move |image| folder.join(&image.file))
    }

    fn round(&self, key: &str, news: bool) -> Answer<()> {
        if news || self.inner.lock().unwrap().worlds.is_empty() {
            let me: Me = self.ask("GET", "/api/me", Some(key), None)?;
            self.inner.lock().unwrap().worlds = me.worlds;
        }
        if news {
            self.take_news(key)?;
        }
        self.delete(key)?;
        for (report, content) in self.outgoing() {
            match self.send(key, &report, &content) {
                Err(Trouble::Refused(Refusal::Other | Refusal::Gone)) => {
                    let mut inner = self.inner.lock().unwrap();
                    inner.waiting.remove(&report.id);
                    inner.refused.insert(report.id.clone(), content);
                }
                sent => sent?,
            }
            (self.tell)(None);
        }
        Ok(())
    }

    fn take_news(&self, key: &str) -> Answer<()> {
        loop {
            let after = self.inner.lock().unwrap().sync.revision;
            let news: News = self.ask("GET", &format!("/api/reports?mine&after={after}"), Some(key), None)?;
            let numbers: HashMap<String, u32> = self.store.all().into_iter().map(|r| (r.id, r.number)).collect();
            for Item { report: Head { id }, status, answer, issue } in news.reports {
                let answer = answer.map(|words| words.text);
                let mut inner = self.inner.lock().unwrap();
                let Some(sent) = inner.sync.reports.get_mut(&id) else { continue };
                let agreed = std::mem::replace(&mut sent.status, status);
                drop(inner);
                let Some(&number) = numbers.get(&id) else { continue };
                let (mut moved, mut answered, mut linked, mut text) = (false, false, false, false);
                let saved = self.store.update(number, |report| {
                    text = report.is_text();
                    // Otherwise the person has changed the status here, and that goes to the server soon.
                    if agreed != status {
                        moved = report.status != status;
                        report.status = status;
                    }
                    answered = answer.is_some() && report.answer != answer;
                    report.answer = answer;
                    linked = issue.is_some() && report.issue != issue;
                    report.issue = issue;
                });
                if let Err(e) = saved {
                    (self.tell)(Some(format!("{e:#}")));
                } else if moved || answered {
                    (self.tell)(Some(news_text(number, moved.then_some(status), answered, text)));
                } else if linked {
                    (self.tell)(Some(say!(
                        "Автор світу створив issue за №{number}",
                        "The author of the world has made an issue from #{number}"
                    )));
                }
            }
            let mut inner = self.inner.lock().unwrap();
            inner.sync.revision = news.revision;
            self.save(&inner.sync);
            if !news.more {
                return Ok(());
            }
        }
    }

    fn delete(&self, key: &str) -> Answer<()> {
        let deleted = self.inner.lock().unwrap().sync.deleted.clone();
        if deleted.is_empty() {
            return Ok(());
        }
        // A report that was taken back from the Recycle Bin stays.
        let here: BTreeSet<String> = self.store.all().into_iter().map(|r| r.id).collect();
        for id in deleted {
            if !here.contains(&id) {
                let _: Nothing = self.ask("DELETE", &format!("/api/reports/{id}"), Some(key), None)?;
            }
            let mut inner = self.inner.lock().unwrap();
            inner.sync.deleted.remove(&id);
            self.save(&inner.sync);
        }
        Ok(())
    }

    fn send(&self, key: &str, report: &Report, content: &str) -> Answer<()> {
        let path = format!("/api/reports/{}", report.id);
        let known = self.inner.lock().unwrap().sync.reports.get(&report.id).cloned();
        let mut status = known.as_ref().map(|sent| sent.status);
        if known.as_ref().is_none_or(|sent| sent.content != content) {
            let mut files = BTreeMap::new();
            for picture in self.pictures(report) {
                let name = picture.file_name().unwrap_or_default().to_string_lossy().into_owned();
                // The picture was deleted from the folder by hand.
                let bytes = std::fs::read(&picture).map_err(|_| Trouble::Refused(Refusal::Other))?;
                files.insert(name, hex(&Sha256::digest(&bytes)));
            }
            let body = serde_json::json!({ "report": report.own(), "files": files });
            let Missing { missing } = self.ask("PUT", &path, Some(key), Some(&body))?;
            for name in missing.iter().filter(|name| files.contains_key(*name)) {
                let picture = self.store.folder(report.number).join(name);
                let bytes = std::fs::read(picture).map_err(|_| Trouble::Refused(Refusal::Other))?;
                let _: Nothing = self.ask_with("PUT", &format!("{path}/{name}"), Some(key), Some(&bytes))?;
            }
            status = status.or(Some(report.status));
        }
        if status != Some(report.status) {
            let body = serde_json::json!({ "status": report.status });
            match self.ask::<Nothing>("PATCH", &path, Some(key), Some(&body)) {
                // A bug that was fixed long ago is forgotten there. Opened again, it goes as a new one.
                Err(Trouble::Refused(Refusal::Gone)) if known.is_some() => {
                    self.inner.lock().unwrap().sync.reports.remove(&report.id);
                    return self.send(key, report, content);
                }
                done => done?,
            };
        }
        let mut inner = self.inner.lock().unwrap();
        let sent = Sent { content: content.to_owned(), status: report.status };
        inner.waiting.remove(&report.id);
        inner.sync.reports.insert(report.id.clone(), sent);
        // It may have been deleted while it was on its way.
        if self.store.get(report.number).is_none_or(|now| now.id != report.id) {
            inner.sync.reports.remove(&report.id);
            inner.sync.deleted.insert(report.id.clone());
        }
        self.save(&inner.sync);
        Ok(())
    }

    fn save(&self, sync: &Sync) {
        if let Err(e) = write(&self.home.join("sync.json"), sync) {
            (self.tell)(Some(say!(
                "Не вдалося записати, які звіти надіслано: {e:#}",
                "Could not note which reports were sent: {e:#}"
            )));
        }
    }

    // ---- Talking to the server ----

    fn ask<T: DeserializeOwned>(
        &self,
        method: &str,
        path: &str,
        key: Option<&str>,
        body: Option<&serde_json::Value>,
    ) -> Answer<T> {
        let body = body.map(|value| value.to_string().into_bytes());
        self.ask_with(method, path, key, body.as_deref())
    }

    fn ask_with<T: DeserializeOwned>(
        &self,
        method: &str,
        path: &str,
        key: Option<&str>,
        body: Option<&[u8]>,
    ) -> Answer<T> {
        let mut request = ureq::http::Request::builder().method(method).uri(format!("{}{path}", self.server));
        if let Some(key) = key {
            request = request.header("Authorization", format!("Bearer {key}"));
        }
        let mut response = match body {
            // A key with odd characters makes no request at all.
            Some(body) => self.agent.run(request.body(body).map_err(|_| Trouble::Refused(Refusal::UnknownKey))?)?,
            None => self.agent.run(request.body(()).map_err(|_| Trouble::Refused(Refusal::UnknownKey))?)?,
        };
        let good = response.status().is_success();
        // Something between here and the server may answer in its place, for example the sign-in page of a hotel.
        let text = response.body_mut().read_to_vec()?;
        if good {
            return serde_json::from_slice(&text).map_err(|_| Trouble::Offline);
        }
        match serde_json::from_slice::<Failure>(&text) {
            Ok(failure) if failure.error != "broken" => Err(Trouble::Refused(Refusal::new(&failure.error))),
            _ => Err(Trouble::Offline),
        }
    }
}

fn news_text(number: u32, moved: Option<Status>, answered: bool, text: bool) -> String {
    let news = match (moved, text) {
        (Some(Status::Fixed), false) => {
            say!("Автор світу виправив №{number}", "The author of the world has fixed #{number}")
        }
        (Some(Status::Fixed), true) => {
            say!("Автор світу виконав побажання №{number}", "The author of the world has done what #{number} asks for")
        }
        (Some(Status::Declined), _) => {
            say!("Автор світу відхилив №{number}", "The author of the world has declined #{number}")
        }
        (Some(Status::Open), _) => {
            say!("Автор світу знову відкрив №{number}", "The author of the world has reopened #{number}")
        }
        (None, _) => {
            return say!("Автор світу відповів на №{number}", "The author of the world has answered #{number}");
        }
    };
    if answered { format!("{news} {}", tr("і відповів на нього", "and answered it")) } else { news }
}

pub fn offline() -> &'static str {
    tr("Немає зв'язку із сервером.", "The server cannot be reached.")
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn read<T: DeserializeOwned + Default>(path: &Path) -> T {
    std::fs::read(path).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

fn write(path: &Path, value: &impl Serialize) -> Result<()> {
    let fresh = path.with_extension("json.new");
    std::fs::write(&fresh, serde_json::to_vec_pretty(value)?)?;
    Ok(std::fs::rename(&fresh, path)?)
}
