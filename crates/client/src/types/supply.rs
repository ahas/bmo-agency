//! People's and organisations' supply, credentials, login accounts, usage and rest.

use super::*;

/// A person's supply as the platform reads it: the person and the roads their own credentials serve.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonSupply {
  pub user: i64,
  /// `claude-code` where they hold a Claude account that is on, and the gateway roads of their keys that are on.
  pub roads: Vec<String>,
}

/// One of a person's own keys for a gateway road (docs/supply.md, 「What a person brings」).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonalSupplyKey {
  pub id: i64,
  /// `codex`, `deepseek` or `openrouter`.
  pub road: String,
  /// The secret's name in the person's space of the secret store; its value is never reported.
  pub secret: String,
  /// Its place among the person's keys of the road, from 1.
  pub place: i64,
  pub enabled: bool,
  /// epoch milliseconds
  pub refused_at: Option<i64>,
  /// epoch milliseconds
  pub added_at: i64,
}

/// The personal supply a caller reads: a person's own keys, or for the platform each person's roads.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonalSupplyPage {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub items: Option<Vec<PersonalSupplyKey>>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub people: Option<Vec<PersonSupply>>,
}

/// One meter a usage source answered (docs/usage-sources.md, 「The form」).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct UsageSourceMeter {
  pub name: String,
  /// How much was used.
  pub used: f64,
  /// The limit, where the source states one.
  pub limit: Option<f64>,
  /// What is left: as the source states it, else the limit less what was used, none where there is no limit.
  pub remaining: Option<f64>,
  /// What the figures count, as the source names it.
  pub unit: Option<String>,
  /// epoch seconds
  pub resets_at: Option<i64>,
}

/// One of a person's own usage sources with its last reading (docs/usage-sources.md).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct UsageSource {
  pub id: i64,
  pub name: String,
  pub url: String,
  /// The name of the secret in the person's space its key is read from; its value is never reported.
  pub secret: Option<String>,
  pub enabled: bool,
  /// epoch milliseconds
  pub added_at: i64,
  /// The last reading's meters, none before the first.
  pub meters: Vec<UsageSourceMeter>,
  /// epoch milliseconds
  pub read_at: Option<i64>,
  /// Why the last read failed, where it failed after the last reading.
  pub failure: Option<String>,
  /// epoch milliseconds
  pub failed_at: Option<i64>,
}

/// The signed-in person's own usage sources.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct UsageSourcePage {
  pub items: Vec<UsageSource>,
}

/// A usage source of the signed-in person's added.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct UsageSourceAsk {
  pub name: String,
  /// An http or https address answering the form.
  pub url: String,
  /// One plain secret name in the person's space whose key goes as a bearer token, or none.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub secret: Option<String>,
}

/// A change of one of the person's usage sources: any of its name, address, key and switch.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct UsageSourceChange {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub name: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub url: Option<String>,
  /// The secret's name; an empty name takes the key away.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub secret: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub enabled: Option<bool>,
}

/// A key of the signed-in person's added for a gateway road.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonalSupplyAsk {
  pub road: String,
  /// One plain file name in the person's space of the secret store.
  pub secret: String,
}

/// A change of one of the person's keys: any of its place, its secret and its switch.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonalSupplyChange {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub place: Option<i64>,
  /// One plain file name in the person's space of the secret store.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub secret: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub enabled: Option<bool>,
}

/// One item of an organisation unit's own supply: a key for a gateway road, or an Anthropic API key standing as a
/// Claude account of the unit's, `claude-code` its road.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OrganisationSupplyItem {
  /// `key-<n>` for a gateway key, `account-<id>` for a Claude account.
  pub id: String,
  pub road: String,
  /// The secret's name in the unit's space of the secret store; its value is never reported.
  pub secret: String,
  /// The Claude account's name, for an account.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub name: Option<String>,
  pub enabled: bool,
  /// epoch milliseconds: when its provider refused it, or the account was found waiting.
  pub refused_at: Option<i64>,
}

/// An organisation unit's own supply as its heads read it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OrganisationSupplyPage {
  pub unit: i64,
  /// Whether organisation supply stands open for the unit on the delegation chain.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub open: Option<bool>,
  pub items: Vec<OrganisationSupplyItem>,
}

/// A key of an organisation unit's added: a gateway road and a secret of the unit's space, or `claude-code` for an
/// Anthropic API key.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OrganisationSupplyAsk {
  pub road: String,
  /// One plain file name in the unit's space of the secret store.
  pub secret: String,
}

