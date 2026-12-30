//! Providers, models, tiers, fallbacks, rest hours, road blocks and gateway members.

use super::*;

/// One of the values the API accepts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum PinCheckKind {
  #[serde(rename = "auto")]
  Auto,
  #[serde(rename = "provider")]
  Provider,
  #[serde(rename = "model")]
  Model,
}

/// ProviderQuota: what a provider has left as an order reads it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ProviderQuota {
  /// Whether anything of it is left.
  pub has: bool,
  /// A fraction from 0 to 1, or null where the provider reports none.
  pub left: Option<f64>,
  /// The name of the window that counted, or null.
  pub window: Option<String>,
  /// What its balance reader last read, for a provider that keeps a balance, or null.
  pub balance: Option<f64>,
  /// The currency the balance is in, or null.
  pub currency: Option<String>,
  /// When the balance was seen, in epoch seconds, or null.
  pub balance_seen_at: Option<i64>,
  /// The request allowance read with the balance, or null where the provider states none.
  pub requests: Option<Requests>,
  /// When the counting window resets, in epoch seconds, or null.
  pub resets_at: Option<i64>,
}

// What an answer that says nothing of the effort without thinking means.
fn held() -> bool {
  true
}

/// Provider: one provider agency carries, with its switch, what it declares and what it has left.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Provider {
  pub name: String,
  /// The kebab-case word a screen words the provider by: its name.
  #[serde(default)]
  pub code: String,
  /// The English name a log keeps.
  #[serde(default)]
  pub label: String,
  pub enabled: bool,
  /// Whether its models are the registry's registrations alone.
  pub registered: bool,
  /// Whether its models are served by agency's model gateway.
  pub gateway: bool,
  /// Whether its engine is the owner's own, as the provider declares it: what a session on it reads stays with
  /// the owner. Neither `registered` nor `gateway` stands in for it.
  pub owners_engine: bool,
  /// Whether the effort a road of it names holds while its thinking is off.
  #[serde(default = "held")]
  pub effort_without_thinking: bool,
  /// Whether a road of it may name an advisor its program consults.
  #[serde(default)]
  pub takes_advisor: bool,
  /// The family words such a road may name its advisor by beside a model of its own; empty where it takes none.
  #[serde(default)]
  pub advisor_words: Vec<String>,
  /// Whether a road of it may name the model its subagents run on.
  #[serde(default)]
  pub takes_subagent_model: bool,
  /// The family words such a road may name that model by beside a model of its own; empty where it takes none.
  #[serde(default)]
  pub subagent_model_words: Vec<String>,
  /// Every launch line, the same on every provider.
  pub lines: Vec<String>,
  pub quota: ProviderQuota,
  /// Why it cannot answer now, the English sentence, or null where it can.
  pub reason: Option<String>,
  /// The kebab-case code of why it cannot answer now, or null where it can.
  pub reason_code: Option<String>,
  /// The compaction threshold a row whose order begins on it is given where its add names none.
  pub fold_ratio_default: f64,
  /// The file under the data root's `env/` its own key is read from, or null for a provider that reads none. Its
  /// content is never reported.
  #[serde(default)]
  pub key_file: Option<String>,
  /// Whether its requests name a workspace the owner chooses (docs/provider-presence.md, 「A provider's workspace」).
  #[serde(default)]
  pub takes_workspace: bool,
  /// The workspace its requests are spent in, where it takes one; none for the key's default.
  #[serde(default)]
  pub workspace: Option<String>,
  /// on a switch thrown off, what it does to the runs going out on it now: `run-to-end`, each finishing as it went
  /// out and no new run going out on it (docs/change-branches.md); absent where none goes
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub running_work: Option<String>,
  /// Whether the build carries it: a built-in provider is switched and never removed (docs/providers.md).
  pub built_in: bool,
  /// The provider a road names to reach it: its own name for a built-in provider, `registered` for a custom one.
  pub road: String,
  /// The shape its addresses are asked in, `openai` or `anthropic`; null for Codex, which stands outside the form.
  pub protocol: Option<String>,
  /// A custom provider's addresses; null on a built-in provider, whose addresses are its declaration's.
  pub addresses: Option<Vec<ProviderAddress>>,
  /// The models a custom provider lists, each as the registry holds it; null on a built-in provider, whose models
  /// are read through `/provider-models`.
  pub models: Option<Vec<CustomProviderModel>>,
  /// The headers every request to a custom provider's addresses carries beside its key, by name; absent on a
  /// built-in provider (docs/providers.md, 「The form」).
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub headers: Option<BTreeMap<String, String>>,
  /// The platform's windows of peak hours that are for it, in the order they were added (docs/peak-hours.md).
  #[serde(default)]
  pub peak_hours: Vec<PeakHours>,
}

