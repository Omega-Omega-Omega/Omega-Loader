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

/// Use the same numeric version ordering as Store's on-device updater.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct Release([u64; 4]);

impl Release {
    pub fn parse(version: &str, build: &str) -> Option<Self> {
        let mut fields = [0; 4];
        let number = |s: &str| {
            s.bytes()
                .all(|b| b.is_ascii_digit())
                .then(|| s.parse::<u64>().ok())
                .flatten()
        };
        for (index, part) in version.split('.').enumerate() {
            if index >= 3 {
                return None;
            }
            fields[index] = number(part)?;
        }
        fields[3] = number(build)?;
        (fields[3] != 0).then_some(Self(fields))
    }
}

fn verify_install(info: &plist::Value, bundle_id: &str) -> Result<Release, Failure> {
    let app = info.as_dictionary().ok_or(Failure::Transfer)?;
    let field = |key: &str| app.get(key).and_then(plist::Value::as_string);
    if field("CFBundleIdentifier") != Some(bundle_id) {
        return Err(Failure::Transfer);
    }
    Release::parse(
        field("CFBundleShortVersionString").ok_or(Failure::Transfer)?,
        field("CFBundleVersion").ok_or(Failure::Transfer)?,
    )
    .ok_or(Failure::Transfer)
}

async fn lookup(device: &Device, bundle_id: &str) -> Result<Option<Release>, Failure> {
    crate::local_stage("installedApp");
    let mut proxy = InstallationProxyClient::connect(&device.provider)
        .await
        .map_err(|_| Failure::Transfer)?;
    let apps = proxy
        .get_apps(Some("User"), Some(vec![bundle_id.to_owned()]))
        .await
        .map_err(|_| Failure::Transfer)?;
    apps.get(bundle_id)
        .map(|info| verify_install(info, bundle_id))
        .transpose()
}

pub async fn allow_install(
    device: &Device,
    bundle_id: &str,
    release: Release,
    update: bool,
) -> Result<(), Failure> {
    match lookup(device, bundle_id)
        .await
        .map_err(|_| Failure::Inspect)?
    {
        Some(installed) if installed > release => Err(Failure::Downgrade),
        None if update => Err(Failure::Inspect),
        _ => Ok(()),
    }
}

pub async fn installed(device: &Device, bundle_id: &str, expected: Release) -> Result<(), Failure> {
    if lookup(device, bundle_id).await? != Some(expected) {
        return Err(Failure::Transfer);
    }
    Ok(())
}

pub async fn transfer(device: &Device, bundle_id: &str, pairing: &[u8]) -> Result<(), Failure> {
    // The caller checked the exact signed identifier and build on this connection.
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
    fn verify_installed_build_before_pairing() {
        let id = "com.omega.store.TESTTEAM00";
        let info:plist::Value = plist!(dict { "CFBundleIdentifier":id, "CFBundleShortVersionString":"1.0", "CFBundleVersion":"12", }).into();
        assert_eq!(
            verify_install(&info, id).unwrap(),
            Release::parse("1.0.0", "12").unwrap()
        );
        assert!(verify_install(&info, "com.omega.store.OTHER").is_err());
        assert!(verify_install(&plist!(dict {"CFBundleIdentifier":id,}).into(), id).is_err());
    }
    #[test]
    fn compare_release_numerically_before_install() {
        let existing = Release::parse("1.0", "12").unwrap();
        assert!(existing > Release::parse("1", "9").unwrap());
        assert!(existing < Release::parse("1.0.1", "1").unwrap());
        assert!(Release::parse("1.10", "1").unwrap() > Release::parse("1.9.9", "12").unwrap());
        for (name, build) in [
            ("", "5"),
            ("1.2.3.4", "1"),
            ("1..2", "3"),
            ("1.0", "0"),
            ("1.0", "-1"),
            ("1.0", "a"),
        ] {
            assert!(Release::parse(name, build).is_none());
        }
    }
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
