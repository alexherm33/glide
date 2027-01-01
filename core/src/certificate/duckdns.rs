//! The free name service. See https://www.duckdns.org/spec.jsp.

use crate::{Error, Result};
use std::net::IpAddr;

pub struct DuckDns {
    client: reqwest::Client,
    url: String,
    /// Without `.duckdns.org`.
    label: String,
    token: String,
}

impl DuckDns {
    pub fn new(client: reqwest::Client, url: &str, name: &str, token: &str) -> Self {
        Self {
            client,
            url: url.into(),
            label: name.strip_suffix(super::DOMAIN).unwrap_or(name).into(),
            token: token.into(),
        }
    }

    pub async fn set_address(&self, address: IpAddr) -> Result<()> {
        self.call(&[("ip", &address.to_string())]).await
    }

    pub async fn clear_address(&self) -> Result<()> {
        self.call(&[("clear", "true")]).await
    }

    pub async fn set_proof(&self, value: &str) -> Result<()> {
        self.call(&[("txt", value)]).await
    }

    pub async fn clear_proof(&self) -> Result<()> {
        self.call(&[("txt", "done"), ("clear", "true")]).await
    }

    /// Errors are replaced at once: the original ones contain the address of
    /// the request, and with it the token.
    async fn call(&self, change: &[(&str, &str)]) -> Result<()> {
        let answer = self
            .client
            .get(&self.url)
            .query(&[("domains", &self.label), ("token", &self.token)])
            .query(change)
            .send()
            .await
            .map_err(|_| Error::NoInternet)?;
        if !answer.status().is_success() {
            return Err(Error::NoInternet);
        }
        let text = answer.text().await.map_err(|_| Error::NoInternet)?;
        match text.trim_start().starts_with("OK") {
            true => Ok(()),
            false => Err(Error::NameRefused),
        }
    }
}
