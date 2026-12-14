// Derived from iLoader's device.rs. Only the local Apple USB socket is used.
use crate::{error::Failure, send};
use idevice::{
    IdeviceService,
    lockdown::LockdownClient,
    provider::UsbmuxdProvider,
    usbmuxd::{Connection, UsbmuxdAddr, UsbmuxdConnection, UsbmuxdDevice},
};
use serde_json::json;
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
    let choices: Vec<_> = identified
        .into_iter()
        .filter(|d| supported(&d.version))
        .map(|d| json!({"id":d.token, "label":d.name, "version":d.version, "tablet":d.tablet}))
        .collect();
    send(json!({"event":"devices","choices":choices}))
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
    // Check local trust before asking Apple's sign-in service for anything.
    // Pairing and Wi-Fi debugging changes wait for successful sign-in.
    UsbmuxdConnection::default()
        .await
        .map_err(|_| Failure::Missing)?
        .get_pair_record(&info.provider.udid)
        .await
        .map_err(|_| Failure::Trust)?;
    Ok(info)
}

/// A cable reconnect can change the USB connection ID. A transfer retry
/// must still target the physical device from the completed installation.
pub async fn reconnect(original: &Device) -> Result<Device, Failure> {
    let device = cables()
        .await?
        .into_iter()
        .find(|d| d.udid == original.provider.udid)
        .ok_or(Failure::Missing)?;
    describe(device).await.ok_or(Failure::Missing)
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