/// One rest window, of the platform's peak hours or of a person's own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PeakHours {
  pub id: i64,
  /// The providers it is for, or null for every provider.
  pub providers: Option<Vec<String>>,
  /// ISO weekdays it starts on, 1 Monday to 7 Sunday.
  pub days: Vec<i64>,
  /// `HH:MM` on the zone's clock.
  pub starts: String,
  /// `HH:MM`; earlier than the start it ends the next day, equal to it it lasts 24 hours.
  pub ends: String,
  /// An IANA time zone name.
  pub timezone: String,
  /// The start of the occurrence running or to come, in epoch seconds.
  pub starts_at: Option<i64>,
  /// That occurrence's end, in epoch seconds.
  pub ends_at: Option<i64>,
}

/// A provider a person may choose for their rest hours.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RestProvider {
  pub name: String,
  pub label: String,
}

/// A person's rest hours (docs/peak-hours.md, 「A person's own rest hours」).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnRestHours {
  /// The person's own windows.
  pub windows: Vec<PeakHours>,
  /// The platform's peak hours, which theirs add to.
  pub defaults: Vec<PeakHours>,
  /// The providers the person takes none of the platform's windows for.
  pub without_defaults: Vec<String>,
  pub providers: Vec<RestProvider>,
}

/// The providers a person takes none of the platform's windows for, written whole.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnRestHoursWrite {
  pub without_defaults: Vec<String>,
}

/// The whole of a rest window, as it is added or written anew.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PeakHoursWrite {
  /// The providers it is for, or null for every provider.
  pub providers: Option<Vec<String>>,
  pub days: Vec<i64>,
  pub starts: String,
  pub ends: String,
  pub timezone: String,
}

/// One address of a custom provider.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ProviderAddress {
  /// Its label, unique within the provider.
  pub node: String,
  /// The address, ending in the protocol's path: `/chat/completions` for `openai`, `/v1/messages` for `anthropic`.
  pub url: String,
  /// Its most requests at once, a whole number from 1, or null for no limit of its own.
  #[serde(default)]
  pub most_runs: Option<i64>,
}

/// One model a custom provider lists, its settings the model's own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CustomProviderModel {
  pub key: String,
  pub label: String,
  pub model: String,
  /// Its window; null on a model naming a card service.
  pub context_tokens: Option<i64>,
  pub answer_tokens: i64,
  pub thinking: bool,
}

/// One entry of a custom provider's model list as a change names it: a model's key, or the key with settings saved
/// on the model by the registry's rules, which make it where the registry holds none of the key.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum ProviderModelEntry {
  Key(String),
  Settings(ProviderModelSettings),
}

/// A model's key with the settings a provider's change saves on it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ProviderModelSettings {
  pub key: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub model: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub context_tokens: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub answer_tokens: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub thinking: Option<bool>,
}

/// The body that adds a custom provider from its whole form (docs/providers.md).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ProviderAdd {
  /// Its key: a lowercase letter, then lowercase letters, digits and hyphens; none another provider holds.
  pub name: String,
  /// The name a screen shows it by, unique among the providers case aside; its name where absent.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub label: Option<String>,
  /// `openai` or `anthropic`.
  pub protocol: String,
  /// The saved secret's file name under the data root's `env/`, or null for an address that takes no key.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub key_file: Option<String>,
  pub addresses: Vec<ProviderAddress>,
  #[serde(default)]
  pub models: Vec<ProviderModelEntry>,
  /// The headers every request to its addresses carries beside its key, by name: each name letters, digits and `-`,
  /// each value one line and no secret; none where absent.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub headers: Option<BTreeMap<String, String>>,
  /// On where absent.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub enabled: Option<bool>,
}

/// One address of a registration, as the model read answers it (docs/providers.md,
/// 「One model at several addresses」).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ModelAddress {
  /// The short label naming the node, unique within the registration.
  pub node: String,
  /// The address itself.
  pub url: String,
  /// How many requests it is sent at once; null for no limit of its own.
  #[serde(default)]
  pub most_runs: Option<i64>,
  /// The custom provider that laid it; null for the model's own address, which the address route sets.
  #[serde(default)]
  pub provider: Option<String>,
}

