// Optional build of the Omega Loader engine for a single Xcode-signed IPA.
// The archive comes from a private descriptor, is matched against the digest
// built into this executable, then remains in private scratch space until exit.
use crate::{device, error::Failure, local_stage, pairing, send, sideload};
use isideload::sideload::install::install_app;
use plist::{Dictionary, Value};
use serde_json::json;
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, SystemTime},
};
use tokio::time::timeout;

const PIN: Option<&str> = option_env!("OMEGA_LOCAL_SHA256");
const GROUPS: &str = "com.apple.security.application-groups";
const TEAM_KEY: &str = "com.apple.developer.team-identifier";
const APP_KEY: &str = "application-identifier";
const LIMIT: u64 = 512 * 1024 * 1024;

struct Build {
    _stage: tempfile::TempDir,
    app: PathBuf,
    identifier: String,
    devices: Vec<String>,
    widget: bool,
    release: pairing::Release,
}

fn read_plist(path: &Path) -> Result<Dictionary, Failure> {
    plist::from_file(path).map_err(|_| Failure::Payload)
}

fn string<'a>(dictionary: &'a Dictionary, key: &str) -> Option<&'a str> {
    dictionary.get(key)?.as_string()
}

fn contains(dictionary: &Dictionary, key: &str, value: &str) -> bool {
    dictionary
        .get(key)
        .and_then(Value::as_array)
        .is_some_and(|values| values.iter().any(|v| v.as_string() == Some(value)))
}

fn identity(info: &Dictionary) -> Result<(&str, &str), Failure> {
    let identifier = string(info, "CFBundleIdentifier").ok_or(Failure::Payload)?;
    let team = identifier
        .strip_prefix("com.omega.store.")
        .ok_or(Failure::Payload)?;
    if team.len() != 10
        || !team
            .bytes()
            .all(|v| v.is_ascii_uppercase() || v.is_ascii_digit())
        || string(info, "CFBundleDisplayName") != Some("Omega Store")
        || string(info, "CFBundlePackageType") != Some("APPL")
        || info.get("UIFileSharingEnabled").and_then(Value::as_boolean) != Some(true)
    {
        return Err(Failure::Payload);
    }
    Ok((identifier, team))
}

// Exact identifiers and a single app group. A standalone build with no
// widget may omit groups when the provisioning profile grants none.
fn authorize(
    info: &Dictionary,
    entitlements: &Dictionary,
    profile: &Dictionary,
    leaf: &[u8],
    team: &str,
    identifier: &str,
    widget: bool,
) -> Result<Vec<String>, Failure> {
    let grants = profile
        .get("Entitlements")
        .and_then(Value::as_dictionary)
        .ok_or(Failure::Profile)?;
    let app_id = format!("{team}.{identifier}");
    if string(info, "CFBundleIdentifier") != Some(identifier)
        || !contains(profile, "TeamIdentifier", team)
        || !contains(profile, "Platform", "iOS")
        || profile
            .get("ExpirationDate")
            .and_then(Value::as_date)
            .is_none_or(|value| SystemTime::from(value) <= SystemTime::now())
        || !profile
            .get("DeveloperCertificates")
            .and_then(Value::as_array)
            .is_some_and(|certs| certs.iter().any(|c| c.as_data() == Some(leaf)))
        || [grants, entitlements]
            .iter()
            .any(|d| string(d, TEAM_KEY) != Some(team) || string(d, APP_KEY) != Some(&app_id))
    {
        return Err(Failure::Profile);
    }
    let group = format!("group.com.omega.store.{team}");
    let expected = Value::Array(vec![Value::String(group.clone())]);
    if entitlements.contains_key(GROUPS) || widget || info.contains_key("ALTAppGroups") {
        if entitlements.get(GROUPS) != Some(&expected)
            || !contains(grants, GROUPS, &group)
            || info.get("ALTAppGroups").is_some_and(|v| v != &expected)
        {
            return Err(Failure::ProfileGroup);
        }
    }
    let devices: Vec<_> = profile
        .get("ProvisionedDevices")
        .and_then(Value::as_array)
        .ok_or(Failure::DeviceProfile)?
        .iter()
        .filter_map(Value::as_string)
        .filter(|id| !id.is_empty())
        .map(str::to_owned)
        .collect();
    if devices.is_empty() {
        return Err(Failure::DeviceProfile);
    }
    Ok(devices)
}

