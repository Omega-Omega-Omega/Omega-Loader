// Derived from iLoader's account.rs. The password and codes live only for this
// operation. Anisette state and the signing key use a dedicated macOS Keychain service.
use crate::{error::Failure, receive, send};
use isideload::{
    anisette::{
        AnisetteClientInfo,
        remote_v3::{ANISETTE_STATE_KEY, RemoteV3AnisetteProvider},
    },
    auth::apple_account::{AppleAccount, TwoFactorCallbackParams, TwoFactorCallbackResponse},
    dev::{
        certificates::DevelopmentCertificate, developer_session::DeveloperSession,
        teams::DeveloperTeam,
    },
    sideload::{
        SideloaderBuilder, TeamSelection,
        builder::{ExtensionsBehavior, ExtensionsBehaviorSelection, MaxCertsBehavior},
        sideloader::Sideloader,
    },
    util::{
        callbacks::{ExtensionsBehaviorCallbackBox, MaxCertsCallbackBox},
        keyring_storage::KeyringStorage,
        storage::SideloadingStorage,
    },
};
use serde::Deserialize;
use serde_json::json;

pub type Installer = Sideloader<MaxCertsCallbackBox, ExtensionsBehaviorCallbackBox>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub device: String,
    email: String,
    password: String,
    reset: bool,
}

#[derive(Deserialize)]
struct Answer {
    action: String,
    value: String,
}

pub fn storage() -> KeyringStorage {
    KeyringStorage::new("com.omega.loader".to_owned())
}

fn team_choice(teams: &Vec<DeveloperTeam>) -> Option<String> {
    let choices: Vec<_> = teams
        .iter()
        .map(|team| {
            json!({
                "id":team.team_id, "label":team.name.as_deref().unwrap_or("Developer Team")
            })
        })
        .collect();
    send(json!({"event":"team","choices":choices})).ok()?;
    let choice: Answer = receive().ok()?;
    teams
        .iter()
        .find(|team| choice.action == "team" && team.team_id == choice.value)
        .map(|team| team.team_id.clone())
}

// Only a live 7460 (development certificate limit) challenge opens this
// path. The UI can return one random ticket from the most recent challenge,
// never an arbitrary certificate serial or a list of certificates.
fn selected_serial(options: &[(String, String)], answer: Answer) -> Option<Vec<String>> {
    if answer.action != "confirmReplacement" {
        return None;
    }
    options
        .iter()
        .find(|(ticket, _)| *ticket == answer.value)
        .map(|(_, serial)| vec![serial.clone()])
}

fn at_certificate_limit(certs: Vec<DevelopmentCertificate>) -> Option<Vec<String>> {
    let mut options = Vec::new();
    let mut choices = Vec::new();
    for cert in certs {
        let Some(serial) = cert.serial_number.filter(|serial| !serial.is_empty()) else {
            continue;
        };
        let ticket = uuid::Uuid::new_v4().to_string();
        let name = cert
            .machine_name
            .or(cert.name)
            .unwrap_or_else(|| "Development".into());
        let suffix = serial
            .chars()
            .skip(serial.chars().count().saturating_sub(6))
            .collect::<String>();
        choices.push(json!({"id":ticket, "label":format!("{name}  ·  …{suffix}")}));
        options.push((ticket, serial));
    }
    if choices.is_empty() {
        return None;
    }
    send(json!({"event":"certificate","choices":choices})).ok()?;
    let target = selected_serial(&options, receive().ok()?);
    send(json!({"event":"installing"})).ok()?;
    target
}

fn verification(params: TwoFactorCallbackParams) -> Option<TwoFactorCallbackResponse> {
    let choices: Vec<_> = params
        .numbers
        .iter()
        .map(|n| {
            json!({
                "id":n.id.to_string(), "label":format!("Text ••{}", n.last_two_digits)
            })
        })
        .collect();
    send(
        json!({"event":"verify","unknown":params.unknown,"sms":params.sms,
        "retry":params.last_error.is_some(), "choices":choices}),
    )
    .ok()?;
    let answer: Answer = receive().ok()?;
    let res = match answer.action.as_str() {
        "code" if !params.unknown && valid_code(&answer.value) => {
            TwoFactorCallbackResponse::SubmitCode(answer.value)
        }
        "trusted" => TwoFactorCallbackResponse::SendToDevices,
        "sms"
            if params
                .numbers
                .iter()
                .any(|n| n.id.to_string() == answer.value) =>
        {
            TwoFactorCallbackResponse::SendSms(answer.value.parse().ok()?)
        }
        "resend" if !params.unknown => TwoFactorCallbackResponse::ResendCode,
        _ => return None,
    };
    send(json!({"event":"auth"})).ok()?;
    Some(res)
}

