//! Finding the right network adapter and describing the running service.

pub mod diagnostics;
#[cfg(windows)]
mod windows_info;

use serde::Serialize;
use std::net::{IpAddr, Ipv4Addr};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum AdapterKind {
    Ethernet,
    Wifi,
    Vpn,
    Virtual,
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Adapter {
    /// Stable identifier from the operating system.
    pub id: String,
    pub name: String,
    pub description: String,
    pub kind: AdapterKind,
    /// IPv4 for now. `IpAddr` keeps the rest of the code ready for IPv6.
    pub ip: IpAddr,
    pub has_gateway: bool,
    pub is_default: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ServerStatus {
    Starting,
    Running,
    /// No usable network. Starts by itself when one appears.
    Offline,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerInfo {
    pub status: ServerStatus,
    pub adapter: Option<Adapter>,
    pub adapters: Vec<Adapter>,
    pub port: u16,
    /// Address without pairing token, for example `http://192.168.1.20:47800`.
    pub address: Option<String>,
    pub encrypted: bool,
    /// Whether the name in the address can be looked up here. `None` while that
    /// is unknown, and for addresses without a name.
    pub name_found: Option<bool>,
    pub error: Option<&'static str>,
}

impl Default for ServerInfo {
    fn default() -> Self {
        Self {
            status: ServerStatus::Starting,
            adapter: None,
            adapters: Vec::new(),
            port: 0,
            address: None,
            encrypted: false,
            name_found: None,
            error: None,
        }
    }
}

/// Every adapter that is up and has an IPv4 address, best candidate first.
pub fn adapters() -> Vec<Adapter> {
    let mut list: Vec<Adapter> = netdev::get_interfaces()
        .into_iter()
        .filter(|i| i.is_oper_up() && !i.is_loopback())
        .flat_map(|i| {
            let name = i.friendly_name.clone().unwrap_or_else(|| i.name.clone());
            let description = i.description.clone().unwrap_or_default();
            let wireless = matches!(i.if_type, netdev::prelude::InterfaceType::Wireless80211);
            let kind = classify(&name, &description, wireless, i.is_physical());
            let has_gateway = i.gateway.as_ref().is_some_and(|g| !g.ipv4.is_empty());
            i.ipv4_addrs()
                .into_iter()
                .filter(|ip| !ip.is_unspecified() && !ip.is_loopback())
                .map(|ip| Adapter {
                    id: i.name.clone(),
                    name: name.clone(),
                    description: description.clone(),
                    kind,
                    ip: IpAddr::V4(ip),
                    has_gateway,
                    is_default: i.default,
                })
                .collect::<Vec<_>>()
        })
        .collect();
    list.sort_by_key(|a| std::cmp::Reverse(score(a)));
    list
}

/// The adapter the user picked, or else the best one. A picked adapter that
/// is unavailable is not silently replaced by a virtual one.
pub fn select<'a>(adapters: &'a [Adapter], preferred: Option<&str>) -> Option<&'a Adapter> {
    preferred
        .and_then(|id| adapters.iter().find(|a| a.id == id))
        .or_else(|| adapters.iter().max_by_key(|a| score(a)))
}

/// Whether the service should stay where it is. Another adapter that looks
/// better is no reason to cut off devices that are connected through this one.
pub fn still_fits(current: &Adapter, adapters: &[Adapter], preferred: Option<&str>) -> bool {
    let present = |id: &str| adapters.iter().any(|a| a.id == id);
    adapters
        .iter()
        .any(|a| a.id == current.id && a.ip == current.ip)
        && preferred.is_none_or(|id| id == current.id || !present(id))
}

fn classify(name: &str, description: &str, wireless: bool, physical: bool) -> AdapterKind {
    let text = format!("{name} {description}").to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| text.contains(w));
    if has(&[
        "vpn",
        "wireguard",
        "tailscale",
        "zerotier",
        "openvpn",
        "tap-windows",
        "wintun",
        "nordlynx",
        "anyconnect",
        "fortinet",
        "globalprotect",
        "pangp",
        "hamachi",
        "mullvad",
        "proton",
        "warp",
    ]) {
        AdapterKind::Vpn
    } else if has(&[
        "hyper-v",
        "vethernet",
        "virtualbox",
        "vmware",
        "wsl",
        "docker",
        "virtual",
        "loopback",
        "bluetooth",
        "npcap",
    ]) {
        AdapterKind::Virtual
    } else if wireless {
        AdapterKind::Wifi
    } else if physical {
        AdapterKind::Ethernet
    } else {
        AdapterKind::Other
    }
}

