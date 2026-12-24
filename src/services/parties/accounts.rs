//! Accounts with services: which there are, what a pasted line says, and what hangs on a phone
//! number or email.

use uuid::Uuid;

use super::{logins_of, shown};
use crate::{
    errors::ApiError,
    models::party_accounts::{DependentAccount, DependentAccounts, LoginRole},
    parties::{
        accounts::contact_forms,
        privacy::exposure,
        recognise::{self as lines, Recognised},
        secrets,
        services::{self as known, AccountServices, IdKind},
    },
    services::knowledge::{bad_request, internal},
    utils::bounds::check_text,
    AppState,
};

/// Longest line to recognise; a payment code has a few hundred characters.
const MAX_LINE_CHARS: usize = 2000;

/// The services accounts can be with: all of them, or those a query names.
pub fn services(query: Option<&str>) -> AccountServices {
    let all = known::account_services();
    let query = query.map(str::trim).filter(|q| !q.is_empty());
    AccountServices {
        services: all
            .services
            .iter()
            .filter(|s| query.is_none_or(|q| s.matches(q)))
            .cloned()
            .collect(),
        ..all.clone()
    }
}

/// What a pasted link, payment code or line says about an account. Nothing is stored and no link
/// is opened.
pub fn recognise(text: &str) -> Result<Recognised, ApiError> {
    if !check_text(text, MAX_LINE_CHARS) {
        return Err(bad_request(format!(
            "At most {MAX_LINE_CHARS} characters can be recognised"
        )));
    }
    if let Some(secret) = secrets::find(text) {
        return Err(ApiError::SecretRefused {
            message: format!("The text holds {secret}, which is never stored here"),
        });
    }
    Ok(lines::recognise(text))
}

/// The accounts that are opened with a phone number or email, or known by it: what would be lost
/// with it. Accounts that are hidden are only counted unless `reveal`.
pub async fn accounts_opened_with(
    state: &AppState,
    user_id: Uuid,
    contact: Uuid,
    reveal: bool,
) -> Result<DependentAccounts, ApiError> {
    let failed = |e| internal("list the accounts", e);
    let stored = state.db.party_fact(user_id, contact).await;
    let stored = stored.map_err(failed)?.ok_or(ApiError::NotFound)?;
    if !matches!(stored.field.as_str(), "phone" | "email") {
        return Err(bad_request(
            "Only a phone number or an email opens accounts",
        ));
    }
    let forms = contact_forms(&stored.norm);
    let accounts = state
        .db
        .accounts_opened_with(user_id, contact, &forms)
        .await;
    let accounts = accounts.map_err(failed)?;
    let mut logins = logins_of(state, &accounts).await?;
    let mut found = DependentAccounts::default();
    for account in accounts {
        let logins = logins.remove(&account.id).unwrap_or_default();
        let here = logins.iter().filter(|l| l.fact_id == contact);
        let roles: Vec<LoginRole> = here.map(|l| l.role).collect();
        let service = account.service.as_deref().and_then(known::service);
        let identity = service.and_then(|s| s.identify(&account.value));
        let is_identifier = identity.is_some_and(|i| {
            matches!(i.kind, IdKind::Phone | IdKind::Email) && forms.contains(&i.norm)
        });
        // A bank account with the same digits does not hang on the phone number.
        if roles.is_empty() && !is_identifier {
            continue;
        }
        let kind = account.party().kind;
        if !reveal && !exposure(kind, &account.field, account.service.as_deref()).is_open() {
            found.hidden += 1;
            continue;
        }
        found.accounts.push(DependentAccount {
            account: shown(account, reveal, None, logins),
            roles,
            is_identifier,
        });
    }
    Ok(found)
}
