//! Talks to Let's Encrypt (RFC 8555) through a maintained library.

use super::{Step, duckdns::DuckDns};
use crate::{Error, Result};
use bytes::Bytes;
use http_body_util::BodyExt;
use instant_acme::{
    Account, AuthorizationStatus, BodyWrapper, BytesResponse, ChallengeType, HttpClient,
    Identifier, NewAccount, NewOrder, OrderStatus, RetryPolicy,
};
use std::{future::Future, pin::Pin, time::Duration};

pub struct Issued {
    pub chain: String,
    pub key: String,
}

const PATIENCE: RetryPolicy = RetryPolicy::new()
    .initial_delay(Duration::from_secs(1))
    .backoff(1.5)
    .timeout(Duration::from_secs(90));

struct Web(reqwest::Client);

type Answer = std::result::Result<BytesResponse, instant_acme::Error>;

impl HttpClient for Web {
    fn request(
        &self,
        request: http::Request<BodyWrapper<Bytes>>,
    ) -> Pin<Box<dyn Future<Output = Answer> + Send>> {
        let client = self.0.clone();
        Box::pin(async move {
            let other = |e: reqwest::Error| instant_acme::Error::Other(Box::new(e));
            let (parts, body) = request.into_parts();
            let body = match body.collect().await {
                Ok(body) => body.to_bytes(),
                Err(never) => match never {},
            };
            let request = http::Request::from_parts(parts, body);
            let request = reqwest::Request::try_from(request).map_err(other)?;
            let answer = client.execute(request).await.map_err(other)?;
            Ok(BytesResponse::from(http::Response::from(answer)))
        })
    }
}

fn explain(error: instant_acme::Error) -> Error {
    match error {
        instant_acme::Error::Other(_) => Error::NoInternet,
        instant_acme::Error::Api(problem)
            if problem
                .r#type
                .as_deref()
                .is_some_and(|t| t.ends_with(":rateLimited")) =>
        {
            Error::CertificateLimit
        }
        _ => Error::CertificateRefused,
    }
}

/// Uses the earlier account if there is one. Accounts are anonymous: no name
/// or email address is sent.
pub async fn account(
    client: reqwest::Client,
    directory: &str,
    earlier: Option<serde_json::Value>,
) -> Result<(Account, serde_json::Value)> {
    let builder = || Account::builder_with_http(Box::new(Web(client.clone())));
    if let Some(value) = earlier
        && let Ok(credentials) = serde_json::from_value(value.clone())
    {
        let account = builder()
            .from_credentials(credentials)
            .await
            .map_err(explain)?;
        return Ok((account, value));
    }
    let new = NewAccount {
        contact: &[],
        // The interface asks the user before it starts this.
        terms_of_service_agreed: true,
        only_return_existing: false,
    };
    let (account, credentials) = builder()
        .create(&new, directory.into(), None)
        .await
        .map_err(explain)?;
    let value = serde_json::to_value(credentials).map_err(|_| Error::CertificateRefused)?;
    Ok((account, value))
}

pub async fn obtain(
    account: &Account,
    name: &str,
    dns: &DuckDns,
    wait: Duration,
    step: &impl Fn(Step),
) -> Result<Issued> {
    step(Step::Proof);
    let result = order(account, name, dns, wait, step).await;
    let _ = dns.clear_proof().await;
    result
}

async fn order(
    account: &Account,
    name: &str,
    dns: &DuckDns,
    wait: Duration,
    step: &impl Fn(Step),
) -> Result<Issued> {
    let names = [Identifier::Dns(name.into())];
    let mut order = account
        .new_order(&NewOrder::new(&names))
        .await
        .map_err(explain)?;
    let mut proofs = order.authorizations();
    while let Some(proof) = proofs.next().await {
        let mut proof = proof.map_err(explain)?;
        match proof.status {
            AuthorizationStatus::Valid => continue,
            AuthorizationStatus::Pending => {}
            _ => return Err(Error::CertificateRefused),
        }
        let mut challenge = proof
            .challenge(ChallengeType::Dns01)
            .ok_or(Error::CertificateRefused)?;
        dns.set_proof(&challenge.key_authorization().dns_value())
            .await?;
        tokio::time::sleep(wait).await;
        challenge.set_ready().await.map_err(explain)?;
    }
    if order.poll_ready(&PATIENCE).await.map_err(explain)? != OrderStatus::Ready {
        return Err(Error::CertificateRefused);
    }

    step(Step::Issue);
    // The private key is made here and never leaves this computer.
    let key = rcgen::KeyPair::generate().map_err(|_| Error::Certificate)?;
    let mut request =
        rcgen::CertificateParams::new([name.to_string()]).map_err(|_| Error::Certificate)?;
    request.distinguished_name = rcgen::DistinguishedName::new();
    let request = request
        .serialize_request(&key)
        .map_err(|_| Error::Certificate)?;
    order.finalize_csr(request.der()).await.map_err(explain)?;
    let chain = order.poll_certificate(&PATIENCE).await.map_err(explain)?;
    Ok(Issued {
        chain,
        key: key.serialize_pem(),
    })
}
