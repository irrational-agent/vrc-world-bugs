//! A stand-in for the server that collects reports. It keeps everything in memory.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

pub const KEY: &str = "wb_friend";

#[derive(Default)]
pub struct Data {
    pub reports: BTreeMap<String, Value>,
    pub files: BTreeMap<(String, String), Vec<u8>>,
    answers: BTreeMap<String, String>,
    issues: BTreeMap<String, String>,
    revisions: BTreeMap<String, u64>,
    revision: u64,
    /// Methods and paths, in the order in which they came.
    pub asked: Vec<String>,
    /// Refuses every request with this reason.
    pub refuse: Option<&'static str>,
    pub open: bool,
}

#[derive(Clone)]
pub struct Collector {
    pub address: String,
    pub data: Arc<Mutex<Data>>,
}

impl Collector {
    pub fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let data = Arc::new(Mutex::new(Data::default()));
        let shared = data.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let data = shared.clone();
                std::thread::spawn(move || while serve(&stream, &data).is_some() {});
            }
        });
        Self { address, data }
    }

    /// The author changes the status.
    pub fn mark(&self, id: &str, status: &str) {
        let mut data = self.data.lock().unwrap();
        data.reports.get_mut(id).unwrap()["status"] = json!(status);
        data.touch(id);
    }

    pub fn link(&self, id: &str, issue: &str) {
        let mut data = self.data.lock().unwrap();
        data.issues.insert(id.to_owned(), issue.to_owned());
        data.touch(id);
    }

    pub fn write(&self, id: &str, answer: &str) {
        let mut data = self.data.lock().unwrap();
        data.answers.insert(id.to_owned(), answer.to_owned());
        data.touch(id);
    }
}

impl Data {
    fn touch(&mut self, id: &str) {
        self.revision += 1;
        self.revisions.insert(id.to_owned(), self.revision);
    }

    fn answer(&mut self, method: &str, path: &str, key: &str, body: Vec<u8>) -> (u16, Value) {
        let refuse = |status: u16, reason: &str| (status, json!({ "error": reason }));
        if let Some(reason) = self.refuse {
            return refuse(403, reason);
        }
        if (method, path) == ("POST", "/api/keys") {
            return if self.open { (201, json!({ "key": KEY })) } else { refuse(403, "closed") };
        }
        if key != format!("Bearer {KEY}") {
            return refuse(401, "unknown_key");
        }
        if path == "/api/me" {
            return (
                200,
                json!({ "worlds": [{ "id": super::visit::DESCENT.0, "name": super::visit::DESCENT.1 }], "open": self.open }),
            );
        }
        if let Some(after) = path.strip_prefix("/api/reports?mine&after=") {
            let after: u64 = after.parse().unwrap();
            let news = self.revisions.iter().filter(|(id, at)| **at > after && self.reports.contains_key(*id));
            let item = |id: &String| {
                let answer = self.answers.get(id).map(|text| json!({ "text": text, "at": 1 }));
                json!({ "report": self.reports[id], "status": self.reports[id]["status"], "answer": answer, "issue": self.issues.get(id) })
            };
            let reports: Vec<_> = news.map(|(id, _)| item(id)).collect();
            return (200, json!({ "reports": reports, "revision": self.revision, "more": false }));
        }
        let mut parts = path.strip_prefix("/api/reports/").unwrap().split('/');
        let id = parts.next().unwrap().to_owned();
        match (method, parts.next()) {
            ("PUT", None) => {
                let sent: Value = serde_json::from_slice(&body).unwrap();
                let mut report = sent["report"].clone();
                if let Some(known) = self.reports.get(&id) {
                    report["status"] = known["status"].clone();
                }
                self.reports.insert(id.clone(), report);
                self.touch(&id);
                let names = sent["files"].as_object().unwrap().keys();
                let missing: Vec<_> =
                    names.filter(|name| !self.files.contains_key(&(id.clone(), (*name).clone()))).collect();
                (200, json!({ "missing": missing }))
            }
            ("PUT", Some(name)) => {
                self.files.insert((id, name.to_owned()), body);
                (200, json!({}))
            }
            ("PATCH", None) if self.reports.contains_key(&id) => {
                let sent: Value = serde_json::from_slice(&body).unwrap();
                self.reports.get_mut(&id).unwrap()["status"] = sent["status"].clone();
                self.touch(&id);
                (200, json!({}))
            }
            ("DELETE", None) => {
                self.reports.remove(&id);
                self.files.retain(|(report, _), _| *report != id);
                (200, json!({}))
            }
            _ => refuse(404, "unknown_report"),
        }
    }
}

fn serve(stream: &TcpStream, data: &Mutex<Data>) -> Option<()> {
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line).ok().filter(|&n| n > 0)?;
    let mut words = line.split_whitespace();
    let (method, path) = (words.next()?.to_owned(), words.next()?.to_owned());
    let (mut length, mut key) = (0, String::new());
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).ok()?;
        let Some((name, value)) = line.trim_end().split_once(": ") else { break };
        match name.to_ascii_lowercase().as_str() {
            "content-length" => length = value.parse().ok()?,
            "authorization" => key = value.to_owned(),
            _ => {}
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).ok()?;
    let mut data = data.lock().unwrap();
    data.asked.push(format!("{method} {path}"));
    let (status, answer) = data.answer(&method, &path, &key, body);
    let answer = answer.to_string();
    let head =
        format!("HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n", answer.len());
    (&mut &*stream).write_all((head + &answer).as_bytes()).ok()
}