/// A change of one of an organisation unit's keys or accounts: its switch, an account's name, or both.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OrganisationSupplyChange {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub enabled: Option<bool>,
  /// A Claude account's name; a gateway key takes none.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub name: Option<String>,
}

/// The supply sources the signed-in person's delegation chain leaves open.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SupplySources {
  /// Their own login or key.
  pub personal: bool,
  /// Their organisation's own supply.
  pub organisation: bool,
  /// Whether a unit on their path holds supply of its own that is on.
  pub organisation_supply: bool,
  /// Whether their own login or key is all that can carry their runs.
  pub personal_only: bool,
  /// Whether they hold a login, a key or a local AI of their own that is on.
  pub own_supply: bool,
  /// Whether they may add a local AI of their own now: their chain allows it and they hold a PC of their own.
  #[serde(default)]
  pub local_ai: bool,
  /// Every provider the build carries as it stands for the person, closed ones named with what closed them.
  #[serde(default)]
  pub providers: Vec<SupplyProvider>,
}

/// Every credential a row's owner may name on a road (docs/supply.md, 「A road naming a credential」).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Credentials {
  /// Whose rows the read stands for: `none` for the deployment's own, `person` or `unit`.
  pub holder: String,
  /// The person, where the read stands for one.
  pub account: Option<i64>,
  /// The unit, where the read stands for one.
  pub unit: Option<i64>,
  /// The units whose credentials the holder may name: a person's path, nearest first, or the unit's own path.
  pub units: Vec<i64>,
  /// The sources the person's supply order holds now; null for the platform and a unit.
  pub order: Option<Vec<String>>,
  pub items: Vec<CredentialItem>,
}

/// One credential a road may name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CredentialItem {
  /// What a road names it by: a Claude account's id, or `key:<row>` for a gateway road's key.
  pub reference: String,
  /// The provider whose roads may name it.
  pub provider: String,
  /// `directory`, `token`, `endpoint` or `api-key` for a Claude account, `key` for a gateway road's key.
  pub kind: String,
  /// A Claude account's name; null for a key.
  pub name: Option<String>,
  /// Its place among its owner's credentials of its provider.
  pub place: i64,
  /// `open`, `off`, `refused` or `needs-login`.
  pub state: String,
  /// `none`, `person` or `unit`.
  pub owner: String,
  pub owner_account: Option<i64>,
  pub owner_unit: Option<i64>,
  /// The sentence a person's run on it is closed with, where their supply order does not hold its source.
  pub closed: Option<String>,
}

/// One provider the build carries, as a person's supply reads leave it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SupplyProvider {
  pub provider: String,
  /// null while its sources stand open for the person; `owner` where the owner's switch stands it off,
  /// `chain` where the person's chain holds `provider.<code>.offered` off.
  pub off: Option<String>,
  /// The link that closed it, where the chain did.
  pub from: Option<String>,
}

/// The declarations of one link, the platform's or a unit's (docs/role-agents.md, 「The agents an account is given」).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Declarations {
  /// `platform` or `unit:<id>`.
  pub link: String,
  /// Whether the caller writes this link's declarations.
  pub writable: bool,
  /// Each declaration, the oldest first, in the order people's seats are numbered by.
  pub items: Vec<RoleAgent>,
}

/// A declaration made: the unit declaring it, none for the platform's, its role, and the fields an agent's add takes;
/// or, for a service's own (`declaredBy`, the platform's own call alone), the `name` it is made under.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DeclarationAsk {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub unit: Option<i64>,
  pub role: String,
  /// the service bringing the declaration, which removes it; the declaration belongs to no link and needs `name`
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub declared_by: Option<String>,
  /// the declaration's key, kebab-case, which a service's declaration is made under; a link's is named by the service
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub name: Option<String>,
  #[serde(flatten)]
  pub fields: RoleAgentChange,
}

/// DeclarationSeatAsk: the account a service's declaration is given a seat for, or null for a run of no account.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DeclarationSeatAsk {
  #[serde(default)]
  pub owner_account: Option<i64>,
}

/// One model of a provider as the chain stands for a subject: whether a link withholds it, and the outermost
/// link naming it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WithheldModel {
  pub id: String,
  pub withheld: bool,
  pub from: Option<String>,
}

/// A provider's models as the chain stands for a subject.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WithheldProvider {
  pub provider: String,
  pub label: String,
  pub models: Vec<WithheldModel>,
}

/// The models the chain withholds for a unit or a person, every provider the build carries.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WithheldModels {
  /// `unit:<id>` or `person:<user>`.
  pub subject: String,
  pub providers: Vec<WithheldProvider>,
}

