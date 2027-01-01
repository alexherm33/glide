//! Facts for the troubleshooting screen. The interface turns them into advice.

use super::{AdapterKind, ServerInfo, ServerStatus};
use serde::Serialize;
use std::{net::SocketAddr, time::Duration};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum CheckStatus {
    Ok,
    Warning,
    Problem,
    /// Glide cannot know this from here.
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Check {
    pub id: &'static str,
    /// Selects the explanation, for example `blocked`.
    pub result: &'static str,
    pub status: CheckStatus,
    pub detail: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Firewall {
    Off,
    Allowed,
    Blocked,
    NoRule,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NetworkProfile {
    Public,
    Private,
    Unknown,
}

pub struct Facts {
    pub server: ServerInfo,
    pub reachable_locally: bool,
    /// Requests from other machines since the application started.
    pub remote_requests: u64,
    pub firewall: Firewall,
    pub profile: NetworkProfile,
    pub pairing_valid: bool,
}

pub async fn can_connect(address: SocketAddr) -> bool {
    let attempt = tokio::net::TcpStream::connect(address);
    matches!(
        tokio::time::timeout(Duration::from_secs(2), attempt).await,
        Ok(Ok(_))
    )
}

pub fn system_facts(server: &ServerInfo) -> (Firewall, NetworkProfile) {
    #[cfg(windows)]
    {
        super::windows_info::facts(server.adapter.as_ref().map(|a| a.id.as_str()))
    }
    #[cfg(not(windows))]
    {
        let _ = server;
        (Firewall::Unknown, NetworkProfile::Unknown)
    }
}

pub fn evaluate(facts: &Facts) -> Vec<Check> {
    use CheckStatus::*;
    let check = |id, result, status, detail| Check {
        id,
        result,
        status,
        detail,
    };
    let mut checks = Vec::new();

    let server = &facts.server;
    checks.push(match server.status {
        ServerStatus::Running if facts.reachable_locally => {
            check("service", "running", Ok, server.address.clone())
        }
        ServerStatus::Running => check("service", "unreachable", Problem, server.address.clone()),
        ServerStatus::Offline => check("service", "offline", Problem, None),
        _ if server.error.is_some_and(|e| e.contains("certificate")) => {
            check("service", "certificate", Problem, None)
        }
        _ => check("service", "failed", Problem, server.error.map(String::from)),
    });

    if let Some(adapter) = &server.adapter {
        let detail = Some(format!("{}: {}", adapter.name, adapter.ip));
        let link_local = adapter.ip.to_string().starts_with("169.254.");
        checks.push(match adapter.kind {
            _ if link_local => check("adapter", "no-address", Problem, detail),
            AdapterKind::Ethernet | AdapterKind::Wifi => check("adapter", "physical", Ok, detail),
            AdapterKind::Vpn => check("adapter", "vpn", Problem, detail),
            _ => check("adapter", "virtual", Warning, detail),
        });
    }

    match server.name_found {
        Some(true) => checks.push(check("name", "found", Ok, None)),
        Some(false) => checks.push(check("name", "missing", Problem, None)),
        None => {}
    }

    if let Some(vpn) = server.adapters.iter().find(|a| a.kind == AdapterKind::Vpn) {
        checks.push(check("vpn", "active", Warning, Some(vpn.name.clone())));
    }

    // Traffic that arrived is better evidence than any rule.
    checks.push(if facts.remote_requests > 0 {
        check("firewall", "reached", Ok, None)
    } else {
        match facts.firewall {
            Firewall::Blocked => check("firewall", "blocked", Problem, None),
            Firewall::NoRule => check("firewall", "no-rule", Warning, None),
            Firewall::Allowed => check("firewall", "allowed", Ok, None),
            Firewall::Off => check("firewall", "off", Ok, None),
            Firewall::Unknown => check("firewall", "unknown", Unknown, None),
        }
    });

    if facts.profile == NetworkProfile::Public {
        checks.push(check("profile", "public", Warning, None));
    }

    checks.push(if facts.remote_requests > 0 {
        check("phone", "reached", Ok, None)
    } else {
        check("phone", "never", Unknown, None)
    });

    if !facts.pairing_valid {
        checks.push(check("pairing", "expired", Warning, None));
    }
    checks
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts() -> Facts {
        Facts {
            server: ServerInfo {
                status: ServerStatus::Running,
                ..Default::default()
            },
            reachable_locally: true,
            remote_requests: 0,
            firewall: Firewall::NoRule,
            profile: NetworkProfile::Private,
            pairing_valid: true,
        }
    }

    fn result(facts: &Facts, id: &str) -> Option<&'static str> {
        evaluate(facts)
            .into_iter()
            .find(|c| c.id == id)
            .map(|c| c.result)
    }

    #[test]
    fn traffic_outweighs_firewall_rules() {
        let mut f = facts();
        f.firewall = Firewall::Blocked;
        assert_eq!(result(&f, "firewall"), Some("blocked"));
        f.remote_requests = 3;
        assert_eq!(result(&f, "firewall"), Some("reached"));
    }

    #[test]
    fn a_name_that_cannot_be_found_is_a_problem() {
        let mut f = facts();
        assert_eq!(result(&f, "name"), None);
        f.server.name_found = Some(false);
        assert_eq!(result(&f, "name"), Some("missing"));
        f.server.status = ServerStatus::Failed;
        f.server.error = Some("certificate-expired");
        assert_eq!(result(&f, "service"), Some("certificate"));
    }

    #[test]
    fn reports_only_relevant_problems() {
        let mut f = facts();
        assert_eq!(result(&f, "pairing"), None);
        assert_eq!(result(&f, "profile"), None);
        f.pairing_valid = false;
        f.profile = NetworkProfile::Public;
        assert_eq!(result(&f, "pairing"), Some("expired"));
        assert_eq!(result(&f, "profile"), Some("public"));
    }
}
