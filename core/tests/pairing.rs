mod common;

use common::{Phone, Rig, cookies};
use futures_util::StreamExt;
use glide_core::{Event, Settings};
use reqwest::{Method, StatusCode};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio_tungstenite::tungstenite::{Message, client::IntoClientRequest};

#[tokio::test]
async fn pairing_needs_the_link_and_approval() {
    let rig = Rig::new().await;
    let phone = Phone::new(&rig.origin);
    assert_eq!(phone.claim("guess").await.status(), StatusCode::GONE);

    let token = rig.token();
    let request: Value = phone.claim(&token).await.json().await.unwrap();
    assert_eq!(
        phone.claim(&token).await.status(),
        StatusCode::GONE,
        "links work once"
    );
    assert_eq!(
        rig.engine.snapshot().requests[0].code,
        request["code"].as_str().unwrap()
    );
    assert!(
        rig.engine.snapshot().devices.is_empty(),
        "nothing before approval"
    );
    assert_ne!(rig.token(), token, "a new link replaces the used one");

    rig.engine
        .decide(request["id"].as_str().unwrap(), false, false)
        .unwrap();
    let reply = phone.poll(&request).await;
    assert!(cookies(&reply).is_empty());
    assert_eq!(reply.json::<Value>().await.unwrap()["state"], "denied");
    rig.pair().await;
    assert_eq!(rig.engine.snapshot().devices.len(), 1);
}

#[tokio::test]
async fn refreshing_revokes_the_old_link() {
    let rig = Rig::new().await;
    let old = rig.token();
    rig.engine.refresh_pairing();
    assert_eq!(
        Phone::new(&rig.origin).claim(&old).await.status(),
        StatusCode::GONE
    );
}

#[tokio::test]
async fn nothing_works_without_a_session() {
    let rig = Rig::new().await;
    let stranger = Phone::new(&rig.origin);
    let routes = [
        (Method::GET, "/api/session"),
        (Method::DELETE, "/api/session"),
        (Method::POST, "/api/resume"),
        (Method::POST, "/api/texts"),
        (Method::POST, "/api/uploads"),
        (Method::PUT, "/api/uploads/x?offset=0"),
        (Method::POST, "/api/uploads/x/complete"),
        (Method::DELETE, "/api/transfers/finished"),
        (Method::POST, "/api/transfers/x/cancel"),
        (Method::GET, "/api/files/x"),
        (Method::GET, "/api/files/x/view"),
        (Method::GET, "/api/files/x/thumbnail"),
        (Method::POST, "/api/bundles"),
        (Method::GET, "/api/bundles/x"),
    ];
    for (method, route) in routes {
        let reply = stranger
            .request(method.clone(), route)
            .json(&json!({}))
            .send()
            .await
            .unwrap();
        assert_eq!(reply.status(), StatusCode::UNAUTHORIZED, "{method} {route}");
    }
}

#[tokio::test]
async fn changes_need_origin_and_csrf_token() {
    let rig = Rig::new().await;
    let phone = rig.pair().await;
    let body = json!({ "text": "hi" });
    let send = |r: reqwest::RequestBuilder| async { r.json(&body).send().await.unwrap().status() };
    let post = || phone.bare(Method::POST, "/api/texts");
    assert_eq!(send(post()).await, 403);
    assert_eq!(send(post().header("origin", &phone.origin)).await, 403);
    assert_eq!(send(post().header("x-glide-csrf", &phone.csrf)).await, 403);
    let evil = post()
        .header("origin", "http://evil.test")
        .header("x-glide-csrf", &phone.csrf);
    assert_eq!(send(evil).await, 403);
    assert_eq!(phone.post("/api/texts", body.clone()).await.status(), 204);
}

#[tokio::test]
async fn foreign_host_names_are_refused() {
    let rig = Rig::new().await;
    let address = rig.origin.trim_start_matches("http://");
    let mut replies = Vec::new();
    for host in [address, "evil.test"] {
        let mut socket = tokio::net::TcpStream::connect(address).await.unwrap();
        let request = format!("GET / HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n");
        socket.write_all(request.as_bytes()).await.unwrap();
        let mut reply = Vec::new();
        socket.read_to_end(&mut reply).await.unwrap();
        replies.push(String::from_utf8_lossy(&reply).into_owned());
    }
    assert!(!replies[0].starts_with("HTTP/1.1 403"));
    assert!(replies[1].starts_with("HTTP/1.1 403"));
    assert!(
        replies[1]
            .to_lowercase()
            .contains("content-security-policy: default-src 'none'")
    );
}

