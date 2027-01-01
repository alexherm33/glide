//! A running engine on the loopback address, and a browser-like client.
#![allow(dead_code)]

use glide_core::{
    Engine, EngineOptions,
    transfers::{State, Transfer},
};
use reqwest::{Method, RequestBuilder, Response, StatusCode};
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use tempfile::TempDir;

pub struct Rig {
    pub engine: Arc<Engine>,
    pub dir: TempDir,
    pub origin: String,
}

pub struct Phone {
    pub http: reqwest::Client,
    pub origin: String,
    pub cookie: String,
    pub csrf: String,
    pub id: String,
}

pub fn sha256(data: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    glide_core::util::hex(&Sha256::digest(data))
}

pub fn pattern(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i * 31 + i / 251) as u8).collect()
}

impl Rig {
    pub async fn new() -> Self {
        Self::with(|_| {}).await
    }

    pub async fn with(change: impl FnOnce(&mut EngineOptions)) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let mut options = EngineOptions::new(
            dir.path().join("config"),
            dir.path().join("received"),
            "TEST-PC".into(),
        );
        options.bind = Some([127, 0, 0, 1].into());
        change(&mut options);
        let engine = Engine::start(options).await;
        let origin = engine.server_info().address.expect("the server must run");
        Self {
            engine,
            dir,
            origin,
        }
    }

    pub fn received(&self) -> PathBuf {
        self.dir.path().join("received")
    }

    /// Files in the download folder, without the folder for partial files.
    pub fn files(&self) -> Vec<String> {
        fn walk(dir: &Path, root: &Path, out: &mut Vec<String>) {
            for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    walk(&path, root, out);
                } else {
                    let name = path
                        .strip_prefix(root)
                        .unwrap()
                        .to_string_lossy()
                        .replace('\\', "/");
                    out.push(name);
                }
            }
        }
        let mut out = Vec::new();
        walk(&self.received(), &self.received(), &mut out);
        out.sort();
        out
    }

    pub fn token(&self) -> String {
        let url = self.engine.snapshot().pairing.unwrap().url;
        url.split_once('#').unwrap().1.into()
    }

    pub fn share_file(&self, name: &str, data: &[u8]) -> PathBuf {
        let path = self.dir.path().join("shared").join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, data).unwrap();
        path
    }

    pub async fn pair(&self) -> Phone {
        self.pair_as(false).await.0
    }

    /// Returns the phone and its "remember me" cookie.
    pub async fn pair_as(&self, remember: bool) -> (Phone, Option<String>) {
        let mut phone = Phone::new(&self.origin);
        let reply = phone.claim(&self.token()).await;
        assert_eq!(reply.status(), 200);
        let request: Value = reply.json().await.unwrap();
        self.engine
            .decide(request["id"].as_str().unwrap(), true, remember)
            .unwrap();
        let reply = phone.poll(&request).await;
        let cookies = cookies(&reply);
        assert_eq!(reply.json::<Value>().await.unwrap()["state"], "approved");
        let find = |name: &str| cookies.iter().find(|c| c.starts_with(name)).cloned();
        phone.cookie = find("glide_session").unwrap();
        phone.load().await;
        (phone, find("glide_device"))
    }

    pub async fn wait(&self, id: &str, state: State) -> Transfer {
        for _ in 0..250 {
            if let Some(t) = self.engine.transfer(id).filter(|t| t.state == state) {
                return t;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("never became {state:?}: {:?}", self.engine.transfer(id));
    }
}

pub fn cookies(reply: &Response) -> Vec<String> {
    reply
        .headers()
        .get_all("set-cookie")
        .iter()
        .map(|v| v.to_str().unwrap().split(';').next().unwrap().to_string())
        .collect()
}

impl Phone {
    pub fn new(origin: &str) -> Self {
        Self {
            http: reqwest::Client::new(),
            origin: origin.into(),
            cookie: String::new(),
            csrf: String::new(),
            id: String::new(),
        }
    }

    pub async fn load(&mut self) {
        let session: Value = self.get("/api/session").await.json().await.unwrap();
        self.csrf = session["csrf"].as_str().unwrap().into();
        self.id = session["device"]["id"].as_str().unwrap().into();
    }

    /// Without the headers a browser adds.
    pub fn bare(&self, method: Method, path: &str) -> RequestBuilder {
        let request = self.http.request(method, format!("{}{path}", self.origin));
        if self.cookie.is_empty() {
            request
        } else {
            request.header("cookie", &self.cookie)
        }
    }

    pub fn request(&self, method: Method, path: &str) -> RequestBuilder {
        self.bare(method, path)
            .header("origin", &self.origin)
            .header("x-glide-csrf", &self.csrf)
    }

    pub async fn get(&self, path: &str) -> Response {
        self.request(Method::GET, path).send().await.unwrap()
    }

    pub async fn post(&self, path: &str, body: Value) -> Response {
        self.request(Method::POST, path)
            .json(&body)
            .send()
            .await
            .unwrap()
    }

    pub async fn claim(&self, token: &str) -> Response {
        self.post("/api/pair", json!({ "token": token })).await
    }

    pub async fn poll(&self, request: &Value) -> Response {
        self.request(
            Method::GET,
            &format!("/api/pair/{}", request["id"].as_str().unwrap()),
        )
        .header("x-glide-pairing", request["secret"].as_str().unwrap())
        .send()
        .await
        .unwrap()
    }

    pub async fn announce(&self, files: &[(&str, usize)]) -> Response {
        let files: Vec<_> = files
            .iter()
            .map(|(path, size)| json!({ "path": path, "size": size, "modified": 1_700_000_000_000u64 }))
            .collect();
        self.post("/api/uploads", json!({ "files": files })).await
    }

    pub async fn announce_one(&self, path: &str, size: usize) -> (String, u64) {
        let reply: Value = self.announce(&[(path, size)]).await.json().await.unwrap();
        (
            reply[0]["id"].as_str().unwrap().into(),
            reply[0]["received"].as_u64().unwrap(),
        )
    }

    pub async fn put(&self, id: &str, offset: u64, data: &[u8]) -> Response {
        self.request(Method::PUT, &format!("/api/uploads/{id}?offset={offset}"))
            .body(data.to_vec())
            .send()
            .await
            .unwrap()
    }

    pub async fn complete(&self, id: &str, hash: Option<String>) -> Response {
        self.post(
            &format!("/api/uploads/{id}/complete"),
            json!({ "sha256": hash }),
        )
        .await
    }

    pub async fn upload(&self, path: &str, data: &[u8]) -> Transfer2 {
        let (id, _) = self.announce_one(path, data.len()).await;
        for (i, part) in data.chunks(3 * 1024 * 1024).enumerate() {
            let reply = self.put(&id, (i * 3 * 1024 * 1024) as u64, part).await;
            assert_eq!(reply.status(), StatusCode::OK);
        }
        let reply = self.complete(&id, Some(sha256(data))).await;
        assert_eq!(reply.status(), StatusCode::OK);
        reply.json().await.unwrap()
    }
}

#[derive(serde::Deserialize)]
pub struct Transfer2 {
    pub id: String,
    pub name: String,
    pub state: String,
    pub verified: bool,
}