/// Model: one registration of the registry's provider and its health.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Model {
  pub key: String,
  /// The registration's own name, which an order's entry and a repository's pin name.
  pub name: String,
  /// The name a screen shows the registration by, unique among its owner's registrations case aside; its name
  /// until a change gives it another.
  pub label: String,
  pub provider: String,
  pub model: String,
  /// The card service its engine is, where it names one: its instances are those the card master
  /// reports standing, and it holds no address of its own.
  #[serde(default)]
  pub card_service: Option<String>,
  /// Whether the card service's instances keep role files.
  #[serde(default)]
  pub role_files: bool,
  /// Every supervisor, role and repository whose order or pin names it.
  #[serde(default)]
  pub used_by: Vec<String>,
  pub healthy: Option<bool>,
  /// When the engine behind it last answered a health probe, in unix seconds, where it ever has.
  pub last_answered_at: Option<i64>,
  /// Its window; null for a model that is no registration, and for a registration naming a card service, whose
  /// runs read the window the instance on their card opened.
  pub context_tokens: Option<i64>,
  /// Its answer ceiling; null for a model that is no registration.
  pub answer_tokens: Option<i64>,
  /// Its thinking default: what a run on it does where its order's entry leaves thinking to the provider;
  /// null for a model that is no registration.
  pub thinking: Option<bool>,
  /// The languages a run on it writes a result for a person in, each by its English name; empty for every
  /// language.
  #[serde(default)]
  pub languages: Vec<String>,
  /// How many jobs its engine serves at once; null for no number of its own, or a model that is no
  /// registration.
  #[serde(default)]
  pub most_runs: Option<i64>,
  /// Whether it is a reranker, which the model gateway serves on its rerank route.
  #[serde(default)]
  pub reranker: bool,
  /// The user id the registration belongs to; null for the deployment's own.
  #[serde(default)]
  pub account: Option<i64>,
  /// the organisation unit the registration is filed under; null where it is no unit's
  #[serde(default)]
  pub unit: Option<i64>,
  /// Where the model is served: every address of the registration in the registry's order, empty on a
  /// registration naming a card service.
  #[serde(default)]
  pub addresses: Vec<ModelAddress>,
  /// on a change, what the change does to the runs at work on the registration now: `run-to-end`, each going on
  /// and the change holding from the next request and admission (docs/change-branches.md); absent where none goes
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub running_work: Option<String>,
}

/// ModelCatalogueEntry:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ModelCatalogueEntry {
  pub name: String,
  pub label: String,
  pub file: String,
  pub bytes: i64,
  pub sha256: String,
  pub source: Option<String>,
  pub engine: Option<String>,
  pub registration: Option<String>,
  pub nodes: Vec<String>,
  pub thinking: Option<bool>,
  pub temperature: Option<f64>,
  pub top_p: Option<f64>,
  pub presence_penalty: Option<f64>,
  pub max_tokens: Option<i64>,
  pub note: Option<String>,
  pub serving: bool,
}

/// ModelCatalogueUse:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ModelCatalogueUse {
  pub id: i64,
  pub entry: String,
  pub engine: String,
  pub chosen_by: String,
  pub started_at: i64,
  pub ended_at: Option<i64>,
  pub state: String,
  pub step: Option<String>,
  pub reason: Option<String>,
  pub log_tail: Vec<String>,
  pub log: Option<String>,
}

/// ModelCatalogueView:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ModelCatalogueView {
  pub entries: Vec<ModelCatalogueEntry>,
  pub uses: Vec<ModelCatalogueUse>,
}

/// ModelCatalogueChange: the action and the fields a change of the catalogue names.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ModelCatalogueChange {
  pub action: String,
  pub name: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub label: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub file: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub bytes: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub sha256: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub source: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub engine: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub registration: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub note: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub thinking: Option<bool>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub temperature: Option<f64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub top_p: Option<f64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub presence_penalty: Option<f64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub max_tokens: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub by: Option<String>,
}

/// PinCheckAsk:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PinCheckAsk {
  pub value: String,
}

/// PinCheck:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PinCheck {
  pub kind: PinCheckKind,
  pub provider: Option<String>,
  pub model: Option<String>,
}

/// Tier:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Tier {
  pub name: String,
  pub coworker: bool,
  pub mapping: Value,
}