/// One provider's list of withheld models to judge: `{ withheld: [<model id>, …] }`, or null to follow above.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WithheldModelsAsk {
  pub provider: String,
  pub value: Option<Value>,
}

/// A judged list of withheld models, as the console writes it on its chain.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WithheldModelsJudged {
  pub value: Option<Value>,
}

/// The agents made for a person by their composition.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ComposedAgents {
  pub items: Vec<RoleAgent>,
}

/// What a person's off-boarding turned off.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OffBoarded {
  /// How many of their Claude accounts were turned off.
  pub accounts: i64,
  /// How many of their keys were turned off.
  pub keys: i64,
  /// How many of their local AIs were turned off.
  pub local_ais: i64,
  /// How many of their usage sources were turned off.
  #[serde(default)]
  pub usage_sources: i64,
}

/// What removing an owner or an organisation unit for good would take now, by kind, every kind present.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RemovalCounts {
  /// How many of each kind the removal would take.
  pub counts: BTreeMap<String, i64>,
}

/// What removing an owner or an organisation unit for good took, by kind, every kind present.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RemovalDone {
  /// How many of each kind the removal took.
  pub removed: BTreeMap<String, i64>,
}

/// The source of a road a supply test asks of: the person's own for a person's call, the platform's otherwise.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SupplyTestAsk {
  /// One of `claude-code`, `codex`, `deepseek`, `openrouter` and `registered`.
  pub road: String,
  /// The registration to test on `registered`, by its name or its key: the platform's for a platform's test, a
  /// local AI of the person's own for a person's.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub model: Option<String>,
  /// A local AI of the person's not saved yet, tried in place of `model` on `registered`.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub local: Option<LocalModelTried>,
}

/// One local AI of a person's own (docs/supply.md, 「A person's local AI」).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonalModel {
  /// The name the person gave it.
  pub name: String,
  /// Its registration's key on the registry's provider, `registered::<registration>`.
  pub model: String,
  /// The address as the person's PC reaches it.
  pub url: String,
  /// The model the server serves.
  pub model_name: String,
  /// The name of the person's secret its key is, or null.
  pub key_name: Option<String>,
  pub context_tokens: i64,
  pub enabled: bool,
  /// epoch seconds
  pub added_at: i64,
}

/// A person's own local AIs, and whether their chain lets them add one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonalModels {
  pub allowed: bool,
  pub items: Vec<PersonalModel>,
}

/// A local AI of the person's own made or changed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonalModelAsk {
  /// A plain http address ending in `/chat/completions`, as the person's PC reaches it.
  pub url: String,
  pub model_name: String,
  /// One plain name in the person's own space of the secret store, or null for no key.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub key_name: Option<String>,
  /// The window a run on it is told, within the registry's bounds; the policy's where none is named.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub context_tokens: Option<i64>,
}

/// One of the person's local AIs turned on or off.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonalModelChange {
  pub enabled: bool,
}

/// Whether a source of a road answers now, and where it does not, why.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SupplyTested {
  pub road: String,
  /// Whether the source answers now.
  pub ok: bool,
  /// Why it does not, the kebab-case code — `off`, `no-source`, `login-needed`, `not-ready`, `refused`,
  /// `failed`, `withheld`, `no-pc` or `unreachable` — or null where it does.
  pub reason_code: Option<String>,
  /// Why it does not, the English sentence, or null where it does.
  pub reason: Option<String>,
}

/// The agent serving the chat now: the provider its road answers on, the login it walks to where the
/// provider holds logins, and that slot's two headline windows and balance.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct FallbackActive {
  pub provider: String,
  pub account: Option<String>,
  /// The login's name, or the provider's label where it holds none.
  pub account_name: String,
  /// How many logins are on, where the provider holds logins; 0 otherwise.
  pub accounts: i64,
  pub session: Option<UsageWindow>,
  pub week: Option<UsageWindow>,
  /// What the slot has left, where its provider or its endpoint account offers a balance.
  pub balance: Option<Balance>,
}

