// Treat all lower-level errors as private. Send only enumerated, actionable
// categories to the presentation layer, never request bodies or server text.
use idevice::IdeviceError;
use isideload::SideloadError;
use rootcause::Report;
use serde::Serialize;

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Failure {
    Payload,
    #[cfg(feature = "local-xcode")]
    Signature,
    #[cfg(feature = "local-xcode")]
    Profile,
    #[cfg(feature = "local-xcode")]
    SelectDevice,
    #[cfg(feature = "local-xcode")]
    DeviceProfile,
    Stopped,
    Missing,
    Unsupported,
    Trust,
    Pairing,
    Keychain,
    Apple,
    Locked,
    Anisette,
    Developer,
    ProfileGroup,
    Inspect,
    Downgrade,
    CertificateLimit,
    AppLimit,
    IdLimit,
    Install,
    Transfer,
}

impl Failure {
    pub fn classify(report: Report, fallback: Self) -> Self {
        for cause in report.iter_reports() {
            if cause.downcast_current_context::<keyring::Error>().is_some() {
                return Self::Keychain;
            }
            if let Some(err) = cause.downcast_current_context::<SideloadError>() {
                match err {
                    SideloadError::AuthWithMessage(-20209, _) => return Self::Locked,
                    SideloadError::AuthWithMessage(-45063, _) => return Self::Anisette,
                    SideloadError::AuthWithMessage(_, _) => return Self::Apple,
                    SideloadError::DeveloperError(_, message)
                        if message.contains("Maximum number of certificates") =>
                    {
                        return Self::CertificateLimit;
                    }
                    SideloadError::DeveloperError(_, _) => return Self::Developer,
                    SideloadError::IdeviceError(IdeviceError::ApplicationVerificationFailed(e))
                        if e.contains("maximum number of installed apps") =>
                    {
                        return Self::AppLimit;
                    }
                    _ => {}
                }
            }
            let detail = cause.to_string();
            if detail.contains("Missing Omega Store application group") {
                return Self::ProfileGroup;
            }
            if detail.contains("Not enough available app IDs") {
                return Self::IdLimit;
            }
            if detail.to_lowercase().contains("anisette") {
                return Self::Anisette;
            }
        }
        fallback
    }
}
