//! Photos from Apple's Shortcuts app: one address per phone that can only add.

mod common;

use common::{Rig, pattern};
use futures_util::StreamExt;
use glide_core::{Event, settings::Tls, transfers::State};
use reqwest::{Client, StatusCode, header};
use std::{net::SocketAddr, time::Duration};

const NAME: &str = "glide.test";

struct Shortcut {
    http: Client,
    address: String,
}

impl Shortcut {
    /// The same kind of request as "Get Contents of URL" with a form.
    async fn send(&self, name: &str, data: &[u8]) -> StatusCode {
        let mut body = format!(
            "--XX\r\nContent-Disposition: form-data; name=\"photo\"; filename=\"{name}\"\r\n\
             Content-Type: application/octet-stream\r\n\r\n"
        )
        .into_bytes();
        body.extend_from_slice(data);
        body.extend_from_slice(b"\r\n--XX--\r\n");
        let request = self
            .http
            .post(&self.address)
            .header(header::CONTENT_TYPE, "multipart/form-data; boundary=XX")
            .body(body);
        request.send().await.unwrap().status()
    }

    async fn finish(&self) -> String {
        let request = self
            .http
            .get(&self.address)
            .header(header::ACCEPT_LANGUAGE, "nl-BE,nl;q=0.9");
        request.send().await.unwrap().text().await.unwrap()
    }
}

/// An encrypted service, and a phone whose shortcut has been set up.
async fn ready() -> (Rig, Shortcut, String) {
    let rig = Rig::new().await;
    let made = rcgen::generate_simple_self_signed([NAME.to_string()]).unwrap();
    let tls = Tls {
        enabled: true,
        automatic: false,
        hostname: NAME.into(),
        certificate: rig.dir.path().join("cert.pem"),
        private_key: rig.dir.path().join("key.pem"),
    };
    std::fs::write(&tls.certificate, made.cert.pem()).unwrap();
    std::fs::write(&tls.private_key, made.signing_key.serialize_pem()).unwrap();

    // Without encryption the key could be read by others.
    let phone = rig.pair().await;
    let refused = rig.engine.create_photo_key(&phone.id, "Foto's");
    assert_eq!(refused.unwrap_err().code(), "forbidden");

    let mut settings = rig.engine.settings();
    settings.tls = tls;
    settings.device_name = Some("PC".into());
    rig.engine.update_settings(settings).await.unwrap();
    let port = rig.engine.server_info().port;
    let http = Client::builder()
        .tls_danger_accept_invalid_certs(true)
        .resolve(NAME, SocketAddr::from(([127, 0, 0, 1], port)))
        .timeout(Duration::from_secs(20))
        .build()
        .unwrap();

    let id = match rig.engine.snapshot().devices.first() {
        Some(device) => device.id.clone(),
        None => panic!("the phone must still be paired"),
    };
    rig.engine.create_photo_key(&id, "Foto's").unwrap();
    let address = rig.engine.device_texts(&id).pop().unwrap().text;
    assert!(address.starts_with(&format!("https://{NAME}:{port}/api/photos/")));
    (rig, Shortcut { http, address }, id)
}

#[tokio::test]
async fn new_photos_arrive_once_and_the_phone_hears_how_many() {
    let (rig, shortcut, _) = ready().await;
    let mut events = rig.engine.subscribe();
    let (one, two) = (pattern(300_000), pattern(20_000_000));
    assert_eq!(shortcut.send("IMG_0001.HEIC", &one).await, 204);
    assert_eq!(shortcut.send("IMG_0002.MOV", &two).await, 204);
    // A different photo may have the same name.
    assert_eq!(shortcut.send("IMG_0001.HEIC", b"other").await, 204);
    assert_eq!(shortcut.finish().await, "3 nieuwe foto's staan op PC.");

    let files = rig.files();
    assert_eq!(files.len(), 3, "{files:?}");
    assert!(files.iter().all(|f| f.starts_with("Foto's/")), "{files:?}");
    let stored = std::fs::read(rig.received().join("Foto's/IMG_0002.MOV")).unwrap();
    assert!(stored == two, "the bytes must be the same");

    let mut announced = 0;
    while let Ok(envelope) = events.try_recv() {
        match envelope.event {
            Event::PhotosReceived { count, .. } => announced += count,
            Event::Transfers { transfers } => assert!(transfers.iter().all(|t| t.quiet)),
            _ => {}
        }
    }
    assert_eq!(announced, 3, "one message for the whole run");

    // The next run sends the same photos again. Moving them changes nothing.
    std::fs::remove_file(rig.received().join("Foto's/IMG_0002.MOV")).unwrap();
    shortcut.send("IMG_0001.HEIC", &one).await;
    shortcut.send("IMG_0002.MOV", &two).await;
    assert_eq!(
        shortcut.finish().await,
        "Geen nieuwe foto's. Stonden er al: 2."
    );
    assert_eq!(rig.files().len(), 2);
    let list = rig.engine.list_transfers(None);
    assert_eq!(list.len(), 3, "photos that were known leave no trace");
    assert!(list.iter().all(|t| t.state == State::Completed));
}

#[tokio::test]
async fn the_address_only_adds_photos_and_can_be_taken_away() {
    let (rig, shortcut, id) = ready().await;
    assert_eq!(shortcut.send("run.exe", b"MZ").await, 204);
    assert_eq!(
        shortcut.finish().await,
        "Geen nieuwe foto's. Mislukt: 1. Voer het opnieuw uit."
    );
    assert!(rig.files().is_empty());

    // A website in some browser cannot use it.
    let foreign = shortcut
        .http
        .post(&shortcut.address)
        .header("origin", "https://evil.test");
    assert_eq!(foreign.send().await.unwrap().status(), 403);
    let wrong = Shortcut {
        http: shortcut.http.clone(),
        address: format!("{}x", shortcut.address),
    };
    assert_eq!(wrong.send("a.jpg", b"1").await, 404);
    // It is not a way into the rest.
    let origin = shortcut.address.split("/api/").next().unwrap();
    let session = shortcut.http.get(format!("{origin}/api/session"));
    assert_eq!(session.send().await.unwrap().status(), 401);

    rig.engine.forget_device(Some(&id));
    assert!(rig.engine.snapshot().photo_keys.is_empty());
    assert_eq!(shortcut.send("a.jpg", b"1").await, 404);
    assert!(rig.files().is_empty());
}

#[tokio::test]
async fn a_lost_connection_leaves_nothing_behind() {
    let (rig, shortcut, _) = ready().await;
    let part = futures_util::stream::iter([Ok(pattern(12_000_000))]).chain(
        // Longer than the client is willing to wait.
        futures_util::stream::once(async {
            tokio::time::sleep(Duration::from_secs(60)).await;
            Err(std::io::Error::other("gone"))
        }),
    );
    let sending = shortcut
        .http
        .post(&shortcut.address)
        .header(header::CONTENT_TYPE, "video/mp4")
        .header(header::CONTENT_LENGTH, 50_000_000)
        .body(reqwest::Body::wrap_stream(part))
        .timeout(Duration::from_secs(2));
    assert!(sending.send().await.is_err());
    for _ in 0..100 {
        if rig.files().is_empty() && rig.engine.list_transfers(None).is_empty() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("{:?} {:?}", rig.files(), rig.engine.list_transfers(None));
}
