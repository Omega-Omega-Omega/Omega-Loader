// Replaces iLoader's public path / download commands with one pinned local IPA.
use crate::{account, device, error::Failure, pairing, receive, send};
use isideload::dev::app_ids::AppIdsApi;
use isideload::sideload::application::{Application, SpecialApp};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Cursor,
    path::{Path, PathBuf},
    time::Duration,
};
use tempfile::TempDir;
use tokio::time::timeout;

const IDENTIFIER: &str = "com.omega.store";
const EXPECTED_HASH: Option<&str> = option_env!("OMEGA_STORE_SHA256");

struct Payload {
    _staging: TempDir,
    app: PathBuf,
    version: String,
    build: String,
}

pub(crate) fn verify_digest(data: &[u8], expected: Option<&str>) -> Result<(), Failure> {
    let hash = hex::encode(Sha256::digest(data));
    if expected != Some(hash.as_str()) {
        return Err(Failure::Payload);
    }
    Ok(())
}

fn verify_identity(path: &Path) -> Result<(String, String), Failure> {
    let app = Application::new(path.to_path_buf()).map_err(|_| Failure::Payload)?;
    let info = &app.bundle.app_info;
    if app.bundle.bundle_identifier() != Some(IDENTIFIER)
        || app.get_special_app() != Some(SpecialApp::SideStore)
        || info.get("CFBundleDisplayName").and_then(|v| v.as_string()) != Some("Omega Store")
        || info.get("CFBundlePackageType").and_then(|v| v.as_string()) != Some("APPL")
        || info
            .get("UIFileSharingEnabled")
            .and_then(|v| v.as_boolean())
            != Some(true)
        || !app.bundle.app_extensions().iter().all(|ext| {
            ext.bundle_identifier()
                .is_some_and(|id| id.starts_with("com.omega.store."))
        })
    {
        return Err(Failure::Payload);
    }
    let executable = info
        .get("CFBundleExecutable")
        .and_then(|v| v.as_string())
        .ok_or(Failure::Payload)?;
    if executable.contains('/') || !path.join(executable).is_file() {
        return Err(Failure::Payload);
    }
    let read = |key: &str| {
        info.get(key)
            .and_then(|v| v.as_string())
            .filter(|value| !value.trim().is_empty())
            .map(str::to_string)
            .ok_or(Failure::Payload)
    };
    Ok((
        read("CFBundleShortVersionString")?,
        read("CFBundleVersion")?,
    ))
}

fn bundled() -> Result<Payload, Failure> {
    let exe = std::env::current_exe().map_err(|_| Failure::Payload)?;
    let ipa = exe
        .parent()
        .and_then(Path::parent)
        .ok_or(Failure::Payload)?
        .join("Resources/Omega-Store.ipa");
    let data = fs::read(ipa).map_err(|_| Failure::Payload)?;
    verify_digest(&data, EXPECTED_HASH)?;
    let (staging, app) = extract(&data)?;
    let (version, build) = verify_identity(&app)?;
    pairing::Release::parse(&version, &build).ok_or(Failure::Payload)?;
    Ok(Payload {
        _staging: staging,
        app,
        version,
        build,
    })
}

pub(crate) fn extract(data: &[u8]) -> Result<(TempDir, PathBuf), Failure> {
    let staging = tempfile::Builder::new()
        .prefix("OmegaLoader-")
        .tempdir()
        .map_err(|_| Failure::Payload)?;
    let mut archive = zip::ZipArchive::new(Cursor::new(data)).map_err(|_| Failure::Payload)?;
    archive
        .extract(staging.path())
        .map_err(|_| Failure::Payload)?;
    let mut apps = fs::read_dir(staging.path().join("Payload"))
        .map_err(|_| Failure::Payload)?
        .filter_map(|entry| entry.ok().map(|file| file.path()))
        .filter(|path| path.is_dir() && path.extension().is_some_and(|x| x == "app"));
    let app = apps.next().ok_or(Failure::Payload)?;
    if apps.next().is_some() {
        return Err(Failure::Payload);
    }
    Ok((staging, app))
}