fn score(a: &Adapter) -> i32 {
    let kind = match a.kind {
        AdapterKind::Ethernet | AdapterKind::Wifi => 100,
        AdapterKind::Other => 30,
        AdapterKind::Virtual => 10,
        AdapterKind::Vpn => 5,
    };
    let link_local = matches!(a.ip, IpAddr::V4(ip) if ip.is_link_local());
    let private = matches!(a.ip, IpAddr::V4(ip) if is_private(ip));
    kind + if a.has_gateway { 40 } else { 0 }
        + if a.is_default { 20 } else { 0 }
        + if private { 5 } else { 0 }
        - if link_local { 80 } else { 0 }
}

/// Private ranges, plus the shared range used by some providers.
pub fn is_private(ip: Ipv4Addr) -> bool {
    ip.is_private() || ip.is_link_local() || (ip.octets()[0] == 100 && ip.octets()[1] & 0xc0 == 64)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn adapter(
        name: &str,
        description: &str,
        ip: [u8; 4],
        wireless: bool,
        gateway: bool,
    ) -> Adapter {
        Adapter {
            id: name.into(),
            name: name.into(),
            description: description.into(),
            kind: classify(name, description, wireless, true),
            ip: IpAddr::V4(ip.into()),
            has_gateway: gateway,
            is_default: false,
        }
    }

    #[test]
    fn a_working_adapter_is_kept_until_it_is_gone_or_not_wanted() {
        let adapter = |id: &str, ip: [u8; 4], kind| Adapter {
            id: id.into(),
            name: id.into(),
            description: String::new(),
            kind,
            ip: ip.into(),
            has_gateway: true,
            is_default: true,
        };
        let wifi = adapter("wifi", [192, 168, 0, 5], AdapterKind::Wifi);
        let cable = adapter("cable", [192, 168, 0, 6], AdapterKind::Ethernet);
        let moved = adapter("wifi", [10, 0, 0, 5], AdapterKind::Wifi);
        let both = [cable.clone(), wifi.clone()];
        assert!(still_fits(&wifi, &both, None), "a better one appeared");
        assert!(still_fits(&wifi, &both, Some("wifi")));
        assert!(!still_fits(&wifi, &both, Some("cable")), "user's choice");
        assert!(still_fits(
            &wifi,
            std::slice::from_ref(&wifi),
            Some("cable")
        ));
        assert!(!still_fits(&wifi, &[moved], None), "new address");
        assert!(!still_fits(&wifi, &[cable], None), "gone");
        assert!(!still_fits(&wifi, &[], None));
    }

    #[test]
    fn prefers_physical_adapters() {
        let mut vpn = adapter("NordLynx", "NordLynx Tunnel", [10, 5, 0, 2], false, true);
        vpn.is_default = true;
        let list = [
            adapter(
                "vEthernet (WSL)",
                "Hyper-V Virtual Ethernet Adapter",
                [172, 30, 192, 1],
                false,
                true,
            ),
            vpn,
            adapter(
                "VMnet8",
                "VMware Virtual Ethernet Adapter",
                [192, 168, 80, 1],
                false,
                false,
            ),
            adapter("Wi-Fi", "Intel(R) Wi-Fi 6E", [192, 168, 1, 7], true, true),
        ];
        assert_eq!(select(&list, None).unwrap().name, "Wi-Fi");
    }

    #[test]
    fn a_network_without_gateway_still_works() {
        let list = [
            adapter("Wi-Fi", "Intel", [169, 254, 1, 1], true, false),
            adapter("Ethernet", "Realtek", [192, 168, 5, 2], false, false),
        ];
        assert_eq!(select(&list, None).unwrap().name, "Ethernet");
        assert!(select(&[], None).is_none());
    }

    #[test]
    fn respects_the_users_choice_until_it_disappears() {
        let list = [
            adapter("Ethernet", "Realtek", [192, 168, 5, 2], false, true),
            adapter(
                "VirtualBox",
                "VirtualBox Host-Only",
                [192, 168, 56, 1],
                false,
                false,
            ),
        ];
        assert_eq!(
            select(&list, Some("VirtualBox")).unwrap().name,
            "VirtualBox"
        );
        assert_eq!(select(&list, Some("gone")).unwrap().name, "Ethernet");
    }
}
