//! Reads, and never changes, Windows' network profile and firewall rules.

use super::diagnostics::{Firewall, NetworkProfile};
use windows::{
    Win32::{
        Foundation::VARIANT_TRUE,
        NetworkManagement::WindowsFirewall::{
            INetFwPolicy2, INetFwRule, NET_FW_ACTION_BLOCK, NET_FW_PROFILE_TYPE2,
            NET_FW_RULE_DIR_IN, NetFwPolicy2,
        },
        Networking::NetworkListManager::{
            INetworkListManager, NLM_NETWORK_CATEGORY_PUBLIC, NetworkListManager,
        },
        System::{
            Com::{
                CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
                IDispatch,
            },
            Ole::IEnumVARIANT,
            Variant::VARIANT,
        },
    },
    core::{Interface, Result},
};

/// Must run on a blocking thread: these are synchronous COM calls.
pub fn facts(adapter: Option<&str>) -> (Firewall, NetworkProfile) {
    let _com = Com::new();
    (
        firewall().unwrap_or(Firewall::Unknown),
        adapter
            .and_then(|id| profile(id).ok().flatten())
            .unwrap_or(NetworkProfile::Unknown),
    )
}

pub struct Com(bool);

impl Com {
    pub fn new() -> Self {
        Com(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok())
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

fn profile(adapter: &str) -> Result<Option<NetworkProfile>> {
    unsafe {
        let manager: INetworkListManager = CoCreateInstance(&NetworkListManager, None, CLSCTX_ALL)?;
        let connections = manager.GetNetworkConnections()?;
        loop {
            let mut item = [None];
            let mut fetched = 0;
            connections.Next(&mut item, Some(&mut fetched))?;
            let Some(connection) = item[0].take().filter(|_| fetched == 1) else {
                return Ok(None);
            };
            let id = format!("{:?}", connection.GetAdapterId()?);
            if adapter.trim_matches(['{', '}']).eq_ignore_ascii_case(&id) {
                let category = connection.GetNetwork()?.GetCategory()?;
                return Ok(Some(if category == NLM_NETWORK_CATEGORY_PUBLIC {
                    NetworkProfile::Public
                } else {
                    NetworkProfile::Private
                }));
            }
        }
    }
}

fn firewall() -> Result<Firewall> {
    let Ok(exe) = std::env::current_exe() else {
        return Ok(Firewall::Unknown);
    };
    let exe = exe.to_string_lossy().to_lowercase();
    unsafe {
        let policy: INetFwPolicy2 = CoCreateInstance(&NetFwPolicy2, None, CLSCTX_ALL)?;
        let active = policy.CurrentProfileTypes()?;
        // The value is a bit mask: domain 1, private 2, public 4.
        let on = [1, 2, 4].iter().filter(|p| active & **p != 0).any(|p| {
            policy
                .get_FirewallEnabled(NET_FW_PROFILE_TYPE2(*p))
                .is_ok_and(|v| v == VARIANT_TRUE)
        });
        if !on {
            return Ok(Firewall::Off);
        }
        let rules: IEnumVARIANT = policy.Rules()?._NewEnum()?.cast()?;
        let mut result = Firewall::NoRule;
        loop {
            let mut item = [VARIANT::default()];
            let mut fetched = 0;
            if rules.Next(&mut item, &mut fetched).is_err() || fetched == 0 {
                return Ok(result);
            }
            let Ok(rule) = IDispatch::try_from(&item[0]).and_then(|d| d.cast::<INetFwRule>())
            else {
                continue;
            };
            let matches = rule
                .ApplicationName()
                .is_ok_and(|name| name.to_string().to_lowercase() == exe)
                && rule.Direction()? == NET_FW_RULE_DIR_IN
                && rule.Enabled()? == VARIANT_TRUE
                && rule.Profiles()? & active != 0;
            if matches {
                if rule.Action()? == NET_FW_ACTION_BLOCK {
                    // Block rules win over allow rules in Windows.
                    return Ok(Firewall::Blocked);
                }
                result = Firewall::Allowed;
            }
        }
    }
}