// No USB, network or Keychain use. Runs at packaging and before the setup screen.
pub fn inspect() -> Result<(), Failure> {
    let payload = bundled()?;
    send(json!({"event":"ready","version":payload.version,"build":payload.build}))
}

// Store and its widget use a single registered App ID. This is distinct
// from an active app slot on the device. An update needs no new identifier.
fn check_app_id(reusing: bool, available: Option<i64>) -> Result<(), Failure> {
    if !reusing && available.is_some_and(|remaining| remaining <= 0) {
        return Err(Failure::IdLimit);
    }
    Ok(())
}

pub async fn install() -> Result<(), Failure> {
    let payload = bundled()?;
    let request = receive::<account::Request>()?;
    let token = request.device.clone();
    let device = timeout(Duration::from_secs(10), device::selected(&token))
        .await
        .map_err(|_| Failure::Missing)??;
    send(json!({"event":"auth"}))?;
    let mut installer = account::login(request).await?;
    let team = installer
        .get_team()
        .await
        .map_err(|e| Failure::classify(e, Failure::Developer))?;
    let bundle_id = format!("{IDENTIFIER}.{}", team.team_id);
    // Check the selected team's capacity before modifying Wi-Fi debugging,
    // registering the device, requesting a certificate or creating an App ID.
    send(json!({"event":"preparing"}))?;
    let ids = timeout(
        Duration::from_secs(30),
        installer.get_dev_session().list_app_ids(&team, None),
    )
    .await
    .map_err(|_| Failure::Developer)?
    .map_err(|e| Failure::classify(e, Failure::Developer))?;
    check_app_id(
        ids.app_ids.iter().any(|app| app.identifier == bundle_id),
        ids.available_quantity,
    )?;
    // Authentication may take long enough for a cable to be reconnected.
    // Resolve only the same hardware, even when another device is present.
    let device = timeout(Duration::from_secs(10), device::reconnect(&device))
        .await
        .map_err(|_| Failure::Missing)??;
    let release =
        pairing::Release::parse(&payload.version, &payload.build).ok_or(Failure::Payload)?;
    timeout(
        Duration::from_secs(15),
        pairing::allow_install(&device, &bundle_id, release, false),
    )
    .await
    .map_err(|_| Failure::Inspect)??;
    send(json!({"event":"pair"}))?;
    let record = timeout(Duration::from_secs(150), pairing::generate(&device))
        .await
        .map_err(|_| Failure::Pairing)??;
    send(json!({"event":"installing"}))?;
    let special = timeout(
        Duration::from_secs(480),
        installer.install_app(
            &device.provider,
            payload.app.clone(),
            false, // Omega Store does not require the increased memory capability.
            None::<fn(f32) -> std::future::Ready<()>>,
            Some(&record),
        ),
    )
    .await
    .map_err(|_| Failure::Install)?
    .map_err(|e| Failure::classify(e, Failure::Install))?;
    drop(payload);
    if special != Some(SpecialApp::SideStore) {
        return Err(Failure::Install);
    }
    handoff(&device, &bundle_id, release, &record).await
}