/// One Claude account as the fallback's view shows it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct FallbackAccount {
  pub id: String,
  pub name: String,
  pub place: i64,
  pub enabled: bool,
  /// One of `directory`, `token`, `endpoint` or `api-key`.
  pub credential_kind: String,
  pub credential_path: String,
  pub endpoint_url: Option<String>,
  /// An endpoint account's key file or an `api-key` account's secret. Its content is never reported.
  pub key_file: Option<String>,
  pub models: Option<EndpointModels>,
  pub base_prompt: Option<String>,
  /// The person it belongs to, or null for the deployment's own.
  #[serde(default)]
  pub user_id: Option<i64>,
  /// The organisation unit it belongs to in place of a person, where one does.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub unit_id: Option<i64>,
  /// The node a person's login stands on, or null.
  #[serde(default)]
  pub node: Option<String>,
  /// The workspace an `api-key` account's requests are spent in, or null.
  #[serde(default)]
  pub workspace: Option<String>,
  /// How many roads of supervisors and agents name it.
  #[serde(default)]
  pub roads: i64,
  /// One of `none` (no login held on this machine), `standing`, `ending` or `gone`.
  pub login: String,
  /// The command that signs the login in again on this machine, or null where no login is held.
  #[serde(default)]
  pub login_command: Option<String>,
  /// epoch seconds
  pub login_ends_at: Option<i64>,
  /// The account's token for the work nodes where it is gone, never made or near its end, else null.
  #[serde(default)]
  pub node_token: Option<NodeTokenNotice>,
  /// The command that makes its token for the work nodes, or null for an account that has none.
  #[serde(default)]
  pub node_token_command: Option<String>,
  /// When the token kept apart for the work nodes ends, in epoch seconds, or null where none is held.
  #[serde(default)]
  pub node_token_ends_at: Option<i64>,
  /// Whether its runs here go out on its token for the work nodes now, its login here having ended, waiting
  /// for a person or near its end (docs/cache-fallback.md, 「A directory account carries on by its token」).
  #[serde(default)]
  pub on_token: bool,
  /// epoch seconds
  pub rest_until: Option<i64>,
  pub session: Option<UsageWindow>,
  pub week: Option<UsageWindow>,
  pub balance: Option<Balance>,
}

/// An account's token for the work nodes where there is something to tell of it (docs/work-nodes.md, 「The
/// logins on a node」).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct NodeTokenNotice {
  /// One of `gone`, `missing` or `ending`.
  pub stands: String,
  /// epoch seconds, or null where no end is read.
  pub ends_at: Option<i64>,
}

/// What a paid account has left, as its balance reader last read it (docs/usage-windows.md, 「Balances」).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Balance {
  pub amount: f64,
  pub currency: String,
  /// epoch seconds
  pub seen_at: i64,
  /// The request allowance read with it, or null where the provider states none.
  pub requests: Option<Requests>,
}

/// A request allowance as a provider states it (docs/usage-windows.md, 「Balances」): how many requests of the
/// day are used, the day's ceiling and how many are left.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Requests {
  pub used: i64,
  pub limit: i64,
  pub left: i64,
  /// What the allowance covers, a kebab-case word a screen words it by, or null where it covers every request.
  pub scope: Option<String>,
}

/// One usage window of a slot as the usage-window store holds it (docs/usage-windows.md).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct UsageWindow {
  pub name: String,
  /// The login the slot is kept under, none on a provider that holds no logins.
  pub account: Option<String>,
  /// The provider the window was read of.
  pub mode: String,
  /// The share of the limit used, 0 to 1.
  pub utilization: f64,
  /// epoch seconds
  pub resets_at: Option<i64>,
  /// epoch seconds: when the reading it came in was seen.
  pub seen_at: i64,
  pub duration_minutes: Option<i64>,
  pub limit_name: Option<String>,
}

/// Account:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Account {
  pub id: String,
  pub provider: String,
  /// The user it belongs to, as `userId` names it.
  pub user_name: Option<i64>,
  pub held: bool,
  pub home: Option<String>,
  /// The usage a report named, on the report's answer; null on the list.
  pub window: Value,
  /// The account's session window, none where it holds none: an endpoint account never does.
  #[serde(default)]
  pub session: Option<UsageWindow>,
  /// The account's week window, none where it holds none.
  #[serde(default)]
  pub week: Option<UsageWindow>,
  /// What an endpoint account has left, where its endpoint's provider offers a balance.
  #[serde(default)]
  pub balance: Option<Balance>,
  /// epoch milliseconds
  pub rest_until: Option<i64>,
  /// One of `directory`, `token`, `endpoint` or `api-key`.
  pub credential_kind: Option<String>,
  /// An endpoint account's base URL.
  pub endpoint_url: Option<String>,
  /// An endpoint account's key file or an `api-key` account's secret. Its content is never reported.
  pub key_file: Option<String>,
  /// An endpoint account's model ids by family word.
  pub models: Option<EndpointModels>,
  /// The base prompt a worker's run on it opens with.
  pub base_prompt: Option<String>,
  /// The person it belongs to, or null for the deployment's own.
  #[serde(default)]
  pub user_id: Option<i64>,
  /// The node a person's login stands on, or null.
  #[serde(default)]
  pub node: Option<String>,
}

