//! u0's tools for the simulators and emulators of the machine the
//! server runs on (`devices`), as the Devices tab has them: listed, their
//! screen read, and (asking you first, as every tool that acts does)
//! started, stopped, touched, swiped, scrolled, turned and typed into.

use base64::Engine as _;
use rmcp::{
    handler::server::wrapper::Parameters, model::ContentBlock, schemars, tool, tool_router,
};
use serde::{Deserialize, Serialize};

use super::{Tools, off, said};
use crate::{
    devices::{self, Act, Device},
    settings::{DeviceAccess, Settings},
};

#[derive(Serialize, Deserialize, schemars::JsonSchema)]
struct Named {
    /// The device, by its id as `list_devices` gives it.
    device: String,
}

#[derive(Serialize, Deserialize, schemars::JsonSchema)]
struct UseDevice {
    /// The device, by its id as `list_devices` gives it.
    device: String,
    /// What to do to it; a tap is in the pixels of its screen as
    /// `device_screen` shows it.
    #[serde(flatten)]
    act: Act,
}

/// The device here whose id is `id`, and how many run here now.
async fn found(id: String) -> Result<(Device, usize), String> {
    let (found, _) = off(devices::list).await?;
    let running = found.iter().filter(|d| d.running).count();
    let device = (found.into_iter().find(|d| d.id == id))
        .ok_or_else(|| format!("No device here is {id}: list_devices says which are"))?;
    Ok((device, running))
}

/// Why an agent may not start a device here, as the settings say
/// (Settings › Simulators & devices): starting is off, or as many run as
/// it lets.
fn may_start(settings: &Settings, running: usize) -> Result<(), String> {
    if !settings.local_simulators {
        return Err("Agents may not start devices here: Settings › Simulators & devices".into());
    }
    let most = usize::try_from(settings.max_simulators).unwrap_or(usize::MAX);
    if running >= most {
        return Err(format!(
            "{running} devices run here, as many as Settings › Simulators & devices lets agents start: stop one first"
        ));
    }
    Ok(())
}

impl Tools {
    /// The settings here, unless they say agents may not use devices or the
    /// caller is a read-only paired device.
    fn devices_allowed(&self) -> Result<Settings, String> {
        if matches!(
            self.caller(),
            Some(super::Caller::Device(crate::access::Scope::Read))
        ) {
            return Err(super::READS.into());
        }
        let settings = Settings::load(&self.shared.home).0;
        if settings.agent_devices == DeviceAccess::Off {
            return Err("Agents may not use devices here: Settings › Simulators & devices".into());
        }
        Ok(settings)
    }
}

#[tool_router(router = device_router, vis = "pub(super)")]
impl Tools {
    /// The iOS simulators and Android emulators where u0 runs: each
    /// one's id, name, whether it is Android and whether it runs; and what
    /// is missing to have any.
    #[tool]
    async fn list_devices(&self) -> Result<String, String> {
        let settings = self.devices_allowed()?;
        let simlock_pools = settings.simlock_pools;
        let (found, missing, pool_available) = off(move || {
            let (found, missing) = devices::list();
            let pool = simlock_pools
                && (std::env::var_os("SIMLOCK_SOCKET").is_some()
                    || which::which("simlock").is_ok());
            (found, missing, pool)
        })
        .await?;
        said(&serde_json::json!({
            "found": found,
            "missing": missing,
            "simlock_pools": simlock_pools,
            "pool_available": pool_available,
        }))
    }

    /// What a running device shows now, as a picture.
    #[tool]
    async fn device_screen(
        &self,
        Parameters(ask): Parameters<Named>,
    ) -> Result<ContentBlock, String> {
        self.devices_allowed()?;
        let (device, _) = found(ask.device).await?;
        let picture = off(move || devices::screen(&device)).await??;
        let kind = if picture.starts_with(b"\x89PNG") {
            "image/png"
        } else {
            "image/jpeg"
        };
        let data = base64::engine::general_purpose::STANDARD.encode(picture);
        Ok(ContentBlock::image(data, kind))
    }

    /// Start or stop a device; touch a point of its screen, hold it (a
    /// long press), swipe from one point to another, or scroll toward a
    /// side; turn it left or right; type into it, press its Home key (an
    /// Android one's Back or Recents), or set its appearance dark or light.
    #[tool]
    async fn use_device(&self, Parameters(ask): Parameters<UseDevice>) -> Result<String, String> {
        let settings = self.devices_allowed()?;
        self.session().ok_or(super::OUTSIDE)?;
        let (device, running) = found(ask.device.clone()).await?;
        if ask.act == Act::Start && !device.running {
            may_start(&settings, running)?;
        }
        let title = format!("Use the device {}", device.name);
        if settings.agent_devices != DeviceAccess::Allow {
            self.allowed("use_device", title, &ask).await?;
        }
        let act = ask.act;
        off(move || devices::act(&device, &act)).await??;
        Ok("Done.".into())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{
        super::{OUTSIDE, READS, tests::Client},
        *,
    };
    use crate::server::tests::server;

    #[test]
    fn an_agent_starts_a_device_only_where_starting_is_on_and_fewer_than_the_most_run() {
        let mut settings = Settings {
            max_simulators: 2,
            ..Settings::default()
        };
        assert!(may_start(&settings, 1).is_ok());
        assert!(
            may_start(&settings, 2)
                .unwrap_err()
                .contains("stop one first")
        );
        settings.local_simulators = false;
        assert!(may_start(&settings, 0).is_err());
    }

    #[test]
    fn use_device_refuses_read_only_devices_and_outside_callers_even_when_always_allowed() {
        let home = tempfile::tempdir().unwrap();
        let settings = json!({"enabled": [], "folders": [], "agent_devices": "allow"});
        std::fs::write(home.path().join("settings.json"), settings.to_string()).unwrap();
        let (srv, _said) = server(home.path());

        let mut outside = Client::new(home.path(), None);
        outside.call("use_device", &json!({"device": "sim-1", "act": "start"}));
        assert_eq!(outside.result(), (OUTSIDE.to_owned(), true));

        let ro_key = srv
            .shared
            .let_in(super::super::Caller::Device(crate::access::Scope::Read));
        let mut reader = Client::new(home.path(), Some(&ro_key));
        for (tool, args) in [
            ("list_devices", json!({})),
            ("device_screen", json!({"device": "sim-1"})),
            ("use_device", json!({"device": "sim-1", "act": "start"})),
        ] {
            reader.call(tool, &args);
            assert_eq!(reader.result(), (READS.to_owned(), true), "{tool}");
        }
    }
}
