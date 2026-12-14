// Derived from iLoader's pairing.rs. Use only the selected USB device and the
// exact app ID returned by the active signing team. Never export a pairing file.
#[cfg(not(feature = "local-xcode"))]
use crate::account::storage;
use crate::{device::Device, error::Failure};
use idevice::{
    IdeviceService,
    afc::opcode::AfcFopenMode,
    house_arrest::HouseArrestClient,
    installation_proxy::InstallationProxyClient,
    lockdown::LockdownClient,
    remote_pairing::{RemotePairingLockdownService, RpPairingFile},
    usbmuxd::UsbmuxdConnection,
};
#[cfg(not(feature = "local-xcode"))]
use isideload::util::storage::SideloadingStorage;
use plist_macro::{plist, plist_to_xml_bytes};
use sha2::{Digest, Sha256};

const PATHS: [&str; 1] = ["ALTPairingFile.mobiledevicepairing"];

fn supports_remote(version: &str) -> bool {
    let mut parts = version.split('.');
    let mut parse = || {
        parts
            .next()
            .unwrap_or_default()
            .chars()
            .take_while(char::is_ascii_digit)
            .collect::<String>()
            .parse::<u32>()
            .unwrap_or_default()
    };
    (parse(), parse()) >= (17, 4)
}

pub async fn generate(device: &Device) -> Result<Vec<u8>, Failure> {
    let provider = &device.provider;
    crate::local_stage("pairRecord");
    let mut usb = UsbmuxdConnection::default()
        .await
        .map_err(|_| Failure::Missing)?;
    let mut record = usb
        .get_pair_record(&provider.udid)
        .await
        .map_err(|_| Failure::Trust)?;
    record.udid = Some(provider.udid.clone());
    crate::local_stage("lockdown");
    let mut lockdown = LockdownClient::connect(provider)
        .await
        .map_err(|_| Failure::Missing)?;
    lockdown
        .start_session(&record)
        .await
        .map_err(|_| Failure::Trust)?;
    crate::local_stage("wifiDebugging");
    lockdown
        .set_value(
            "EnableWifiDebugging",
            true.into(),
            Some("com.apple.mobile.wireless_lockdown"),
        )
        .await
        .map_err(|_| Failure::Pairing)?;

    // The transient Xcode helper should not request access to the installed
    // app's Keychain items each time the per-build digest changes.
    #[cfg(feature = "local-xcode")]
    let host = format!(
        "OmegaLoader-{}",
        &hex::encode(Sha256::digest(record.host_id.as_bytes()))[..8]
    );
    let xml = record.serialize().map_err(|_| Failure::Pairing)?;
    if !supports_remote(&device.version) {
        return Ok(xml);
    }
    let lockdown_plist =
        plist::Value::from_reader_xml(xml.as_slice()).map_err(|_| Failure::Pairing)?;

    // Use a consistent host label on reinstall, but negotiate fresh pairing so
    // an old or reset phone cannot inherit a stale remote pairing record.
    crate::local_stage("pairingHost");
    #[cfg(not(feature = "local-xcode"))]
    let host = {
        let key = format!(
            "host-{}",
            hex::encode(Sha256::digest(provider.udid.as_bytes()))
        );
        let host = if let Some(value) = storage().retrieve(&key).map_err(|_| Failure::Keychain)? {
            value
        } else {
            let value = format!(
                "OmegaLoader-{}",
                &uuid::Uuid::new_v4().simple().to_string()[..6]
            );
            storage()
                .store(&key, &value)
                .map_err(|_| Failure::Keychain)?;
            value
        };
        host
    };
    crate::local_stage("remotePairingService");
    let service = RemotePairingLockdownService::connect(provider)
        .await
        .map_err(|_| Failure::Pairing)?;
    let mut client = service.into_client(&host).map_err(|_| Failure::Pairing)?;
    let mut pairing = RpPairingFile::generate(&host);
    crate::local_stage("remotePairingApproval");
    client
        .connect(&mut pairing, async || "000000".to_string())
        .await
        .map_err(|_| Failure::Pairing)?;
    crate::local_stage("pairingRecord");
    let remote = plist::Value::from_reader_xml(pairing.to_bytes().as_slice())
        .map_err(|_| Failure::Pairing)?;
    let combined = plist!(dict { :< lockdown_plist, :< remote, });
    Ok(plist_to_xml_bytes(&combined))
}

pub async fn installed(device: &Device, bundle_id: &str) -> Result<(), Failure> {
    crate::local_stage("installedApp");
    let provider = &device.provider;
    let mut proxy = InstallationProxyClient::connect(provider)
        .await
        .map_err(|_| Failure::Transfer)?;
    let apps = proxy
        .get_apps(Some("User"), Some(vec![bundle_id.to_owned()]))
        .await
        .map_err(|_| Failure::Transfer)?;
    if !apps.contains_key(bundle_id) {
        return Err(Failure::Transfer);
    }
    Ok(())
}

pub async fn transfer(device: &Device, bundle_id: &str, pairing: &[u8]) -> Result<(), Failure> {
    installed(device, bundle_id).await?;
    crate::local_stage("houseArrest");
    let service = HouseArrestClient::connect(&device.provider)
        .await
        .map_err(|_| Failure::Transfer)?;
    crate::local_stage("documents");
    let mut documents = service
        .vend_documents(bundle_id.to_string())
        .await
        .map_err(|_| Failure::Transfer)?;
    for name in PATHS {
        let path = format!("/Documents/{name}");
        crate::local_stage("writePairing");
        let mut file = documents
            .open(&path, AfcFopenMode::Wr)
            .await
            .map_err(|_| Failure::Transfer)?;
        file.write_entire(pairing)
            .await
            .map_err(|_| Failure::Transfer)?;
        file.close().await.map_err(|_| Failure::Transfer)?;
        crate::local_stage("verifyPairing");
        let mut reader = documents
            .open(&path, AfcFopenMode::RdOnly)
            .await
            .map_err(|_| Failure::Transfer)?;
        let actual = reader.read_entire().await.map_err(|_| Failure::Transfer)?;
        reader.close().await.map_err(|_| Failure::Transfer)?;
        if actual != pairing {
            return Err(Failure::Transfer);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pairing_version_boundary() {
        assert!(!supports_remote("16.7.11"));
        assert!(!supports_remote("17.3.1"));
        assert!(supports_remote("17.4b1"));
        assert!(supports_remote("27.0"));
    }
    #[test]
    fn pairing_names_match_store_import() {
        assert!(PATHS.contains(&"ALTPairingFile.mobiledevicepairing"));
        assert!(PATHS.iter().all(|name| !name.contains('/')));
    }
}
