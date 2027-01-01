mod common;

use common::{Rig, pattern, sha256};
use glide_core::{
    Event, Settings,
    settings::{Duplicates, Organise},
    transfers::State,
};
use reqwest::{Method, StatusCode};
use serde_json::Value;
use std::{fs, time::Duration};
use tokio::io::AsyncWriteExt;

const MB: usize = 1024 * 1024;

#[tokio::test]
async fn a_file_arrives_complete_and_checked() {
    let rig = Rig::new().await;
    let phone = rig.pair().await;
    let data = pattern(7 * MB + 123);
    let result = phone.upload("video.mov", &data).await;
    assert_eq!(
        (result.state.as_str(), result.verified),
        ("completed", true)
    );
    let path = rig.received().join("video.mov");
    assert_eq!(fs::read(&path).unwrap(), data);
    let modified = fs::metadata(&path).unwrap().modified().unwrap();
    assert_eq!(glide_core::util::to_ms(modified), 1_700_000_000_000);
    #[cfg(windows)]
    assert!(
        fs::read_to_string(format!("{}:Zone.Identifier", path.display()))
            .unwrap()
            .contains("ZoneId=3")
    );
    assert!(!rig.received().join(".glide-partial").exists());
}

#[tokio::test]
async fn many_files_at_once() {
    let rig = Rig::new().await;
    let (a, b) = (rig.pair().await, rig.pair().await);
    let data: Vec<_> = (0..12).map(|i| pattern(MB + i * 1000)).collect();
    let uploads = data.iter().enumerate().map(|(i, d)| {
        let phone = if i % 2 == 0 { &a } else { &b };
        async move { phone.upload(&format!("{i}.bin"), d).await }
    });
    for result in futures_util::future::join_all(uploads).await {
        assert!(result.verified);
    }
    for (i, d) in data.iter().enumerate() {
        assert_eq!(
            &fs::read(rig.received().join(format!("{i}.bin"))).unwrap(),
            d
        );
    }
}

#[tokio::test]
async fn unusual_names_and_empty_files() {
    let rig = Rig::new().await;
    let phone = rig.pair().await;
    phone.upload("été 写真 👍.txt", b"x").await;
    phone.upload("empty.txt", b"").await;
    assert_eq!(phone.upload("CON.txt", b"x").await.name, "_CON.txt");
    assert_eq!(phone.upload("a<b>:c?.txt", b"x").await.name, "a_b__c_.txt");
    phone.upload("Holiday/day 1/a.jpg", b"x").await;
    assert_eq!(
        rig.files(),
        [
            "Holiday/day 1/a.jpg",
            "_CON.txt",
            "a_b__c_.txt",
            "empty.txt",
            "été 写真 👍.txt"
        ]
    );
    for path in ["../evil.txt", "a/../../evil.txt", "..\\evil.txt", ""] {
        let status = phone.announce(&[(path, 1)]).await.status();
        assert!(status.is_client_error(), "{path}: {status}");
    }
}

#[tokio::test]
async fn duplicates_follow_the_setting() {
    let rig = Rig::new().await;
    let phone = rig.pair().await;
    let set = |duplicates| Settings {
        duplicates,
        ..rig.engine.settings()
    };
    phone.upload("a.txt", b"one").await;
    assert_eq!(phone.upload("a.txt", b"two").await.name, "a (1).txt");

    rig.engine
        .update_settings(set(Duplicates::Skip))
        .await
        .unwrap();
    let reply: Value = phone
        .announce(&[("a.txt", 3), ("a.txt", 4)])
        .await
        .json()
        .await
        .unwrap();
    assert_eq!(
        (&reply[0]["state"], &reply[1]["state"]),
        (&"skipped".into(), &"queued".into())
    );

    rig.engine
        .update_settings(set(Duplicates::Replace))
        .await
        .unwrap();
    phone.upload("a.txt", b"new").await;
    assert_eq!(fs::read(rig.received().join("a.txt")).unwrap(), b"new");
    assert_eq!(rig.files(), ["a (1).txt", "a.txt"]);
}

#[tokio::test]
async fn files_are_sorted_when_asked() {
    let rig = Rig::new().await;
    let phone = rig.pair().await;
    let settings = Settings {
        organise: Organise::Type,
        ..rig.engine.settings()
    };
    rig.engine.update_settings(settings).await.unwrap();
    for name in ["a.heic", "b.mp4", "c.pdf", "d.zip", "e.xyz"] {
        phone.upload(name, b"x").await;
    }
    assert_eq!(
        rig.files(),
        [
            "Archives/d.zip",
            "Documents/c.pdf",
            "Images/a.heic",
            "Other/e.xyz",
            "Videos/b.mp4"
        ]
    );
}

