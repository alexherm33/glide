//! The automatic certificate, against Pebble: the test version of Let's Encrypt
//! by the same makers. DuckDNS is imitated here.
//!
//! Runs when PEBBLE_DIR holds `pebble.exe` and `pebble-challtestsrv.exe`.
#![cfg(windows)]

mod common;

use axum::{Router, extract::Query, extract::State, routing::get};
use common::Rig;
use glide_core::{Engine, EngineOptions, certificate::Services, network::ServerStatus};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    net::TcpListener,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
    time::Duration,
};

const TOKEN: &str = "11111111-2222-3333-4444-555555555555";

#[derive(Default)]
struct Duck {
    management: String,
    addresses: Mutex<Vec<String>>,
    /// Proofs that get lost, as with a slow name server.
    lose: Mutex<u32>,
    proofs: Mutex<u32>,
}

async fn duck(State(duck): State<Arc<Duck>>, Query(q): Query<HashMap<String, String>>) -> String {
    if q["token"] != TOKEN || q["domains"] != "glide-test" {
        return "KO".into();
    }
    let host = "_acme-challenge.glide-test.duckdns.org.";
    let (path, body) = match (q.get("txt"), q.contains_key("clear")) {
        (Some(_), true) => ("clear-txt", json!({ "host": host })),
        (Some(value), false) => {
            *duck.proofs.lock().unwrap() += 1;
            let mut lose = duck.lose.lock().unwrap();
            if *lose > 0 {
                *lose -= 1;
                return "OK".into();
            }
            ("set-txt", json!({ "host": host, "value": value }))
        }
        (None, _) => {
            let address = q.get("ip").cloned().unwrap_or_default();
            duck.addresses.lock().unwrap().push(address);
            return "OK".into();
        }
    };
    let url = format!("{}/{path}", duck.management);
    let sent = reqwest::Client::new()
        .post(url)
        .body(body.to_string())
        .send()
        .await;
    assert!(sent.unwrap().status().is_success());
    "OK".into()
}

/// Accepts Pebble's self-made certificate. The application never does this.
fn trusting_client() -> Option<reqwest::Client> {
    reqwest::Client::builder()
        .tls_danger_accept_invalid_certs(true)
        .timeout(Duration::from_secs(20))
        .build()
        .ok()
}

struct World {
    duck: Arc<Duck>,
    services: Services,
    programs: Vec<Child>,
    _dir: tempfile::TempDir,
}

impl Drop for World {
    fn drop(&mut self) {
        for program in &mut self.programs {
            let _ = program.kill();
            let _ = program.wait();
        }
    }
}

fn free_port() -> u16 {
    let socket = TcpListener::bind("127.0.0.1:0").unwrap();
    socket.local_addr().unwrap().port()
}

fn start(program: &Path, args: &[&str]) -> Child {
    Command::new(program)
        .args(args)
        .env("PEBBLE_VA_NOSLEEP", "1")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap()
}

