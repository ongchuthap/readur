//! Accounts of people and organisations with services: what is recorded beside the identifier.

use serde::{Deserialize, Serialize};
use ts_rs::TS;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::parties::PartyFact;

/// Whether an account is in use.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema, TS, schemars::JsonSchema,
)]
#[ts(export)]
#[serde(rename_all = "snake_case")]
pub enum AccountState {
    Active,
    RarelyUsed,
    Locked,
    /// Somebody else got in.
    Compromised,
    Closed,
    /// Kept in memory of its holder.
    Memorial,
}

/// The kind of second step an account asks for. Never the code itself.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema, TS, schemars::JsonSchema,
)]
#[ts(export)]
#[serde(rename_all = "snake_case")]
pub enum TwoFactor {
    None,
    Sms,
    App,
    HardwareKey,
    Passkey,
    Unknown,
}

/// What is to happen to an account after its holder's death.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema, TS, schemars::JsonSchema,
)]
#[ts(export)]
#[serde(rename_all = "snake_case")]
pub enum AfterDeath {
    Keep,
    Delete,
    HandOver,
    /// Save what is in it first.
    Download,
}

/// More about an account. Passwords, PINs, codes and keys are refused in every member.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema, TS, schemars::JsonSchema,
)]
#[ts(export, optional_fields)]
#[serde(default, deny_unknown_fields)]
pub struct AccountDetails {
    /// The name the account shows to others.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    /// Whose name it is in, as the bank or service writes it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub holder: Option<String>,
    /// A web address of it that cannot be built from the value: a short link, a QR code's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<AccountState>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub two_factor: Option<TwoFactor>,
    /// How to get back in, in a sentence: "through mother's SIM".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recovery_hint: Option<String>,
    /// Where the password is kept: "KeePass, Family, Zalo".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vault_ref: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub after_death: Option<AfterDeath>,
}

/// What a phone number or email does for an account.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Serialize,
    Deserialize,
    ToSchema,
    TS,
    schemars::JsonSchema,
)]
#[ts(export)]
#[serde(rename_all = "snake_case")]
pub enum LoginRole {
    Login,
    Recovery,
    SecondFactor,
}

impl LoginRole {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Login => "login",
            Self::Recovery => "recovery",
            Self::SecondFactor => "second_factor",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        [Self::Login, Self::Recovery, Self::SecondFactor]
            .into_iter()
            .find(|role| role.as_str() == value)
    }
}

/// A recorded phone number or email that opens an account.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema, TS, schemars::JsonSchema,
)]
#[ts(export)]
#[serde(deny_unknown_fields)]
pub struct Login {
    /// The phone or email fact.
    pub fact_id: Uuid,
    pub role: LoginRole,
}

/// The same, as shown with the account.
#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct AccountLogin {
    pub fact_id: Uuid,
    pub role: LoginRole,
    /// phone or email
    pub field: String,
    pub value: String,
}

/// An account that would be affected if a phone number or email were lost.
#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct DependentAccount {
    pub account: PartyFact,
    /// What the number or email does for it. Empty when it is only the identifier.
    pub roles: Vec<LoginRole>,
    /// The number or email is the account's own identifier, as with Zalo.
    pub is_identifier: bool,
}

/// What hangs on a phone number or email.
#[derive(Debug, Clone, Default, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct DependentAccounts {
    pub accounts: Vec<DependentAccount>,
    /// How many more there are that are hidden; `reveal=true` shows them.
    pub hidden: u32,
}

/// A line to recognise.
#[derive(Debug, Clone, Deserialize, ToSchema, TS)]
#[ts(export)]
#[serde(deny_unknown_fields)]
pub struct RecogniseText {
    /// A link, the text of a payment code, or a service's name beside a number or user name.
    pub text: String,
}

#[derive(Debug, Clone, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ServicesQuery {
    /// Only services with all of these words in one of their names. Accents do not matter.
    pub query: Option<String>,
}