/// Rest: the deployment's rest as it stands, or as a write or an end of it left it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Rest {
  pub resting: bool,
  /// epoch seconds
  pub until: Option<i64>,
  pub kind: Option<String>,
  /// The login a written rest stands under, null for the service's outage.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub account_id: Option<String>,
  /// Whether a write wrote its rest, false where one already standing there was left as it stood.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub written: Option<bool>,
  /// Whether a write's rest was the one that silenced the deployment.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub silenced: Option<bool>,
  /// Whether the deployment rested before an end by hand.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub ended: Option<bool>,
}

/// Usage:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
  pub groups: Vec<UsageGroup>,
  /// epoch milliseconds
  pub after: i64,
  /// epoch milliseconds
  pub before: i64,
}

/// UsageGroup: what the jobs, or a round's sends, under one key of a usage query spent (docs/api.md,
/// 「accounts, rest and usage」).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct UsageGroup {
  /// The value the query groups by; empty where the job holds none.
  pub key: String,
  /// What the group's jobs' models spent.
  pub tokens: i64,
  /// How many jobs are behind the figure; 0 for a round.
  pub jobs: i64,
  /// How many sends a round holds; absent outside `round`.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub sends: Option<i64>,
  /// epoch milliseconds
  pub first_at: i64,
  /// epoch milliseconds
  pub last_at: i64,
  /// The input tokens summed over the jobs whose sends reported all four kinds; null where none did.
  pub input_tokens: Option<i64>,
  /// The output tokens summed over the jobs whose sends reported all four kinds; null where none did.
  pub output_tokens: Option<i64>,
  /// The cache-read tokens summed over the jobs whose sends reported all four kinds; null where none did.
  pub cache_read_tokens: Option<i64>,
  /// The cache-write tokens summed over the jobs whose sends reported all four kinds; null where none did.
  pub cache_write_tokens: Option<i64>,
  /// How many jobs spent tokens without reporting all four kinds.
  pub unsplit_jobs: i64,
  /// What those jobs spent.
  pub unsplit_tokens: i64,
  /// The tokens the roles' sessions on the key carry; null where no session is matched to the key.
  pub context_tokens: Option<i64>,
  /// What the group's jobs or runs cost in US dollars; null where none reported a cost.
  #[serde(default)]
  pub cost_usd: Option<f64>,
}

/// AccountPage:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AccountPage {
  pub items: Vec<Account>,
  pub more: bool,
  /// Each person's supply as the roads it serves, on the administrator's and the deployment's own calls alone.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub personal_supply: Option<Vec<PersonSupply>>,
}

/// Where a run's supply comes from (docs/supply.md, 「The sources」).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SupplySource {
  Deployment,
  Personal,
  Owned,
  Organisation { unit: i64, reservation: i64 },
}

/// The supply a run was chosen as it started, which its launch goes out on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SupplyChoice {
  /// The key the run's asks of its supply are made under.
  pub run: String,
  pub account: Option<i64>,
  pub provider: String,
  pub model: String,
  pub source: SupplySource,
  /// The sources of the person's order, which a source that runs out hands on along.
  pub order: Vec<String>,
  /// The units whose own supply the run may take, the nearest first.
  pub units: Vec<i64>,
  /// The next step a money ask of the run takes.
  pub step: i64,
  /// The key row the run's road names, where it names one.
  pub key: Option<i64>,
}

/// The body that reports a login's session usage.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AccountUsage {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub usage: Option<Value>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub window: Option<Value>,
}

/// The body that writes a rest down.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RestAsk {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub clear_passed: Option<bool>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub until: Option<f64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub kind: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub account: Option<String>,
}

/// A Claude account's sign-in started from the console: a directory account there by its id, or a new account by
/// its name, at most one of the two; naming neither starts a new account agency names.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ClaudeLoginStart {
  #[serde(default)]
  pub account: Option<String>,
  #[serde(default)]
  pub name: Option<String>,
}

/// A sign-in under way: its identifier, the address the owner approves it at, and the name of the account it signs
/// in, the one agency gave a new login whose start named none.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ClaudeLoginStarted {
  pub login: String,
  pub url: String,
  pub name: String,
}

/// The code the sign-in page showed, handed to the sign-in.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ClaudeLoginCode {
  pub code: String,
}