async fn world() -> Option<World> {
    let Some(programs) = std::env::var_os("PEBBLE_DIR").map(PathBuf::from) else {
        eprintln!("SKIPPED: PEBBLE_DIR is not set");
        return None;
    };
    let dir = tempfile::tempdir().unwrap();
    let local = |port: u16| format!("127.0.0.1:{port}");
    let (acme, dns, management) = (local(free_port()), local(free_port()), local(free_port()));

    let made = rcgen::generate_simple_self_signed(["127.0.0.1".to_string()]).unwrap();
    let (cert, key) = (dir.path().join("cert.pem"), dir.path().join("key.pem"));
    std::fs::write(&cert, made.cert.pem()).unwrap();
    std::fs::write(&key, made.signing_key.serialize_pem()).unwrap();
    let config = dir.path().join("config.json");
    let pebble = json!({ "pebble": {
        "listenAddress": acme,
        "managementListenAddress": local(free_port()),
        "certificate": cert,
        "privateKey": key,
        "httpPort": 5002,
        "tlsPort": 5001,
        "ocspResponderURL": "",
        "externalAccountBindingRequired": false,
        "retryAfter": { "authz": 1, "order": 1 },
        "profiles": { "default": { "description": "test", "validityPeriod": 7_776_000 } },
    }});
    std::fs::write(&config, pebble.to_string()).unwrap();

    let children = vec![
        start(
            &programs.join("pebble-challtestsrv.exe"),
            &[
                "-management",
                &management,
                "-dnsserver",
                &dns,
                "-http01",
                "",
                "-https01",
                "",
                "-tlsalpn01",
                "",
                "-doh",
                "",
            ],
        ),
        start(
            &programs.join("pebble.exe"),
            &["-config", config.to_str().unwrap(), "-dnsserver", &dns],
        ),
    ];

    let state = Arc::new(Duck {
        management: format!("http://{management}"),
        ..Default::default()
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let duckdns = format!("http://{}/update", listener.local_addr().unwrap());
    let router = Router::new()
        .route("/update", get(duck))
        .with_state(state.clone());
    tokio::spawn(async move { axum::serve(listener, router).await });

    let world = World {
        duck: state,
        services: Services {
            directory: format!("https://{acme}/dir"),
            duckdns,
            propagation: Duration::from_millis(100),
            client: trusting_client,
        },
        programs: children,
        _dir: dir,
    };
    let client = trusting_client().unwrap();
    for _ in 0..100 {
        let helper = tokio::net::TcpStream::connect(&management).await;
        if helper.is_ok() && client.get(&world.services.directory).send().await.is_ok() {
            return Some(world);
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("Pebble did not start");
}

fn stored(rig: &Rig) -> PathBuf {
    rig.dir.path().join("config/certificate.json")
}

fn read(path: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[tokio::test]
async fn a_certificate_is_requested_renewed_kept_and_removed() {
    let Some(world) = world().await else { return };
    let rig = Rig::with(|o| o.services = world.services.clone()).await;
    let engine = &rig.engine;

    engine.setup_certificate("Glide-Test", TOKEN).await.unwrap();
    let info = engine.server_info();
    let address = info.address.unwrap();
    assert!(info.encrypted);
    assert!(
        address.starts_with("https://glide-test.duckdns.org:"),
        "{address}"
    );
    let link = engine.snapshot().pairing.unwrap().url;
    assert!(link.starts_with(&address));
    let days = (engine.snapshot().certificate.unwrap().expires_at - glide_core::util::now_ms())
        / 86_400_000;
    assert!((88..=90).contains(&days), "{days}");
    assert_eq!(world.duck.addresses.lock().unwrap()[0], "127.0.0.1");

    // Nothing readable on disk.
    for file in ["certificate.json", "settings.json"] {
        let text = std::fs::read_to_string(rig.dir.path().join("config").join(file)).unwrap();
        assert!(!text.contains(TOKEN) && !text.contains("PRIVATE KEY"));
    }

    // Renewing replaces the certificate and leaves the service alone.
    let before = read(&stored(&rig))["chain"].clone();
    engine.renew_certificate(true).await;
    assert_ne!(read(&stored(&rig))["chain"], before);
    assert_eq!(engine.server_info().address.as_ref(), Some(&address));
    assert_eq!(engine.snapshot().certificate.unwrap().problem, None);

    // It survives a restart.
    engine.stop().await;
    let mut options = EngineOptions::new(
        rig.dir.path().join("config"),
        rig.received(),
        "TEST-PC".into(),
    );
    options.bind = Some([127, 0, 0, 1].into());
    options.services = world.services.clone();
    let engine = Engine::start(options).await;
    assert!(engine.server_info().encrypted);

    // Off keeps the certificate; remove forgets it.
    let mut settings = engine.settings();
    settings.tls.enabled = false;
    engine.update_settings(settings).await.unwrap();
    assert!(!engine.server_info().encrypted);
    assert!(stored(&rig).exists());
    engine.remove_certificate().await.unwrap();
    assert!(!stored(&rig).exists());
    assert!(engine.snapshot().certificate.is_none());
    engine.stop().await;
}

#[tokio::test]
async fn a_slow_name_server_gets_a_second_chance() {
    let Some(world) = world().await else { return };
    let rig = Rig::with(|o| o.services = world.services.clone()).await;
    *world.duck.lose.lock().unwrap() = 1;
    rig.engine
        .setup_certificate("glide-test.duckdns.org", TOKEN)
        .await
        .unwrap();
    assert_eq!(*world.duck.proofs.lock().unwrap(), 2);
    assert!(rig.engine.server_info().encrypted);
}

#[tokio::test]
async fn a_failed_request_changes_nothing() {
    let Some(world) = world().await else { return };
    let rig = Rig::with(|o| o.services = world.services.clone()).await;
    let engine = &rig.engine;

    let error = engine.setup_certificate("glide-test", "wrong").await;
    assert_eq!(error.unwrap_err().code(), "name-refused");

    *world.duck.lose.lock().unwrap() = 9;
    let error = engine.setup_certificate("glide-test", TOKEN).await;
    assert_eq!(error.unwrap_err().code(), "certificate-refused");
    assert_eq!(
        *world.duck.proofs.lock().unwrap(),
        2,
        "never more than two tries"
    );

    assert!(!engine.settings().tls.enabled);
    assert!(!stored(&rig).exists());
    assert_eq!(engine.server_info().status, ServerStatus::Running);
}

#[tokio::test]
async fn encryption_without_a_certificate_is_not_replaced_by_plain_http() {
    let rig = Rig::new().await;
    let mut settings = rig.engine.settings();
    settings.tls.enabled = true;
    settings.tls.automatic = true;
    rig.engine.update_settings(settings).await.unwrap();
    let info = rig.engine.server_info();
    assert_eq!(info.status, ServerStatus::Failed);
    assert_eq!(info.error, Some("no-certificate"));
    assert_eq!(info.address, None);
}

#[tokio::test]
async fn without_internet_the_reason_is_given() {
    let services = Services {
        duckdns: format!("http://127.0.0.1:{}/update", free_port()),
        client: trusting_client,
        ..Default::default()
    };
    let rig = Rig::with(|o| o.services = services).await;
    let error = rig.engine.setup_certificate("glide-test", TOKEN).await;
    assert_eq!(error.unwrap_err().code(), "no-internet");
}