/// Sends a request that announces more than it delivers, then disconnects.
async fn break_off(phone: &common::Phone, id: &str, offset: u64, announced: usize, data: &[u8]) {
    let address = phone.origin.trim_start_matches("http://");
    let mut socket = tokio::net::TcpStream::connect(address).await.unwrap();
    let head = format!(
        "PUT /api/uploads/{id}?offset={offset} HTTP/1.1\r\nHost: {address}\r\nOrigin: {}\r\n\
         Cookie: {}\r\nx-glide-csrf: {}\r\nContent-Length: {announced}\r\n\r\n",
        phone.origin, phone.cookie, phone.csrf
    );
    socket.write_all(head.as_bytes()).await.unwrap();
    socket.write_all(data).await.unwrap();
    socket.flush().await.unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
}

#[tokio::test]
async fn an_interrupted_upload_continues_where_it_stopped() {
    let rig = Rig::new().await;
    let phone = rig.pair().await;
    let data = pattern(6 * MB);
    let (id, _) = phone.announce_one("big.bin", data.len()).await;
    break_off(&phone, &id, 0, data.len(), &data[..3 * MB + 500]).await;
    let stopped = rig.wait(&id, State::Interrupted).await;
    assert!(
        stopped.done >= 3 * MB as u64,
        "stored data is kept: {}",
        stopped.done
    );
    assert!(rig.files().iter().all(|f| f.ends_with(".part")));

    // The page was refreshed and the same file chosen again.
    let (again, received) = phone.announce_one("big.bin", data.len()).await;
    assert_eq!((&again, received), (&id, stopped.done));
    let wrong = phone.put(&id, 0, &data[..10]).await;
    assert_eq!(wrong.status(), StatusCode::CONFLICT);
    assert_eq!(wrong.json::<Value>().await.unwrap()["received"], received);
    assert_eq!(
        phone
            .put(&id, received, &data[received as usize..])
            .await
            .status(),
        200
    );
    assert_eq!(phone.complete(&id, Some(sha256(&data))).await.status(), 200);
    assert_eq!(fs::read(rig.received().join("big.bin")).unwrap(), data);
}

#[tokio::test]
async fn a_new_request_takes_over_from_a_dead_one() {
    let rig = Rig::new().await;
    let phone = rig.pair().await;
    let data = pattern(4 * MB);
    let (id, _) = phone.announce_one("a.bin", data.len()).await;
    let address = phone.origin.trim_start_matches("http://").to_string();
    let mut silent = tokio::net::TcpStream::connect(&address).await.unwrap();
    let head = format!(
        "PUT /api/uploads/{id}?offset=0 HTTP/1.1\r\nHost: {address}\r\nOrigin: {}\r\nCookie: {}\r\n\
         x-glide-csrf: {}\r\nContent-Length: {}\r\n\r\n",
        phone.origin,
        phone.cookie,
        phone.csrf,
        data.len()
    );
    silent.write_all(head.as_bytes()).await.unwrap();
    rig.wait(&id, State::Active).await;
    assert_eq!(phone.put(&id, 0, &data).await.status(), 200);
    assert_eq!(phone.complete(&id, None).await.status(), 200);
    assert_eq!(fs::read(rig.received().join("a.bin")).unwrap(), data);
}

#[tokio::test]
async fn pausing_and_resuming() {
    let rig = Rig::new().await;
    let phone = rig.pair().await;
    let data = pattern(2 * MB);
    let (id, _) = phone.announce_one("a.bin", data.len()).await;
    phone.put(&id, 0, &data[..MB]).await;
    rig.engine.pause_transfer(&id);
    assert_eq!(
        phone.put(&id, MB as u64, &data[MB..]).await.status(),
        StatusCode::LOCKED
    );
    rig.engine.resume_transfer(&id);
    assert_eq!(phone.put(&id, MB as u64, &data[MB..]).await.status(), 200);
    assert_eq!(phone.complete(&id, Some(sha256(&data))).await.status(), 200);
}

#[tokio::test]
async fn cancelling_removes_the_partial_file() {
    let rig = Rig::new().await;
    let phone = rig.pair().await;
    let (id, _) = phone.announce_one("a.bin", 2 * MB).await;
    phone.put(&id, 0, &pattern(MB)).await;
    assert_eq!(rig.files().len(), 1);
    let path = format!("/api/transfers/{id}/cancel");
    assert_eq!(
        phone
            .request(Method::POST, &path)
            .send()
            .await
            .unwrap()
            .status(),
        204
    );
    assert_eq!(
        phone.put(&id, MB as u64, b"x").await.status(),
        StatusCode::GONE
    );
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(rig.files().is_empty());
}