fn verified_profile(
    path: &Path,
    info: &Dictionary,
    team: &str,
    identifier: &str,
    widget: bool,
) -> Result<Vec<String>, Failure> {
    if path.join("ALTCertificate.p12").exists() {
        return Err(Failure::Payload);
    }
    let requirement = format!(
        "=anchor apple generic and identifier \"{identifier}\" and certificate leaf[subject.OU] = \"{team}\""
    );
    let verified = Command::new("/usr/bin/codesign")
        .args(["--verify", "--strict", "--deep", "-R", &requirement])
        .arg(path)
        .output()
        .map_err(|_| Failure::Signature)?;
    if !verified.status.success() {
        return Err(Failure::Signature);
    }

    let certs = tempfile::tempdir().map_err(|_| Failure::Signature)?;
    let signature = Command::new("/usr/bin/codesign")
        .current_dir(certs.path())
        .args([
            "-d",
            "--entitlements",
            "-",
            "--xml",
            "--extract-certificates",
        ])
        .arg(path)
        .output()
        .map_err(|_| Failure::Signature)?;
    if !signature.status.success() {
        return Err(Failure::Signature);
    }
    let leaf = fs::read(certs.path().join("codesign0")).map_err(|_| Failure::Signature)?;
    let entitlements = plist::from_bytes(&signature.stdout).map_err(|_| Failure::Signature)?;
    let decoded = Command::new("/usr/bin/security")
        .args(["cms", "-D", "-i"])
        .arg(path.join("embedded.mobileprovision"))
        .output()
        .map_err(|_| Failure::Profile)?;
    if !decoded.status.success() {
        return Err(Failure::Profile);
    }
    let profile = plist::from_bytes(&decoded.stdout).map_err(|_| Failure::Profile)?;
    authorize(
        info,
        &entitlements,
        &profile,
        &leaf,
        team,
        identifier,
        widget,
    )
}

fn validate() -> Result<Build, Failure> {
    local_stage("pinnedArchive");
    if PIN.is_none() {
        return Err(Failure::Payload);
    }
    let mut data = Vec::new();
    let file = fs::File::open("/dev/fd/3").map_err(|_| Failure::Payload)?;
    if !file
        .metadata()
        .is_ok_and(|m| m.is_file() && m.len() <= LIMIT)
    {
        return Err(Failure::Payload);
    }
    file.take(LIMIT + 1)
        .read_to_end(&mut data)
        .map_err(|_| Failure::Payload)?;
    sideload::verify_digest(&data, PIN)?;
    local_stage("signedBundle");
    let (stage, app) = sideload::extract(&data)?;
    drop(data);
    if app.file_name().and_then(|v| v.to_str()) != Some("OmegaStore.app") {
        return Err(Failure::Payload);
    }
    let info = read_plist(&app.join("Info.plist"))?;
    let (identifier, team) = identity(&info)?;
    let plugins = app.join("PlugIns");
    let mut extensions = if plugins.exists() {
        fs::read_dir(&plugins)
            .map_err(|_| Failure::Payload)?
            .map(|entry| entry.map(|e| e.path()).map_err(|_| Failure::Payload))
            .collect::<Result<Vec<_>, _>>()?
    } else {
        Vec::new()
    };
    if extensions.len() > 1
        || extensions
            .iter()
            .any(|p| !p.is_dir() || p.extension().and_then(|v| v.to_str()) != Some("appex"))
    {
        return Err(Failure::Payload);
    }
    local_stage("storeSignature");
    let widget = !extensions.is_empty();
    let mut devices = verified_profile(&app, &info, team, identifier, widget)?;
    if let Some(extension) = extensions.pop() {
        local_stage("widgetSignature");
        let ext = read_plist(&extension.join("Info.plist"))?;
        let permitted = verified_profile(
            &extension,
            &ext,
            team,
            &format!("{identifier}.AltWidget"),
            true,
        )?;
        devices.retain(|d| permitted.contains(d));
        if devices.is_empty() {
            return Err(Failure::DeviceProfile);
        }
    }
    Ok(Build {
        _stage: stage,
        app,
        identifier: identifier.to_owned(),
        release: pairing::Release::parse(
            string(&info, "CFBundleShortVersionString").ok_or(Failure::Payload)?,
            string(&info, "CFBundleVersion").ok_or(Failure::Payload)?,
        )
        .ok_or(Failure::Payload)?,
        devices,
        widget,
    })
}

pub fn check() -> Result<(), Failure> {
    let build = validate()?;
    send(json!({"event":"ready", "widget":build.widget}))
}