/// Fallback:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Fallback {
  #[serde(default)]
  pub routes: Vec<Value>,
  /// The agent serving the chat now and what it has used; null on a person's call.
  #[serde(default)]
  pub active: Option<FallbackActive>,
  /// The Claude accounts the caller reads, as they are registered: a person's own alone, and the deployment's own on
  /// the administrator's and the deployment's own calls.
  #[serde(default)]
  pub accounts: Vec<FallbackAccount>,
  /// Each person's supply as the roads it serves, on the administrator's and the deployment's own calls alone.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub personal_supply: Option<Vec<PersonSupply>>,
}

/// A local AI tried before it is saved: its address, the model it serves and its key's secret name, where it asks one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct LocalModelTried {
  /// A plain http address ending in `/chat/completions`, as the person's PC reaches it.
  pub url: String,
  pub model_name: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub key_name: Option<String>,
}

/// RoadBlock:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoadBlock {
  pub id: i64,
  pub selection: String,
  /// epoch milliseconds
  pub until: i64,
  pub reason: String,
}

/// An endpoint's model ids by the family word Claude Code picks a model by:
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct EndpointModels {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub opus: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub sonnet: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub haiku: Option<String>,
}

/// ProviderPage:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ProviderPage {
  pub items: Vec<Provider>,
  pub more: bool,
}

/// ModelPage:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ModelPage {
  pub items: Vec<Model>,
  pub more: bool,
}

/// TierPage:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct TierPage {
  pub items: Vec<Tier>,
  pub more: bool,
}

/// RoadBlockPage:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoadBlockPage {
  pub items: Vec<RoadBlock>,
  pub more: bool,
}

/// The body that throws a provider's switch.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ProviderChange {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub enabled: Option<bool>,
  /// The workspace its requests are spent in, on a provider that takes one: a workspace's id, or null for the key's
  /// default (docs/provider-presence.md, 「A provider's workspace」); absent leaves it as it stands.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub workspace: Option<Option<String>>,
  /// A custom provider's label.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub label: Option<String>,
  /// A custom provider's protocol, `openai` or `anthropic`.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub protocol: Option<String>,
  /// A custom provider's saved secret's file name, or null for no key.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub key_file: Option<Option<String>>,
  /// A custom provider's addresses, the list replaced whole.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub addresses: Option<Vec<ProviderAddress>>,
  /// A custom provider's models, the list replaced whole.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub models: Option<Vec<ProviderModelEntry>>,
  /// A custom provider's headers, replaced whole; an empty object takes them all away.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub headers: Option<BTreeMap<String, String>>,
}

/// One address of a registration set, its key named by a file in the platform's space of the secret store.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ModelAddressAsk {
  /// An http or https address ending in `/chat/completions`.
  pub url: String,
  /// One plain file name under the data root's `env/`, or null or absent for no key. Agency keeps the name alone.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub key_file: Option<String>,
  /// Its most requests at once, a whole number from 1, or null for no limit of its own; absent leaves it as it
  /// stands (docs/providers.md, 「One model at several addresses」).
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub most_runs: Option<Option<i64>>,
}

/// The body that saves or removes a registration, or sets or removes one of its addresses.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ModelChange {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub action: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub name: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub label: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub model: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub context_tokens: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub answer_tokens: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub thinking: Option<bool>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub walked: Option<bool>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub keeps_research: Option<bool>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub node: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub url: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub key: Option<String>,
  /// Whether the instance behind the address keeps role files, or on a registration naming a card service
  /// whether its instances do; left as it stands where none is named.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub role_files: Option<bool>,
  /// The card service the registration's engine is, or `none`; naming one takes its addresses away.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub card_service: Option<String>,
  /// The languages a run on the registration writes a result for a person in, each by its English name; an
  /// empty list or null names none, which means every language. Left as they stand where none is named.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub languages: Option<Vec<String>>,
  /// How many jobs its engine serves at once, a whole number from 1, or null for no number of its own. Left as it
  /// stands where none is named.
  #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
  pub most_runs: Option<Option<i64>>,
  /// Whether the registration is a reranker, which the model gateway serves on its rerank route. Left as it
  /// stands where none is named.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub reranker: Option<bool>,
  /// The user id the registration belongs to, or null to give it back to the platform; the owner's alone to
  /// set. Left as it stands where none is named.
  #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
  pub account: Option<Option<i64>>,
}

/// One member of the gateway's members file; its key file is never reported.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct GatewayMember {
  pub name: String,
  /// The agent provider it belongs to; null for a member the gateway serves alone.
  pub road: Option<String>,
  /// What a screen shows in place of the name; null where the file names none.
  pub label: Option<String>,
  /// The LiteLLM provider it goes out on.
  pub provider: String,
  /// The user id it belongs to; null where it is no person's.
  pub account: Option<i64>,
  /// The organisation unit it is filed under; null where it is no unit's. At most one of `account` and
  /// `unit` stands, and neither for the platform's.
  #[serde(default)]
  pub unit: Option<i64>,
}