pub(crate) async fn handoff(
    device: &device::Device,
    bundle_id: &str,
    release: pairing::Release,
    record: &[u8],
) -> Result<(), Failure> {
    // Wait for the exact installed build to become visible. Retry only
    // read-only checks. A failed write needs an explicit retry from the user.
    loop {
        send(json!({"event":"transfer"}))?;
        for attempt in 0..3 {
            if attempt > 0 {
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
            let ready = timeout(Duration::from_secs(15), async {
                let current = device::reconnect(device).await?;
                pairing::installed(&current, bundle_id, release).await?;
                Ok::<_, Failure>(current)
            })
            .await;
            let Ok(Ok(current)) = ready else { continue };
            if matches!(
                timeout(
                    Duration::from_secs(20),
                    pairing::transfer(&current, bundle_id, record)
                )
                .await,
                Ok(Ok(()))
            ) {
                return send(json!({"event":"done"}));
            }
            break;
        }
        send(json!({"event":"retryTransfer"}))?;
        if receive::<String>()? != "retry" {
            return Err(Failure::Transfer);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn store_capacity_is_checked_before_provisioning() {
        assert!(check_app_id(true, Some(0)).is_ok());
        assert!(check_app_id(false, Some(1)).is_ok());
        assert!(check_app_id(false, None).is_ok()); // paid teams may not advertise a quota
        assert_eq!(check_app_id(false, Some(0)), Err(Failure::IdLimit));
        assert_eq!(check_app_id(false, Some(-1)), Err(Failure::IdLimit));
    }
    #[test]
    fn retains_full_byte_certificate_serials() {
        use isideload::sideload::cert_identity::CertificateIdentity;
        for (bytes, expected) in [
            (&[0x00, 0x0A][..], "0A"),
            (&[0x00, 0x12][..], "12"),
            (&[0x00, 0x00, 0x05, 0xFF][..], "05FF"),
            (&[0x00, 0x00][..], "00"),
        ] {
            assert_eq!(CertificateIdentity::format_serial(bytes), expected);
        }
    }

    #[test]
    fn signing_uses_only_the_store_group() {
        use isideload::sideload::sign::store_entitlements;
        use plist::{Dictionary, Value};
        let group = "com.apple.security.application-groups";
        let mut values = Dictionary::new();
        values.insert(
            "keychain-access-groups".into(),
            Value::Array(vec!["TEAM.*".into()]),
        );
        let memory = "com.apple.developer.kernel.increased-memory-limit";
        values.insert(memory.into(), true.into());
        assert!(store_entitlements(&mut values, "TEAM").is_err());
        values.insert(
            group.into(),
            Value::Array(vec![
                "group.other".into(),
                "group.com.omega.store.TEAM".into(),
            ]),
        );
        assert!(store_entitlements(&mut values, "OTHER").is_err());
        store_entitlements(&mut values, "TEAM").unwrap();
        assert!(values.get("keychain-access-groups").is_none());
        assert!(!values.contains_key(memory));
        assert_eq!(
            values.get(group),
            Some(&Value::Array(vec!["group.com.omega.store.TEAM".into()]))
        );
    }

    #[test]
    fn digest_fails_closed() {
        let hash = hex::encode(Sha256::digest(b"reference"));
        assert!(verify_digest(b"reference", Some(&hash)).is_ok());
        assert_eq!(
            verify_digest(b"different", Some(&hash)),
            Err(Failure::Payload)
        );
        assert_eq!(verify_digest(b"reference", None), Err(Failure::Payload));
    }
    #[test]
    fn match_store_and_handoff_only() {
        let temp = tempfile::tempdir().unwrap();
        fs::write(temp.path().join("OmegaStore"), b"binary fixture").unwrap();
        for (id, name, accept) in [
            ("com.omega.store", "Omega Store", true),
            ("com.omega.store.other", "Omega Store", false),
            ("com.SideStore.SideStore", "SideStore", false),
            ("com.omega.store", "Other", false),
        ] {
            plist::to_file_xml(temp.path().join("Info.plist"), &json!({
                "CFBundleIdentifier": id, "CFBundleDisplayName": name, "CFBundleName":"OmegaStore",
                "CFBundlePackageType":"APPL", "UIFileSharingEnabled":true,
                "CFBundleExecutable":"OmegaStore", "CFBundleShortVersionString":"1.0.0","CFBundleVersion":"11"
            })).unwrap();
            assert_eq!(verify_identity(temp.path()).is_ok(), accept);
        }
    }
}