pub async fn install(token: Option<&String>, mode: &str) -> Result<(), Failure> {
    let build = validate()?;
    local_stage("deviceProfile");
    let device = timeout(Duration::from_secs(12), async {
        let token = match token {
            Some(t) => t.clone(),
            None => device::sole_token().await?,
        };
        device::selected(&token).await
    })
    .await
    .map_err(|_| Failure::Missing)??;
    if !build.devices.contains(&device.provider.udid) {
        return Err(Failure::DeviceProfile);
    }
    if mode != "local-pair" {
        timeout(
            Duration::from_secs(15),
            pairing::allow_install(
                &device,
                &build.identifier,
                build.release,
                mode == "local-update",
            ),
        )
        .await
        .map_err(|_| Failure::Inspect)??;
        send(json!({"event":"installing"}))?;
        let last = std::sync::atomic::AtomicU64::new(0);
        timeout(
            Duration::from_secs(480),
            install_app(&device.provider, &build.app, |pct| {
                let bucket = pct / 10;
                if bucket > last.fetch_max(bucket, std::sync::atomic::Ordering::Relaxed) {
                    let _ = send(json!({"event":"progress", "percent":bucket * 10}));
                }
            }),
        )
        .await
        .map_err(|_| Failure::Install)?
        .map_err(|e| Failure::classify(e, Failure::Install))?;
        send(json!({"event":"installed"}))?;
    }
    let id = build.identifier.clone();
    let release = build.release;
    drop(build);
    let mut installed = false;
    for attempt in 0..3 {
        if attempt > 0 {
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
        if matches!(
            timeout(
                Duration::from_secs(15),
                pairing::installed(&device, &id, release)
            )
            .await,
            Ok(Ok(()))
        ) {
            installed = true;
            break;
        }
    }
    if !installed {
        return Err(Failure::Transfer);
    }
    if mode == "local-update" {
        return send(json!({"event":"done", "pairing":"unchanged"}));
    }
    send(json!({"event":"pair"}))?;
    let record = timeout(Duration::from_secs(150), pairing::generate(&device))
        .await
        .map_err(|_| Failure::Pairing)??;
    sideload::handoff(&device, &id, release, &record).await
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEAM: &str = "OMEGATEST1";
    const ID: &str = "com.omega.store.OMEGATEST1";
    const GROUP: &str = "group.com.omega.store.OMEGATEST1";
    const LEAF: &[u8] = b"public-fixture";

    fn fixture<const N: usize>(entries: [(String, Value); N]) -> Dictionary {
        Dictionary::from_iter(entries)
    }

    fn info() -> Dictionary {
        fixture([
            ("CFBundleIdentifier".into(), ID.into()),
            ("CFBundleDisplayName".into(), "Omega Store".into()),
            ("CFBundlePackageType".into(), "APPL".into()),
            ("UIFileSharingEnabled".into(), true.into()),
        ])
    }

    fn claims(group: bool) -> Dictionary {
        let mut claims = fixture([
            (TEAM_KEY.into(), TEAM.into()),
            (APP_KEY.into(), format!("{TEAM}.{ID}").into()),
        ]);
        if group {
            claims.insert(GROUPS.into(), Value::Array(vec![GROUP.into()]));
        }
        claims
    }

    fn profile(group: bool) -> Dictionary {
        fixture([
            ("Entitlements".into(), Value::Dictionary(claims(group))),
            ("TeamIdentifier".into(), Value::Array(vec![TEAM.into()])),
            ("Platform".into(), Value::Array(vec!["iOS".into()])),
            (
                "DeveloperCertificates".into(),
                Value::Array(vec![Value::Data(LEAF.to_vec())]),
            ),
            (
                "ProvisionedDevices".into(),
                Value::Array(vec!["test-device".into()]),
            ),
            (
                "ExpirationDate".into(),
                Value::Date((SystemTime::now() + Duration::from_secs(3600)).into()),
            ),
        ])
    }

    #[test]
    fn team_suffix_is_exact_and_required() {
        let mut info = info();
        assert_eq!(identity(&info), Ok((ID, TEAM)));
        for id in [
            "com.other.app.OMEGATEST1",
            "com.omega.store",
            "com.omega.store.BAD",
            "com.omega.store.OMEGATEST1.other",
            "com.omega.store.omegatest1",
        ] {
            info.insert("CFBundleIdentifier".into(), id.into());
            assert_eq!(identity(&info), Err(Failure::Payload));
        }
    }

    #[test]
    fn group_is_mandatory_for_widgets() {
        let check = |group, widget| {
            authorize(
                &info(),
                &claims(group),
                &profile(group),
                LEAF,
                TEAM,
                ID,
                widget,
            )
        };
        assert_eq!(check(true, true).unwrap(), vec!["test-device"]);
        assert_eq!(check(false, true), Err(Failure::ProfileGroup));
        assert!(check(false, false).is_ok());
        let mut claims = claims(true);
        claims.insert(
            GROUPS.into(),
            Value::Array(vec![GROUP.into(), "unrelated".into()]),
        );
        assert_eq!(
            authorize(&info(), &claims, &profile(true), LEAF, TEAM, ID, false),
            Err(Failure::ProfileGroup)
        );
    }

    #[test]
    fn profile_must_cover_signer_team_device_and_time() {
        let check = |p: &Dictionary, leaf: &[u8]| {
            authorize(&info(), &claims(true), p, leaf, TEAM, ID, true)
        };
        let mut p = profile(true);
        assert_eq!(check(&p, b"other"), Err(Failure::Profile));
        p.remove("ProvisionedDevices");
        assert_eq!(check(&p, LEAF), Err(Failure::DeviceProfile));
        p.insert(
            "ExpirationDate".into(),
            Value::Date(SystemTime::UNIX_EPOCH.into()),
        );
        assert_eq!(check(&p, LEAF), Err(Failure::Profile));
        let mut p = profile(true);
        p.insert("TeamIdentifier".into(), Value::Array(vec!["OTHER".into()]));
        assert_eq!(check(&p, LEAF), Err(Failure::Profile));
    }
}
