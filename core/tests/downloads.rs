mod common;

use common::{Rig, pattern};
use glide_core::transfers::State;
use reqwest::{Method, StatusCode};
use serde_json::{Value, json};
use std::{fs, io::Read, time::Duration};

const MB: usize = 1024 * 1024;

#[tokio::test]
async fn only_the_chosen_device_can_download() {
    let rig = Rig::new().await;
    let (a, b) = (rig.pair().await, rig.pair().await);
    let data = pattern(3 * MB + 7);
    let path = rig.share_file("été 1.bin", &data);
    rig.engine.share(&a.id, vec![path]).await.unwrap();
    let id = rig.engine.list_transfers(Some(&a.id))[0].id.clone();
    for suffix in ["", "/view", "/thumbnail"] {
        assert_eq!(
            b.get(&format!("/api/files/{id}{suffix}")).await.status(),
            404
        );
    }
    assert_eq!(
        b.post("/api/bundles", json!({ "ids": [id] }))
            .await
            .status(),
        404
    );
    let session = b.get("/api/session").await.text().await.unwrap();
    assert!(!session.contains(&id));

    // No location on this computer may reach a device.
    let session = a.get("/api/session").await.text().await.unwrap();
    assert!(session.contains(&id) && !session.contains("shared"));

    let reply = a.get(&format!("/api/files/{id}")).await;
    let disposition = reply.headers()["content-disposition"]
        .to_str()
        .unwrap()
        .to_string();
    assert!(disposition.starts_with("attachment") && disposition.contains("%C3%A9t%C3%A9%201.bin"));
    assert_eq!(reply.content_length(), Some(data.len() as u64));
    assert_eq!(reply.bytes().await.unwrap(), data);
    rig.wait(&id, State::Sent).await;
}

#[tokio::test]
async fn interrupted_downloads_continue_with_ranges() {
    let rig = Rig::new().await;
    let phone = rig.pair().await;
    let data = pattern(40 * MB);
    rig.engine
        .share(&phone.id, vec![rig.share_file("a.bin", &data)])
        .await
        .unwrap();
    let id = rig.engine.list_transfers(None)[0].id.clone();
    let url = format!("/api/files/{id}");

    let mut reply = phone.get(&url).await;
    let etag = reply.headers()["etag"].to_str().unwrap().to_string();
    let first = reply.chunk().await.unwrap().unwrap();
    drop(reply);
    let stopped = rig.wait(&id, State::Interrupted).await;
    assert!(stopped.done < data.len() as u64);

    let range = |value: String, etag: &str| {
        phone
            .request(Method::GET, &url)
            .header("range", value)
            .header("if-range", etag)
            .send()
    };
    let rest = range(format!("bytes={}-", first.len()), &etag)
        .await
        .unwrap();
    assert_eq!(rest.status(), StatusCode::PARTIAL_CONTENT);
    let expected = format!("bytes {}-{}/{}", first.len(), data.len() - 1, data.len());
    assert_eq!(rest.headers()["content-range"], expected.as_str());
    assert_eq!(rest.bytes().await.unwrap(), data[first.len()..]);
    rig.wait(&id, State::Sent).await;

    let other_version = range("bytes=5-".into(), "\"old\"").await.unwrap();
    assert_eq!(other_version.status(), StatusCode::OK);
    drop(other_version);
    let beyond = phone
        .request(Method::GET, &url)
        .header("range", "bytes=999999999-")
        .send()
        .await
        .unwrap();
    assert_eq!(beyond.status(), StatusCode::RANGE_NOT_SATISFIABLE);
}

#[tokio::test]
async fn looking_at_headers_or_previews_is_not_a_download() {
    let rig = Rig::new().await;
    let phone = rig.pair().await;
    rig.engine
        .share(
            &phone.id,
            vec![
                rig.share_file("a.txt", b"hello"),
                rig.share_file("b.html", b"<script>"),
            ],
        )
        .await
        .unwrap();
    let list = rig.engine.list_transfers(None);
    let id = |name: &str| list.iter().find(|t| t.name == name).unwrap().id.clone();
    let text = id("a.txt");
    let head = phone
        .request(Method::HEAD, &format!("/api/files/{text}"))
        .send()
        .await
        .unwrap();
    assert_eq!(head.headers()["content-length"], "5");
    let view = phone.get(&format!("/api/files/{text}/view")).await;
    assert_eq!(view.headers()["x-content-type-options"], "nosniff");
    assert_eq!(view.text().await.unwrap(), "hello");
    assert_eq!(
        phone
            .get(&format!("/api/files/{}/view", id("b.html")))
            .await
            .status(),
        415
    );
    assert!(
        rig.engine
            .list_transfers(None)
            .iter()
            .all(|t| t.state == State::Ready)
    );
}

