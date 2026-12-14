// Offline rehearsal on a throwaway copy of the actual Omega Store IPA.
// The self-signed identity is local, ephemeral, and cannot authorize a device.
// No Keychain, provisioning profile, developer account, or USB calls.
use apple_codesign_quick::{BundleSigningSettings, RustCryptoCmsSigner, sign_bundle};
use isideload::sideload::{
    application::{Application, SpecialApp},
    cert_identity::CertificateIdentity,
    sign::store_entitlements,
};
use plist::{Dictionary, Value};
use rsa::{RsaPrivateKey, pkcs8::DecodePrivateKey};
use std::{fs, path::Path, process::Command};
use x509_cert::{Certificate, der::Decode};

const TEAM: &str = "OMEGATEST1";
const APP: &str = "com.omega.store.OMEGATEST1";
const GROUP: &str = "group.com.omega.store.OMEGATEST1";
const WIDGET: &str = "com.omega.store.OMEGATEST1.AltWidget";

fn openssl(dir: &Path, args: &[&str]) -> bool {
    Command::new("openssl")
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
        .status
        .success()
}

fn fixture(dir: &Path) -> CertificateIdentity {
    assert!(openssl(
        dir,
        &[
            "req",
            "-new",
            "-newkey",
            "rsa:2048",
            "-x509",
            "-nodes",
            "-subj",
            "/CN=Omega Loader Offline Fixture/OU=OMEGATEST1",
            "-addext",
            "keyUsage=critical,digitalSignature",
            "-addext",
            "extendedKeyUsage=codeSigning",
            "-addext",
            "basicConstraints=critical,CA:FALSE",
            "-days",
            "1",
            "-set_serial",
            "10",
            "-keyout",
            "fixture.pem",
            "-outform",
            "DER",
            "-out",
            "fixture.cer"
        ]
    ));
    assert!(openssl(
        dir,
        &[
            "pkcs8",
            "-topk8",
            "-nocrypt",
            "-in",
            "fixture.pem",
            "-outform",
            "DER",
            "-out",
            "fixture.der"
        ]
    ));
    CertificateIdentity {
        machine_id: "fixture-password".into(),
        machine_name: "Offline Fixture".into(),
        private_key: RsaPrivateKey::from_pkcs8_der(&fs::read(dir.join("fixture.der")).unwrap())
            .unwrap(),
        certificate: Certificate::from_der(&fs::read(dir.join("fixture.cer")).unwrap()).unwrap(),
    }
}

fn inspect(path: &Path, id: &str) {
    let info: Dictionary = plist::from_file(path.join("Info.plist")).unwrap();
    assert_eq!(info["CFBundleIdentifier"].as_string(), Some(id));
    assert_eq!(info["ALTAppGroups"], Value::Array(vec![GROUP.into()]));
    if id == APP {
        for families in ["CFBundleIcons", "CFBundleIcons~ipad"] {
            let icons = info[families].as_dictionary().unwrap();
            let primary = icons["CFBundlePrimaryIcon"].as_dictionary().unwrap();
            assert_eq!(primary["CFBundleIconName"].as_string(), Some("OmegaStore"));
        }
    }
    let result = Command::new("codesign")
        .args(["-d", "--entitlements", "-", "--xml"])
        .arg(path.join(info["CFBundleExecutable"].as_string().unwrap()))
        .output()
        .unwrap();
    assert!(
        result.status.success() && !result.stdout.is_empty(),
        "{id}: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    let values: Dictionary = plist::from_bytes(&result.stdout).unwrap();
    assert_eq!(
        values["com.apple.security.application-groups"],
        Value::Array(vec![GROUP.into()])
    );
    assert!(!values.contains_key("keychain-access-groups"));
    assert!(path.join("_CodeSignature/CodeResources").is_file());
    assert!(!path.join("embedded.mobileprovision").exists());
}

#[tokio::test]
#[ignore = "requires the built Store IPA, OpenSSL and Xcode"]
async fn actual_store_handoff() {
    let scratch = tempfile::tempdir().unwrap();
    let mut ipa =
        zip::ZipArchive::new(fs::File::open(std::env::var("OMEGA_TEST_IPA").unwrap()).unwrap())
            .unwrap();
    ipa.extract(scratch.path()).unwrap();
    let path = scratch.path().join("Payload/OmegaStore.app");
    let mut app = Application::new(path.clone()).unwrap();
    let special = app.get_special_app();
    assert_eq!(special, Some(SpecialApp::SideStore));
    assert_eq!(app.main_bundle_id().unwrap(), "com.omega.store");
    assert_eq!(app.bundle.app_extensions().len(), 1);
    let icon = fs::read(path.join("Assets.car")).unwrap();
    let locsim = fs::read(path.join("LocSim.omegapackage")).unwrap();
    let helper = fs::read(path.join("SideBackup.ipa")).unwrap();
    app.update_bundle_id("com.omega.store", APP).unwrap();
    let mut identity = fixture(scratch.path());
    let password = std::mem::take(&mut identity.machine_id);
    assert!(
        app.apply_special_app_behavior(&special, GROUP, &identity, None, None)
            .await
            .is_err()
    );
    assert!(!path.join("ALTCertificate.p12").exists());
    identity.machine_id = password;
    app.apply_special_app_behavior(&special, GROUP, &identity, None, None)
        .await
        .unwrap();
    app.bundle.write_info().unwrap();
    for ext in app.bundle.app_extensions() {
        ext.write_info().unwrap();
    }
    for framework in app.bundle.frameworks() {
        framework.write_info().unwrap();
    }
    assert_eq!(
        app.bundle.app_info["ALTCertificateID"].as_string(),
        Some("0A")
    );
    assert!(openssl(
        &path,
        &[
            "pkcs12",
            "-in",
            "ALTCertificate.p12",
            "-noout",
            "-passin",
            "pass:fixture-password"
        ]
    ));
    assert!(!openssl(
        &path,
        &[
            "pkcs12",
            "-in",
            "ALTCertificate.p12",
            "-noout",
            "-passin",
            "pass:incorrect"
        ]
    ));

    let mut values = Dictionary::new();
    values.insert(
        "com.apple.security.application-groups".into(),
        Value::Array(vec![GROUP.into()]),
    );
    values.insert(
        "keychain-access-groups".into(),
        Value::Array(vec!["OMEGATEST1.*".into()]),
    );
    values.insert(
        "application-identifier".into(),
        format!("{TEAM}.{APP}").into(),
    );
    store_entitlements(&mut values, TEAM).unwrap();
    let signer = RustCryptoCmsSigner::new(identity.private_key, identity.certificate, vec![]);
    let mut settings = BundleSigningSettings::new(TEAM, values.clone(), Some(&signer));
    settings
        .entitlements_by_bundle_id
        .insert(WIDGET.into(), values);
    sign_bundle(&path, &settings).unwrap();
    inspect(&path, APP);
    inspect(&app.bundle.app_extensions()[0].bundle_dir, WIDGET);
    assert!(fs::read(path.join("Assets.car")).unwrap() == icon);
    assert!(fs::read(path.join("LocSim.omegapackage")).unwrap() == locsim);
    assert!(fs::read(path.join("SideBackup.ipa")).unwrap() == helper);
}