fn valid_code(value: &str) -> bool {
    value.len() == 6 && value.chars().all(|ch| ch.is_ascii_digit())
}

pub async fn login(request: Request) -> Result<Installer, Failure> {
    let email = request.email.trim().to_lowercase();
    if email.is_empty() || request.password.is_empty() {
        return Err(Failure::Apple);
    }
    if request.reset {
        storage()
            .delete(ANISETTE_STATE_KEY)
            .map_err(|_| Failure::Keychain)?;
    }
    let provider = RemoteV3AnisetteProvider::default_provider().map_err(|_| Failure::Anisette)?
        .set_serial_number("0".to_owned())
        .set_storage(Box::new(storage()))
        .set_client_info_override(Some(AnisetteClientInfo {
            client_info: "<MacBookPro17,1> <Mac OS X;27.2.1;26B131> <com.apple.AuthKit/1 (com.apple.akd/1.0)>".to_owned(),
            user_agent: "akd/1.0 CFNetwork/3896.200.61 Darwin/27.2.0".to_owned(),
        }))
        .set_url("https://mac-ani.jkcoxson.com");
    let mut account = AppleAccount::builder(&email)
        .anisette_provider(provider)
        .login(
            &request.password,
            |params: TwoFactorCallbackParams| async move {
                Ok(verification(params).unwrap_or(TwoFactorCallbackResponse::Abort))
            },
        )
        .await
        .map_err(|e| Failure::classify(e, Failure::Apple))?;
    drop(request);
    let session = DeveloperSession::from_account(&mut account)
        .await
        .map_err(|e| Failure::classify(e, Failure::Developer))?;

    let limit: MaxCertsCallbackBox =
        Box::new(|certs| Box::pin(async move { Ok(at_certificate_limit(certs)) }));
    Ok(SideloaderBuilder::new(session, email)
        .machine_name("Omega Loader".to_owned())
        .team_selection(TeamSelection::PromptOnce(team_choice))
        .storage(Box::new(storage()))
        .extensions_behavior(ExtensionsBehaviorSelection::Fixed(
            ExtensionsBehavior::ReuseMain,
        ))
        .max_certs_behavior(MaxCertsBehavior::Prompt(limit))
        .build())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn verification_is_exactly_six_ascii_digits() {
        assert!(valid_code("001234"));
        for value in ["12345", "1234567", "abc123", "１２３４５６"] {
            assert!(!valid_code(value));
        }
    }
    #[test]
    fn replacement_requires_an_explicit_matching_ticket() {
        let options = vec![(
            "opaque-ticket".to_string(),
            "only-this-certificate".to_string(),
        )];
        let reply = |action: &str, value: &str| Answer {
            action: action.into(),
            value: value.into(),
        };
        assert_eq!(
            selected_serial(&options, reply("confirmReplacement", "opaque-ticket")),
            Some(vec!["only-this-certificate".into()])
        );
        assert!(
            selected_serial(
                &options,
                reply("confirmReplacement", "only-this-certificate")
            )
            .is_none()
        );
        assert!(selected_serial(&options, reply("cancel", "opaque-ticket")).is_none());
        assert!(selected_serial(&options, reply("confirmReplacement", "")).is_none());
    }

    #[test]
    fn no_ipa_or_server_parameter() {
        for field in ["path", "ipa", "url", "server", "bundleID"] {
            let mut value = json!({"device":"x","email":"y","password":"z","reset":false});
            value[field] = "override".into();
            assert!(serde_json::from_value::<Request>(value).is_err());
        }
    }
}