#[tokio::test]
async fn disconnecting_ends_the_session_and_the_socket() {
    let rig = Rig::new().await;
    let phone = rig.pair().await;
    let url = format!("{}/api/ws", phone.origin.replace("http", "ws"));
    let connect = |origin: &str| {
        let mut request = url.as_str().into_client_request().unwrap();
        request
            .headers_mut()
            .insert("origin", origin.parse().unwrap());
        request
            .headers_mut()
            .insert("cookie", phone.cookie.parse().unwrap());
        tokio_tungstenite::connect_async(request)
    };
    assert!(connect("http://evil.test").await.is_err());
    let (mut socket, _) = connect(&phone.origin).await.unwrap();
    let first = socket.next().await.unwrap().unwrap();
    assert!(first.to_text().unwrap().contains("resync"));
    assert!(rig.engine.snapshot().devices[0].online);

    rig.engine.disconnect(&phone.id);
    let code = loop {
        match socket.next().await {
            Some(Ok(Message::Close(frame))) => break frame.map(|f| u16::from(f.code)),
            Some(Ok(_)) => continue,
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(code, Some(4001));
    assert_eq!(phone.get("/api/session").await.status(), 401);
}

#[tokio::test]
async fn remembered_devices_return_without_approval_until_forgotten() {
    let rig = Rig::new().await;
    let (mut phone, remember) = rig.pair_as(true).await;
    let remember = remember.expect("a cookie for the next visit");
    rig.engine.disconnect(&phone.id);
    assert_eq!(phone.get("/api/session").await.status(), 401);

    phone.cookie = remember.clone();
    assert_eq!(
        phone.get("/api/session").await.status(),
        401,
        "only valid for resuming"
    );
    let reply = phone
        .request(Method::POST, "/api/resume")
        .send()
        .await
        .unwrap();
    assert_eq!(reply.status(), 204);
    phone.cookie = cookies(&reply).remove(0);
    phone.load().await;

    rig.engine.forget_device(Some(&phone.id));
    phone.cookie = remember;
    let reply = phone
        .request(Method::POST, "/api/resume")
        .send()
        .await
        .unwrap();
    assert_eq!(reply.status(), 401);
}

#[tokio::test]
async fn guessing_is_slowed_down() {
    let rig = Rig::new().await;
    let phone = Phone::new(&rig.origin);
    let mut last = StatusCode::OK;
    for _ in 0..13 {
        last = phone.claim("guess").await.status();
    }
    assert_eq!(last, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(
        phone.claim(&rig.token()).await.status(),
        StatusCode::TOO_MANY_REQUESTS
    );
}

#[tokio::test]
async fn several_devices_are_independent() {
    let rig = Rig::new().await;
    let (a, b) = (rig.pair().await, rig.pair().await);
    a.post("/api/texts", json!({ "text": "from a" })).await;
    rig.engine.add_text(&b.id, "for b".into(), true).unwrap();
    let texts = |s: Value| s["texts"].as_array().unwrap().len();
    assert_eq!(texts(a.get("/api/session").await.json().await.unwrap()), 1);
    let b_session: Value = b.get("/api/session").await.json().await.unwrap();
    assert_eq!(b_session["texts"][0]["text"], "for b");
    assert_eq!(texts(b_session), 1);
    rig.engine.disconnect(&a.id);
    assert_eq!(b.get("/api/session").await.status(), 200);
    rig.engine.disconnect_all();
    assert_eq!(b.get("/api/session").await.status(), 401);
}

#[tokio::test]
async fn shutdown_closes_everything() {
    let rig = Rig::new().await;
    let phone = rig.pair().await;
    rig.engine.stop().await;
    let result = phone
        .request(Method::GET, "/api/session")
        .timeout(Duration::from_secs(3))
        .send()
        .await;
    assert!(result.is_err(), "the port must be closed");
    assert!(rig.engine.snapshot().devices.is_empty());
}

#[tokio::test]
async fn changing_the_port_moves_the_service_and_replaces_the_link() {
    let rig = Rig::new().await;
    let phone = rig.pair().await;
    let old = rig.token();
    let free = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let mut events = rig.engine.subscribe();
    rig.engine
        .update_settings(Settings {
            port: Some(free),
            ..rig.engine.settings()
        })
        .await
        .unwrap();
    assert_eq!(rig.engine.server_info().port, free);
    assert_ne!(rig.token(), old);
    let mut announced = false;
    while let Ok(envelope) = events.try_recv() {
        announced |= matches!(envelope.event, Event::Server { .. });
    }
    assert!(announced);
    // The session itself survives, as it must when Wi-Fi returns.
    let moved = Phone {
        origin: rig.engine.server_info().address.unwrap(),
        ..phone
    };
    assert_eq!(moved.get("/api/session").await.status(), 200);

    let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = taken.local_addr().unwrap().port();
    rig.engine
        .update_settings(Settings {
            port: Some(port),
            ..rig.engine.settings()
        })
        .await
        .unwrap();
    assert_eq!(rig.engine.server_info().error, Some("port-in-use"));
    assert!(rig.engine.snapshot().pairing.is_none());
}

#[tokio::test]
async fn the_home_screen_icon_needs_no_pairing() {
    let rig = Rig::new().await;
    for (file, kind) in [
        ("apple-touch-icon.png", "image/png"),
        ("icon-192.png", "image/png"),
        ("icon-512.png", "image/png"),
        ("manifest.webmanifest", "application/manifest+json"),
    ] {
        let url = format!("{}/{file}", rig.origin);
        let reply = reqwest::get(url).await.unwrap();
        assert_eq!(reply.status(), StatusCode::OK, "{file}");
        assert_eq!(reply.headers()["content-type"], kind, "{file}");
    }
}
