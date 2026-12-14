// In-memory portal double. No developer sessions, Keychain, or network.
use isideload::{
    SideloadError,
    dev::{
        certificates::{CertRequest, CertificatesApi, DevelopmentCertificate},
        developer_session::DeveloperSession,
        device_type::DeveloperDeviceType,
        teams::DeveloperTeam,
    },
    sideload::{builder::MaxCertsBehavior, cert_identity::CertificateIdentity},
    util::storage::InMemoryStorage,
};
use rootcause::prelude::*;
use serde_json::json;

#[derive(Clone, Copy)]
enum Scenario {
    LookupFailure,
    WriteFailure,
    DelayedListing,
    Limit,
}

struct Portal {
    scenario: Scenario,
    lists: usize,
    submissions: usize,
    revocations: usize,
}

impl Portal {
    fn new(scenario: Scenario) -> Self {
        Self {
            scenario,
            lists: 0,
            submissions: 0,
            revocations: 0,
        }
    }

    async fn request(&mut self, approve: bool) {
        let team = serde_json::from_value(json!({"teamId":"OMEGATEST1"})).unwrap();
        let behavior = MaxCertsBehavior::Prompt(move |_: Vec<DevelopmentCertificate>| async move {
            Ok(approve.then(|| vec!["chosen".to_owned()]))
        });
        let result = CertificateIdentity::retrieve(
            "Offline",
            "fixture@example.invalid",
            self,
            &team,
            &InMemoryStorage::new(),
            &behavior,
        )
        .await;
        assert!(result.is_err());
    }
}

#[async_trait::async_trait]
impl CertificatesApi for Portal {
    fn developer_session(&mut self) -> &mut DeveloperSession {
        panic!("unexpected use of an actual developer session")
    }

    async fn list_ios_certs(
        &mut self,
        _: &DeveloperTeam,
    ) -> Result<Vec<DevelopmentCertificate>, Report> {
        self.lists += 1;
        match self.scenario {
            Scenario::LookupFailure => bail!("fixture interrupted during lookup"),
            Scenario::Limit => Ok(vec![
                serde_json::from_value(json!({"serialNumber":"chosen"})).unwrap(),
            ]),
            Scenario::DelayedListing if self.lists >= 3 => {
                let mut cert: DevelopmentCertificate = serde_json::from_value(json!({
                    "certificateId":"fixture", "machineId":"fixture"
                }))
                .unwrap();
                // A listed but malformed cert must never trigger another write.
                cert.cert_content = Some(vec![1, 2, 3].into());
                Ok(vec![cert])
            }
            _ => Ok(Vec::new()),
        }
    }

    async fn submit_development_csr(
        &mut self,
        _: &DeveloperTeam,
        _: String,
        _: String,
        _: impl Into<Option<DeveloperDeviceType>> + Send,
    ) -> Result<CertRequest, Report> {
        self.submissions += 1;
        match self.scenario {
            Scenario::Limit => Err(SideloadError::DeveloperError(7460, "limit".to_owned()).into()),
            Scenario::DelayedListing => Ok(CertRequest {
                cert_request_id: "fixture".to_owned(),
            }),
            _ => bail!("fixture connection interrupted after write"),
        }
    }

    async fn revoke_development_cert(
        &mut self,
        _: &DeveloperTeam,
        serial: &str,
        _: impl Into<Option<DeveloperDeviceType>> + Send,
    ) -> Result<(), Report> {
        assert_eq!(serial, "chosen");
        self.revocations += 1;
        Ok(())
    }
}

#[tokio::test]
async fn inconclusive_lookup_does_not_submit() {
    let mut portal = Portal::new(Scenario::LookupFailure);
    portal.request(false).await;
    assert_eq!(
        (portal.lists, portal.submissions, portal.revocations),
        (1, 0, 0)
    );
}

#[tokio::test]
async fn uncertain_write_is_never_repeated() {
    let mut portal = Portal::new(Scenario::WriteFailure);
    portal.request(true).await;
    assert_eq!(
        (portal.lists, portal.submissions, portal.revocations),
        (1, 1, 0)
    );
}

#[tokio::test]
async fn pending_issuance_retries_only_the_listing() {
    let mut portal = Portal::new(Scenario::DelayedListing);
    portal.request(false).await;
    assert_eq!(
        (portal.lists, portal.submissions, portal.revocations),
        (3, 1, 0)
    );
}

#[tokio::test]
async fn cancellation_stops_at_the_limit() {
    let mut portal = Portal::new(Scenario::Limit);
    portal.request(false).await;
    assert_eq!((portal.submissions, portal.revocations), (1, 0));
}

#[tokio::test]
async fn one_approval_allows_just_one_more_request() {
    let mut portal = Portal::new(Scenario::Limit);
    portal.request(true).await;
    assert_eq!((portal.submissions, portal.revocations), (2, 1));
}
