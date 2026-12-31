//! Personal apps and skills, a plugin's parts, attachments and screen sessions.

use super::*;

/// One entry of a personal app, by its full name, as the tool host holds it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonalAppEntry {
  pub name: String,
  #[serde(default)]
  pub title: Option<String>,
  pub description: String,
}

/// What a personal app's manifest asks for beyond its own folders.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonalAppPermissions {
  pub network: Vec<String>,
  pub secrets: Vec<String>,
}

/// PersonalApp: one of an account's personal apps: the version in place, when it was put, its entries, its
/// permissions, and the versions its PC keeps older than the one in place, newest first, null where the PC was not
/// reached.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonalApp {
  pub name: String,
  /// `mcp` for an MCP server, `app` for every other.
  pub kind: String,
  pub version: String,
  pub put_at: i64,
  pub entries: Vec<PersonalAppEntry>,
  pub permissions: PersonalAppPermissions,
  pub kept: Option<Vec<String>>,
}

/// PersonalAppList: an account's personal apps, and whether its PC was reached for the versions it keeps.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonalAppList {
  pub items: Vec<PersonalApp>,
  pub reached: bool,
}

/// PersonalAppBack: the version a personal app is sent back to, the newest kept older than the current where none
/// is named.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonalAppBack {
  #[serde(default)]
  pub version: Option<String>,
}

/// PersonalAppDone: what a put, a going back or a removal of a personal app came to: the version now in place,
/// none after a removal, the entries the account's sessions reach, and what the tool host and the build said.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonalAppDone {
  pub name: String,
  pub version: Option<String>,
  pub entries: Vec<PersonalAppEntry>,
  pub said: Vec<String>,
}

/// ScreenSession: a short-lived tool session a console reads and calls a person's personal screens under: the token
/// the tool host issued, and when it lapses, in epoch milliseconds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ScreenSession {
  pub token: String,
  pub expires_at: u64,
}

/// CataloguePart: one item a plugin's version holds: its kind (`app`, `skill`, `mcp`, `persona`, `system-prompt` or
/// `memory-pack` or `voice`), its folder in the bundle (empty where it is the whole bundle), its texts by locale,
/// what it asks for, the tools it serves, the events a skill runs commands on and, for a voice, what is shown of it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CataloguePart {
  pub kind: String,
  pub name: String,
  #[serde(default)]
  pub path: String,
  #[serde(default)]
  pub titles: BTreeMap<String, String>,
  #[serde(default)]
  pub descriptions: BTreeMap<String, String>,
  pub permissions: PersonalAppPermissions,
  #[serde(default)]
  pub tools: Vec<CataloguePartTool>,
  #[serde(default)]
  pub hooks: Vec<String>,
  /// How an MCP server is reached, told for the newest version's alone.
  #[serde(default)]
  pub server: Option<CatalogueServer>,
  /// What is shown of a voice.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub voice: Option<CataloguePartVoice>,
  /// The name a persona of a kept version is chosen by once installed; a preview names none.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub piece: Option<String>,
}

/// CataloguePartVoice: what a voice is shown by before it is installed: the language it speaks, where it comes from,
/// the terms it is used under, the files fetched for it and the repository they are fetched from.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CataloguePartVoice {
  pub speaks: String,
  pub source: String,
  pub license: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub license_url: Option<String>,
  #[serde(default)]
  pub files: Vec<CataloguePartVoiceFile>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub repository: Option<String>,
}

/// CataloguePartVoiceFile: one file a voice is fetched as.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CataloguePartVoiceFile {
  pub name: String,
  pub bytes: u64,
}

/// CataloguePartTool: one tool an item serves.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CataloguePartTool {
  pub name: String,
  #[serde(default)]
  pub title: Option<String>,
  #[serde(default)]
  pub description: String,
}

/// CatalogueServer: how a shared MCP server is reached, read off its newest version's `mcp.toml`: `local`, its
/// `command`; or `remote`, its `url`, its `auth` (`none`, `bearer` or `header`), the `header` it is sent in and the
/// name of the `secret` each receiver holds, never its value.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CatalogueServer {
  pub transport: String,
  #[serde(default)]
  pub url: Option<String>,
  #[serde(default)]
  pub auth: Option<String>,
  #[serde(default)]
  pub header: Option<String>,
  #[serde(default)]
  pub secret: Option<String>,
  #[serde(default)]
  pub command: Option<Vec<String>>,
}

/// CatalogueReviewRoad: the provider and model a review is asked of, and the effort it takes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CatalogueReviewRoad {
  pub provider: String,
  pub model: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub effort: Option<String>,
}

/// PersonalSkill: one of an account's skills at home: its front matter's text, its version, whether it is the
/// person's own or an installed copy, the catalogue id a copy is of, and the holders it is attached to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonalSkill {
  pub name: String,
  pub description: String,
  #[serde(default)]
  pub title: Option<String>,
  #[serde(default)]
  pub summary: Option<String>,
  #[serde(default)]
  pub titles: BTreeMap<String, String>,
  #[serde(default)]
  pub summaries: BTreeMap<String, String>,
  #[serde(default)]
  pub language: Option<String>,
  pub version: String,
  pub origin: String,
  #[serde(default)]
  pub app: Option<String>,
  #[serde(default)]
  pub attached_to: Vec<String>,
}

/// PersonalSkillList: an account's skills at home.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonalSkillList {
  pub skills: Vec<PersonalSkill>,
}

/// PersonalSkillFiles: one skill's files, by path, with its version and origin.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonalSkillFiles {
  pub name: String,
  pub version: String,
  pub origin: String,
  pub files: BTreeMap<String, String>,
}

