// Derived from iLoader's device.rs. Only the local Apple USB socket is used.
use crate::{error::Failure, send};
use idevice::{
    IdeviceService,
    lockdown::LockdownClient,
    provider::UsbmuxdProvider,
    usbmuxd::{Connection, UsbmuxdAddr, UsbmuxdConnection, UsbmuxdDevice},
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::time::Duration;
use tokio::time::timeout;

pub struct Device {
    pub name: String,
    pub version: String,
    pub tablet: bool,
    pub token: String,
    pub provider: UsbmuxdProvider,
}

async fn cables() -> Result<Vec<UsbmuxdDevice>, Failure> {
    let mut mux = UsbmuxdConnection::default()
        .await
        .map_err(|_| Failure::Missing)?;
    let all = mux.get_devices().await.map_err(|_| Failure::Missing)?;
    Ok(all
        .into_iter()
        .filter(|d| matches!(d.connection_type, Connection::Usb))
        .collect())
}

fn token(device: &UsbmuxdDevice) -> String {
    hex::encode(Sha256::digest(
        format!("{}:{}", device.device_id, device.udid).as_bytes(),
    ))
}

async fn describe(device: UsbmuxdDevice) -> Option<Device> {
    let provider = device.to_provider(UsbmuxdAddr::default(), "Omega Loader");
    let mut client = LockdownClient::connect(&provider).await.ok()?;
    let product = client.get_value(Some("ProductType"), None).await.ok()?;
    if !["iPhone", "iPad"]
        .iter()
        .any(|prefix| product.as_string().is_some_and(|v| v.starts_with(prefix)))
    {
        return None;
    }
    let name = client
        .get_value(Some("DeviceName"), None)
        .await
        .ok()?
        .as_string()?
        .to_owned();
    let version = client
        .get_value(Some("ProductVersion"), None)
        .await
        .ok()?
        .as_string()?
        .to_owned();
    Some(Device {
        name,
        version,
        tablet: product.as_string()?.starts_with("iPad"),
        token: token(&device),
        provider,
    })
}

fn supported(version: &str) -> bool {
    version
        .split('.')
        .next()
        .and_then(|s| s.parse::<u32>().ok())
        .is_some_and(|major| major >= 15)
}

pub async fn list() -> Result<(), Failure> {
    let devices = timeout(Duration::from_secs(5), cables())
        .await
        .map_err(|_| Failure::Missing)??;
    let requests = devices
        .into_iter()
        .map(|d| timeout(Duration::from_secs(4), describe(d)));
    let identified: Vec<_> = futures::future::join_all(requests)
        .await
        .into_iter()
        .filter_map(|result| result.ok().flatten())
        .collect();
    if !identified.is_empty() && !identified.iter().any(|d| supported(&d.version)) {
        return Err(Failure::Unsupported);
    }
    let supported: Vec<_> = identified
        .into_iter()
        .filter(|d| supported(&d.version))
        .collect();
    // A single candidate needs no picker. If several are available, never
    // pick one implicitly or start a trusted session before explicit selection.
    if let [device] = supported.as_slice() {
        return check(&device.token).await;
    }
    let choices: Vec<_> = supported.iter().map(choice).collect();
    send(json!({"event":"devices","choices":choices}))
}

fn choice(device: &Device) -> Value {
    json!({"id":device.token, "label":device.name, "version":device.version, "tablet":device.tablet})
}

pub async fn check(id: &str) -> Result<(), Failure> {
    send(json!({"event":"checkingDevice"}))?;
    let target = timeout(Duration::from_secs(10), selected(id))
        .await
        .map_err(|_| Failure::Missing)??;
    send(json!({"event":"checkedDevice","choices":[choice(&target)]}))
}

#[cfg(feature = "local-xcode")]
pub async fn sole_token() -> Result<String, Failure> {
    match cables().await?.as_slice() {
        [device] => Ok(token(device)),
        [] => Err(Failure::Missing),
        _ => Err(Failure::SelectDevice),
    }
}

pub async fn selected(id: &str) -> Result<Device, Failure> {
    let device = cables()
        .await?
        .into_iter()
        .find(|d| token(d) == id)
        .ok_or(Failure::Missing)?;
    let info = describe(device).await.ok_or(Failure::Trust)?;
    if !supported(&info.version) {
        return Err(Failure::Unsupported);
    }
    verify_trust(&info).await?;
    Ok(info)
}

// A stale record on the Mac is not proof that this device still trusts it.
// Negotiate a read-only session before showing the Apple Account form and
// recheck it on submission. No Wi-Fi debugging or account changes here.
async fn verify_trust(info: &Device) -> Result<(), Failure> {
    let record = UsbmuxdConnection::default()
        .await
        .map_err(|_| Failure::Missing)?
        .get_pair_record(&info.provider.udid)
        .await
        .map_err(|_| Failure::Trust)?;
    let mut session = LockdownClient::connect(&info.provider)
        .await
        .map_err(|_| Failure::Missing)?;
    session
        .start_session(&record)
        .await
        .map_err(|_| Failure::Trust)?;
    let _ = session.stop_session().await;
    Ok(())
}

/// A cable reconnect can change the USB connection ID. A transfer retry
/// must still target the physical device from the completed installation.
pub async fn reconnect(original: &Device) -> Result<Device, Failure> {
    let device = cables()
        .await?
        .into_iter()
        .find(|d| d.udid == original.provider.udid)
        .ok_or(Failure::Missing)?;
    let info = describe(device).await.ok_or(Failure::Missing)?;
    if !supported(&info.version) || info.tablet != original.tablet {
        return Err(Failure::Unsupported);
    }
    verify_trust(&info).await?;
    Ok(info)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn skips_unsupported_devices_before_sign_in() {
        assert!(!supported("14.8.1"));
        assert!(!supported(""));
        assert!(supported("15.0"));
        assert!(supported("27.1"));
    }
}