/// The gateway's members, in the members file's order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct GatewayMemberPage {
  pub items: Vec<GatewayMember>,
}

/// A change of a gateway member's owner: exactly one of the two fields is named; whichever it is, the other
/// owner is given back at the same write, and null gives the named one back too — the member then stands the
/// platform's (docs/own-llm.md, 「The gateway's members」).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct GatewayMemberChange {
  /// The user id the member belongs to, or null for no account's.
  #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
  pub account: Option<Option<i64>>,
  /// The organisation unit the member is filed under, or null for no unit's.
  #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
  pub unit: Option<Option<i64>>,
}

/// The body that assigns a tier to a work key or sets a tier's mapping on a provider.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct TierChange {
  pub action: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub tier: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub key: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub accept_conflicts: Option<bool>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub provider: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub model: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub thinking: Option<bool>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub effort: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub answer_tokens: Option<i64>,
}

/// The body that changes the fallback screen's routes, providers and accounts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct FallbackChange {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub action: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub order: Option<Value>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub provider: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub enabled: Option<bool>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub account: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub name: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub kind: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub path: Option<String>,
  /// An endpoint account's base URL.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub endpoint: Option<String>,
  /// An endpoint account's key file, or the secret an `api-key` account's key sits in: a plain name or its
  /// address in its owner's secret space (docs/tools.md, 「Whose secret space」).
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub key_file: Option<String>,
  /// An endpoint account's model ids by family word.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub models: Option<EndpointModels>,
  /// The base prompt the account names, `none` or null to let it go.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub base_prompt: Option<String>,
  /// `update-account`: the organisation unit a platform account is given to, null to give it back; the owner's
  /// alone.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub unit_id: Option<Option<i64>>,
  /// `add-account` and `update-account` of an `api-key` account: the workspace its requests are spent in, null to
  /// let it go and spend them in the key's default.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub workspace: Option<Option<String>>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub key: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub mode: Option<String>,
  /// The registration a work key runs on at the registry's provider in place of its tier's cell, `auto`
  /// or null to read the cell again.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub registration: Option<String>,
}

/// The body that blocks a selection's road.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoadBlockAsk {
  pub selection: String,
  pub until: i64,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub reason: Option<String>,
}

/// ProviderModel: one model an order's entry may name on a provider.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ProviderModel {
  pub id: String,
  /// the levels it takes; null in the list stands for the provider's own default
  pub efforts: Vec<Option<String>>,
  /// whether it costs nothing, where the catalogue prices it
  pub free: Option<bool>,
  /// whether it is served rather than superseded, where the catalogue tells them apart
  pub in_service: Option<bool>,
  /// its window, for a gateway road's member or a registration
  pub context_tokens: Option<i64>,
  /// its answer ceiling, for a gateway road's member or a registration
  pub answer_tokens: Option<i64>,
  /// its thinking default, for a gateway road's member or a registration
  pub thinking: Option<bool>,
}

/// ProviderModels: the models an order's entry may name on a provider.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ProviderModels {
  pub provider: String,
  pub models: Vec<ProviderModel>,
  /// the moment of a stale read in epoch seconds, or null
  pub stale_read_at: Option<f64>,
}

/// RelayAsk: one BMO hands another person's BMO a line, or opens a chat into that person's room.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RelayAsk {
  /// the sending BMO's name
  pub from: String,
  /// the receiving BMO's name
  pub to: String,
  pub text: String,
  /// the room the line is said in
  pub room: i64,
  /// the receiving person's account id, where the sender names one
  pub person: Option<i64>,
}

/// Relay: one line handed to another person's BMO, and what came of it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Relay {
  pub id: i64,
  pub from: String,
  pub to: String,
  pub room: i64,
  /// `relay`, a line handed over, or `chat`, a chat opened
  pub kind: String,
  pub line: String,
  /// `delivered`, `refused` or `failed`
  pub state: String,
  pub answer: Option<String>,
  pub reason: Option<String>,
  /// epoch milliseconds
  pub created_at: i64,
}

/// RelayPage: the relays one BMO sent or received, the latest first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RelayPage {
  pub items: Vec<Relay>,
  pub more: bool,
}