/// PersonalSkillSave: an own skill's files, by path, `SKILL.md` among them, saved whole.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonalSkillSave {
  pub files: BTreeMap<String, String>,
}

/// PersonalSkillRemoved: the skill removed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonalSkillRemoved {
  pub name: String,
}

/// AttachmentTakes: whether a holder's line takes attached skills, and attached MCP servers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentTakes {
  pub skills: bool,
  pub mcp: bool,
}

/// AttachmentHolder: one of an account's holders — a `supervisor` or a role's `agent` — its line, what that line
/// takes, and the skills and MCP servers attached to it, by name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentHolder {
  pub kind: String,
  pub name: String,
  #[serde(default)]
  pub label: Option<String>,
  #[serde(default)]
  pub role: Option<String>,
  pub line: String,
  pub takes: AttachmentTakes,
  pub skills: Vec<String>,
  pub mcp: Vec<String>,
  /// The skills and MCP tools the system hands it of its own, each with whether it uses it.
  #[serde(default)]
  pub built_in: AttachmentBuiltIns,
  /// Whether its built-ins are held by the declaration it is given of, which its person may not change.
  #[serde(default)]
  pub built_in_fixed: bool,
}

/// AttachmentBuiltIn: a skill or an MCP tool set the system hands a holder of its own — a skill of its role or of
/// agency, or a built-in extension's tools — its name, its texts, and whether the holder uses it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentBuiltIn {
  pub name: String,
  #[serde(default)]
  pub title: Option<String>,
  #[serde(default)]
  pub titles: BTreeMap<String, String>,
  #[serde(default)]
  pub description: Option<String>,
  pub on: bool,
}

/// AttachmentBuiltIns: the built-in skills and MCP tool sets a holder's line hands it, none of a kind its line
/// hands none of.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentBuiltIns {
  #[serde(default)]
  pub skills: Vec<AttachmentBuiltIn>,
  #[serde(default)]
  pub mcp: Vec<AttachmentBuiltIn>,
}

/// AttachmentMay: whether the account's person may change the skills and MCP servers their agents are handed, and
/// the link of the delegation chain that said so, none where none did.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentMay {
  pub allowed: bool,
  #[serde(default)]
  pub from: Option<String>,
}

/// AttachmentBuiltInSet: the built-in skills and MCP tool sets a holder uses, by name, set whole; every other one it
/// is handed is held off.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentBuiltInSet {
  #[serde(default)]
  pub skills: Vec<String>,
  #[serde(default)]
  pub mcp: Vec<String>,
}

/// AttachableItem: a skill or an MCP server of an account's that may be attached: its name, its title and titles
/// where it has them, and whether it is the person's own or an installed copy.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AttachableItem {
  pub name: String,
  #[serde(default)]
  pub title: Option<String>,
  #[serde(default)]
  pub titles: BTreeMap<String, String>,
  pub origin: String,
}

/// AttachmentList: an account's holders and what is attached to each, and the skills and MCP servers that may be.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentList {
  pub holders: Vec<AttachmentHolder>,
  pub skills: Vec<AttachableItem>,
  pub mcp: Vec<AttachableItem>,
  /// Whether the person may change them, none where the delegation chain did not answer.
  #[serde(default)]
  pub may: Option<AttachmentMay>,
}

/// AttachmentSet: one holder's attached skills and MCP servers, by name, set whole.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentSet {
  #[serde(default)]
  pub skills: Vec<String>,
  #[serde(default)]
  pub mcp: Vec<String>,
  /// The built-ins it uses, set whole; left as they stand where none is named.
  #[serde(default)]
  pub built_in: Option<AttachmentBuiltInSet>,
}

/// PlatformItems: every app, tool and skill the platform holds, and with an account in reach that account's own
/// skills and MCP servers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PlatformItems {
  pub items: Vec<PlatformItem>,
}

/// PlatformItem: one app, tool or skill, where it comes from, and which of the holders the caller reaches use it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PlatformItem {
  /// `app`, `tool` or `skill`.
  pub kind: String,
  /// An app's key, a tool's full name, `namespace/name`, or the skill's or MCP server's name.
  pub name: String,
  pub title: Option<String>,
  pub titles: BTreeMap<String, String>,
  pub description: Option<String>,
  pub descriptions: BTreeMap<String, String>,
  /// The key of the app it is or belongs to, none where it belongs to none.
  pub app: Option<String>,
  /// `tool-host`, `agency`, `extension`, or `own` and `installed` for the account's own.
  pub source: String,
  /// Who made it: a service, a publisher or an account's id; none where nothing says.
  pub maker: Option<String>,
  /// The repository a built-in app is made in.
  pub repository: Option<String>,
  /// The marketplace's id of a built-in app.
  pub plugin: Option<String>,
  /// The skills and MCP servers a built-in app holds.
  pub holds: Vec<PlatformPart>,
  /// Whether it is for the system alone, which no holder is shown.
  pub system: bool,
  pub users: Vec<PlatformUser>,
  /// Who of all the platform's supervisors have it, reached or not: `all` where one of anyone's has, `administrator`
  /// where the administrator's alone have, none where no supervisor has.
  pub supervisors: Option<String>,
}

/// PlatformPart: one item an app holds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PlatformPart {
  /// `skill` or `mcp`.
  pub kind: String,
  pub name: String,
}

/// PlatformUser: a role, a supervisor or a role agent that uses an item; an agent stands only where its role
/// does not use it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PlatformUser {
  /// `role`, `supervisor` or `agent`.
  pub kind: String,
  pub name: String,
  pub label: Option<String>,
}