#[tokio::test]
async fn a_damaged_file_is_refused_and_can_be_sent_again() {
    let rig = Rig::new().await;
    let phone = rig.pair().await;
    let data = pattern(MB);
    let (id, _) = phone.announce_one("a.bin", data.len()).await;
    phone.put(&id, 0, &data).await;
    let reply = phone.complete(&id, Some(sha256(b"something else"))).await;
    assert_eq!(reply.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert!(rig.files().is_empty());
    rig.engine.retry_transfer(&id);
    assert_eq!(phone.put(&id, 0, &data).await.status(), 200);
    assert_eq!(phone.complete(&id, Some(sha256(&data))).await.status(), 200);
}

#[tokio::test]
async fn a_full_disk_is_noticed_before_sending() {
    let rig = Rig::with(|o| o.free_space = |_| Ok(100 * 1024 * 1024)).await;
    let phone = rig.pair().await;
    assert_eq!(
        phone.announce(&[("a", 50 * MB)]).await.status(),
        StatusCode::INSUFFICIENT_STORAGE
    );
    assert_eq!(phone.announce(&[("a", 20 * MB)]).await.status(), 200);
    // What was promised earlier counts too.
    assert_eq!(
        phone.announce(&[("b", 20 * MB)]).await.status(),
        StatusCode::INSUFFICIENT_STORAGE
    );
}

#[tokio::test]
async fn more_data_than_announced_is_refused() {
    let rig = Rig::new().await;
    let phone = rig.pair().await;
    let (id, _) = phone.announce_one("a", 10).await;
    assert_eq!(phone.put(&id, 0, &[0; 11]).await.status(), 400);
    assert_eq!(phone.put(&id, 5, &[0; 5]).await.status(), 409);
    assert_eq!(phone.put(&id, 0, &[0; 5]).await.status(), 200);
    assert_eq!(
        phone.complete(&id, None).await.status(),
        409,
        "not complete yet"
    );
}

#[tokio::test]
async fn devices_cannot_touch_each_others_uploads() {
    let rig = Rig::new().await;
    let (a, b) = (rig.pair().await, rig.pair().await);
    let (id, _) = a.announce_one("a", 10).await;
    assert_eq!(b.put(&id, 0, &[0; 10]).await.status(), 404);
    assert_eq!(b.complete(&id, None).await.status(), 404);
    let path = format!("/api/transfers/{id}/cancel");
    assert_eq!(
        b.request(Method::POST, &path)
            .send()
            .await
            .unwrap()
            .status(),
        404
    );
}

#[tokio::test]
async fn the_desktop_can_choose_a_folder_each_time() {
    let rig = Rig::new().await;
    let settings = Settings {
        ask_destination: true,
        ..rig.engine.settings()
    };
    rig.engine.update_settings(settings).await.unwrap();
    let phone = rig.pair().await;
    let mut events = rig.engine.subscribe();
    let (id, _) = phone.announce_one("a.txt", 2).await;
    assert_eq!(phone.put(&id, 0, b"hi").await.status(), StatusCode::LOCKED);
    let batch = loop {
        if let Event::AskDestination {
            batch,
            count: 1,
            size: 2,
            ..
        } = events.recv().await.unwrap().event
        {
            break batch;
        }
    };
    let chosen = rig.dir.path().join("elsewhere");
    rig.engine
        .choose_destination(&batch, Some(chosen.clone()))
        .await
        .unwrap();
    assert_eq!(phone.put(&id, 0, b"hi").await.status(), 200);
    assert_eq!(phone.complete(&id, None).await.status(), 200);
    assert_eq!(fs::read(chosen.join("a.txt")).unwrap(), b"hi");
}

#[tokio::test]
async fn closing_or_disconnecting_leaves_no_partial_files() {
    let rig = Rig::new().await;
    let (a, b) = (rig.pair().await, rig.pair().await);
    for phone in [&a, &b] {
        let (id, _) = phone.announce_one("a.bin", 2 * MB).await;
        phone.put(&id, 0, &pattern(MB)).await;
    }
    rig.engine.disconnect(&a.id);
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(rig.files().len(), 1);
    rig.engine.stop().await;
    assert!(rig.files().is_empty());
}

#[tokio::test]
async fn history_records_what_happened() {
    let rig = Rig::new().await;
    let phone = rig.pair().await;
    let done = phone.upload("a.txt", b"x").await;
    let entry = rig.engine.snapshot().history.remove(0);
    assert_eq!(
        (entry.id.as_str(), entry.state),
        (done.id.as_str(), State::Completed)
    );
    assert!(
        rig.engine
            .received_path(&done.id)
            .unwrap()
            .ends_with("a.txt")
    );
    // Clearing the list must not touch the file.
    rig.engine.clear_finished(None);
    rig.engine.clear_history(None);
    assert!(rig.engine.snapshot().history.is_empty());
    assert_eq!(rig.files(), ["a.txt"]);
}