#[tokio::test]
async fn a_changed_or_withdrawn_file_is_not_sent() {
    let rig = Rig::new().await;
    let phone = rig.pair().await;
    let path = rig.share_file("a.txt", b"first");
    rig.engine
        .share(&phone.id, vec![path.clone()])
        .await
        .unwrap();
    let id = rig.engine.list_transfers(None)[0].id.clone();
    fs::write(&path, b"different").unwrap();
    assert_eq!(
        phone.get(&format!("/api/files/{id}")).await.status(),
        StatusCode::GONE
    );
    let failed = rig.wait(&id, State::Failed).await;
    assert_eq!(failed.error.as_deref(), Some("changed"));

    rig.engine.share(&phone.id, vec![path]).await.unwrap();
    let id = rig
        .engine
        .list_transfers(None)
        .into_iter()
        .find(|t| t.state == State::Ready)
        .unwrap()
        .id;
    rig.engine.cancel_transfer(&id);
    assert_eq!(
        phone.get(&format!("/api/files/{id}")).await.status(),
        StatusCode::GONE
    );
}

#[tokio::test]
async fn disconnecting_stops_a_running_download() {
    let rig = Rig::new().await;
    let phone = rig.pair().await;
    rig.engine
        .share(&phone.id, vec![rig.share_file("a.bin", &pattern(60 * MB))])
        .await
        .unwrap();
    let id = rig.engine.list_transfers(None)[0].id.clone();
    let mut reply = phone.get(&format!("/api/files/{id}")).await;
    reply.chunk().await.unwrap();
    rig.engine.disconnect(&phone.id);
    let mut read = 0;
    let broken = loop {
        match tokio::time::timeout(Duration::from_secs(5), reply.chunk())
            .await
            .unwrap()
        {
            Ok(Some(part)) => read += part.len(),
            Ok(None) => break false,
            Err(_) => break true,
        }
    };
    assert!(broken && read < 60 * MB);
    assert_eq!(rig.engine.transfer(&id).unwrap().state, State::Cancelled);
}

#[tokio::test]
async fn a_folder_arrives_as_a_valid_zip() {
    let rig = Rig::new().await;
    let phone = rig.pair().await;
    let big = pattern(5 * MB);
    rig.share_file("Trip/été.txt", b"one");
    rig.share_file("Trip/sub/big.bin", &big);
    rig.share_file("Trip/empty", b"");
    let count = rig
        .engine
        .share(&phone.id, vec![rig.dir.path().join("shared/Trip")])
        .await
        .unwrap();
    assert_eq!(count, 3);
    let ids: Vec<_> = rig
        .engine
        .list_transfers(None)
        .into_iter()
        .map(|t| t.id)
        .collect();
    let bundle: Value = phone
        .post("/api/bundles", json!({ "ids": ids }))
        .await
        .json()
        .await
        .unwrap();
    let url = format!("/api/bundles/{}", bundle["id"].as_str().unwrap());
    let other = rig.pair().await;
    assert_eq!(other.get(&url).await.status(), 404);

    let bytes = phone.get(&url).await.bytes().await.unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut read = |name: &str| {
        let mut out = Vec::new();
        zip.by_name(name).unwrap().read_to_end(&mut out).unwrap();
        out
    };
    assert_eq!(read("Trip/été.txt"), b"one");
    assert_eq!(read("Trip/sub/big.bin"), big);
    assert_eq!(read("Trip/empty"), b"");
    for id in ids {
        rig.wait(&id, State::Sent).await;
    }
}

#[tokio::test]
async fn limits_on_simultaneous_downloads_do_not_block_the_queue() {
    let rig = Rig::new().await;
    let phone = rig.pair().await;
    let paths = (0..8)
        .map(|i| rig.share_file(&format!("{i}.bin"), &pattern(2 * MB)))
        .collect();
    rig.engine.share(&phone.id, paths).await.unwrap();
    let urls: Vec<_> = rig
        .engine
        .list_transfers(None)
        .iter()
        .map(|t| format!("/api/files/{}", t.id))
        .collect();
    let all = urls
        .iter()
        .map(|u| async { phone.get(u).await.bytes().await.unwrap().len() });
    let sizes = tokio::time::timeout(Duration::from_secs(20), futures_util::future::join_all(all));
    assert!(sizes.await.unwrap().into_iter().all(|s| s == 2 * MB));
}
