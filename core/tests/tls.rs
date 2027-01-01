//! Optional HTTPS with a certificate that belongs to the user.

mod common;

use common::Rig;
use glide_core::settings::Tls;
use std::{path::Path, sync::Arc};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};
use tokio_rustls::{TlsConnector, client::TlsStream, rustls};

const NAME: &str = "glide.test";

fn write_certificate(dir: &Path) -> (Tls, rustls::pki_types::CertificateDer<'static>) {
    let made = rcgen::generate_simple_self_signed([NAME.to_string()]).unwrap();
    let tls = Tls {
        enabled: true,
        automatic: false,
        hostname: NAME.into(),
        certificate: dir.join("cert.pem"),
        private_key: dir.join("key.pem"),
    };
    std::fs::write(&tls.certificate, made.cert.pem()).unwrap();
    std::fs::write(&tls.private_key, made.signing_key.serialize_pem()).unwrap();
    (tls, made.cert.der().clone())
}

#[allow(deprecated)]
async fn connect(
    port: u16,
    name: &'static str,
    trusted: Option<rustls::pki_types::CertificateDer<'static>>,
) -> std::io::Result<TlsStream<TcpStream>> {
    let mut roots = rustls::RootCertStore::empty();
    if let Some(certificate) = trusted {
        roots.add(certificate).unwrap();
    }
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_root_certificates(roots)
        .with_no_client_auth();
    let socket = TcpStream::connect(("127.0.0.1", port)).await?;
    TlsConnector::from(Arc::new(config))
        .connect(name.try_into().unwrap(), socket)
        .await
}

async fn get(mut stream: impl AsyncReadExt + AsyncWriteExt + Unpin, host: &str) -> String {
    let request = format!("GET / HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n");
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut reply = Vec::new();
    let _ = stream.read_to_end(&mut reply).await;
    String::from_utf8_lossy(&reply).into_owned()
}

#[tokio::test]
async fn a_trusted_certificate_gives_an_encrypted_address() {
    let rig = Rig::new().await;
    let (tls, certificate) = write_certificate(rig.dir.path());
    let mut settings = rig.engine.settings();
    settings.tls = tls;
    rig.engine.update_settings(settings).await.unwrap();

    let info = rig.engine.server_info();
    assert!(info.encrypted);
    let address = info.address.unwrap();
    let host = address.strip_prefix("https://").expect("an https address");
    let port: u16 = host.rsplit_once(':').unwrap().1.parse().unwrap();
    assert_eq!(host, format!("{NAME}:{port}"));
    let link = rig.engine.snapshot().pairing.unwrap().url;
    assert!(link.starts_with(&address));

    let plain = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    assert!(!get(plain, host).await.contains("HTTP/1.1 200"));

    let stream = match connect(port, NAME, Some(certificate.clone())).await {
        Ok(stream) => stream,
        // Seen with Avast: its web shield replaces the certificate with its own,
        // also within one computer. The unit test in `server` has no network in
        // between, and proves that this certificate is accepted.
        Err(error) if error.to_string().contains("UnknownIssuer") => {
            eprintln!("SKIPPED: a virus scanner intercepts HTTPS on this computer");
            return;
        }
        Err(error) => panic!("{error}"),
    };
    assert!(get(stream, host).await.starts_with("HTTP/1.1 200"));

    // The numeric address is not in the certificate, so it is not served.
    let stream = connect(port, NAME, Some(certificate.clone()))
        .await
        .unwrap();
    let numeric = format!("127.0.0.1:{port}");
    assert!(get(stream, &numeric).await.starts_with("HTTP/1.1 403"));

    assert!(connect(port, NAME, None).await.is_err(), "unknown issuer");
    assert!(
        connect(port, "other.test", Some(certificate))
            .await
            .is_err(),
        "wrong name"
    );
}

#[tokio::test]
async fn a_broken_certificate_never_falls_back_to_plain_http() {
    let rig = Rig::new().await;
    let (tls, _) = write_certificate(rig.dir.path());
    std::fs::write(&tls.private_key, "not a key").unwrap();
    let mut settings = rig.engine.settings();
    settings.tls = tls;
    let _ = rig.engine.update_settings(settings).await;
    let info = rig.engine.server_info();
    assert!(
        info.address.is_none_or(|a| !a.starts_with("http://")),
        "must not serve unencrypted"
    );
}
