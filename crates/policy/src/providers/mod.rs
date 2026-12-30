//! What each harness provider declares (docs/provider-presence.md): one file to a provider under
//! `policy/providers/`, read by that provider's own module here and by nothing else.

use serde::Deserialize;

pub mod anthropic;
pub mod claude_code;
pub mod codex;
pub mod deepseek;
pub mod openrouter;
pub mod registered;

/// How a provider that offers a balance has it read (docs/usage-windows.md, 「Balances」): the address
/// asked, the variable a stand-in's address is named in, how often it is read, for how many passes a reading stands, the currency its answer counts in where the answer names none, and
/// where a person tops a spent balance up.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Balance {
  pub url: String,
  pub url_env: String,
  pub pass_seconds: u64,
  pub fresh_passes: u32,
  #[serde(default)]
  pub currency: Option<String>,
  /// Where a person tops a spent balance up, as the sentence a closed road says it in.
  pub top_up: String,
  /// The second address, where the provider states a request allowance beside its balance, and the
  /// variable a test names a stand-in's address in.
  #[serde(default)]
  pub requests_url: Option<String>,
  #[serde(default)]
  pub requests_url_env: Option<String>,
  /// What the allowance covers, as a kebab-case word a screen words it by; none where it covers every request.
  #[serde(default)]
  pub requests_scope: Option<String>,
}

impl Balance {
  /// The address asked on a machine: the stand-in's its environment names, or the provider's own.
  pub fn url_on<'a>(&'a self, vars: &'a std::collections::BTreeMap<String, String>) -> &'a str {
    vars
      .get(&self.url_env)
      .map(String::as_str)
      .filter(|named| !named.is_empty())
      .unwrap_or(&self.url)
  }

  /// The second address asked on a machine, where the provider declares one: the stand-in's its
  /// environment names, or the provider's own.
  pub fn requests_url_on<'a>(
    &'a self,
    vars: &'a std::collections::BTreeMap<String, String>,
  ) -> Option<&'a str> {
    let declared = self.requests_url.as_deref()?;

    Some(
      self
        .requests_url_env
        .as_ref()
        .and_then(|name| vars.get(name))
        .map(String::as_str)
        .filter(|named| !named.is_empty())
        .unwrap_or(declared),
    )
  }
}

/// What every provider declares, whoever it is.
#[derive(Debug, Deserialize)]
pub struct Declared {
  /// The provider's name as a screen shows it.
  pub label: String,
  /// The shape its addresses are asked in, `openai` or `anthropic`; none for a provider whose program stands
  /// outside the one form every other provider answers (docs/providers.md, 「The form」).
  #[serde(default)]
  pub protocol: Option<String>,
  /// Whether its engine is the owner's own, so what a session on it reads stays with the owner
  /// (docs/provider-presence.md); every provider declares it, none is left to a default.
  pub owners_engine: bool,
  /// Whether what is asked of it leaves for a hosted service, which a question marked to stay off one is
  /// held to; every provider declares it, none is left to a default.
  pub hosted: bool,
  /// How its light models' names open, for a seat that wants a small model; none where it declares none.
  #[serde(default)]
  pub light: Vec<String>,
  /// How its main models' names open, for a seat that does the work itself; none where it declares none.
  #[serde(default)]
  pub main: Vec<String>,
  /// The share of a model's window a session on it may fill before it is folded, where the fold-ratio
  /// table holds none for the session's tier (docs/sessions.md, 「Session compaction」); none leaves the
  /// general share `resident-run.toml` names.
  #[serde(default)]
  pub fold_ratio: Option<f64>,
  pub effort: Effort,
  /// The header a request names the provider's workspace in, where its key may belong to no one workspace and
  /// the owner chooses one (docs/provider-presence.md, 「A provider's workspace」); none where it takes none.
  #[serde(default)]
  pub workspace_header: Option<String>,
  /// Whether a request on its road keeps the attribution block Claude Code puts at its head, since the
  /// provider bills the request by it (docs/own-llm.md, 「How requests go」); left off, the block is dropped
  /// so a backend's prefix cache holds.
  #[serde(default)]
  pub keeps_attribution: bool,
  /// The entry point a Claude Code run on its road names in that block, where the provider bills one and
  /// refuses another (docs/own-llm.md, 「How requests go」); none leaves the program's own.
  #[serde(default)]
  pub claude_entrypoint: Option<String>,
  /// Its standing program, where it stands one in an agent's pane.
  pub resident: Option<Resident>,
  /// The route its sends take through dsh, where it has one.
  #[serde(default)]
  pub dsh: Option<Dsh>,
  /// The media its models read natively, one rule to a model start
  /// (docs/provider-order.md, 「The media a model reads」); none declared for a provider whose models read
  /// nothing.
  #[serde(default)]
  pub reads: Vec<Reads>,
}

/// One media rule of a provider's declaration: the start of a model name and the media the models it
/// names read natively (docs/provider-order.md, 「The media a model reads」).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reads {
  /// The start of the model name, as the run goes out with it; compared without case.
  pub model: String,
  /// The media the models behind that start read.
  pub media: Vec<Media>,
}

/// One kind of media a run's model takes into its own request (docs/provider-order.md,
/// 「The media a model reads」).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Media {
  Image,
  Pdf,
  Video,
}

impl Media {
  /// The word the record's `reads` label and a tool's reading of it hold it by.
  pub fn word(&self) -> &'static str {
    match self {
      Self::Image => "image",
      Self::Pdf => "pdf",
      Self::Video => "video",
    }
  }
}

/// The Claude Code effort word a run goes out with, by the word its tier mapping or its agent named, where
/// the provider's words and Claude Code's differ.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Claude {
  pub effort: std::collections::BTreeMap<String, String>,
}

impl Claude {
  /// The Claude Code word a run of the backend word goes out with, or nothing where the table does not hold
  /// it and the launch keeps its own word.
  pub fn word(&self, backend: &str) -> Option<&str> {
    self.effort.get(backend).map(String::as_str)
  }
}

/// Where a provider's dsh route answers, and the variable its key is read from.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Dsh {
  pub api: String,
  #[serde(default)]
  pub api_env: Option<String>,
  pub key_env: String,
  /// A key file under the data root's env directory, where the key is not in the environment.
  #[serde(default)]
  pub key_file: Option<String>,
}

impl Dsh {
  /// The API's address on a machine: the stand-in's its environment names, or the route's own.
  pub fn api_on<'a>(&'a self, vars: &'a std::collections::BTreeMap<String, String>) -> &'a str {
    self
      .api_env
      .as_ref()
      .and_then(|name| vars.get(name))
      .map(String::as_str)
      .filter(|named| !named.is_empty())
      .unwrap_or(&self.api)
  }
}

/// What a provider's standing program takes from outside its sends. The two program names below stand
/// only on the road whose sends go through the pane program's own inbox; no provider of this build
/// names either, since every session of it runs on Claude Code (docs/sessions.md).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Resident {
  /// The keys typed into the program's pane that cut a working send short.
  pub interrupt: Vec<String>,
  /// The keys that have the program read at once a word waiting in its queue; none where it has none.
  #[serde(default)]
  pub send_now: Vec<String>,
  /// The program that stands in the agent's pane, by the name this machine's PATH resolves or a path of
  /// its own, where its surface stands one.
  #[serde(default)]
  pub program: Option<String>,
  /// The harness program the pane program starts on its `dsh` subcommand, which speaks the Agent Client
  /// Protocol; a name on the machine's PATH or a path of its own.
  #[serde(default)]
  pub dsh: Option<String>,
  /// The door one send of its standing program goes through.
  pub sends: Sends,
  /// Whether words put in while a send works are taken into that send.
  pub words_mid_send: bool,
  /// How a conversation's session grown to its mark is handed over (docs/agents.md, 「What a provider
  /// declares for a conversation」).
  #[serde(default)]
  pub handover: Handover,
  /// Whether a conversation's send on it is watched for going nowhere and cut at the conversation limits.
  #[serde(default)]
  pub send_limits: bool,
  /// The question its screen shows before its input box where it asks whether to trust a folder, for
  /// a program whose question herdr cannot tell from rest.
  #[serde(default)]
  pub trust_question: Option<String>,
}

/// How a conversation's full session is handed over: the program's own fold put into it as a send, or the
/// session asked in one more send for a note a new session opens with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Handover {
  #[default]
  Fold,
  Handoff,
}

/// How a send of a standing program goes in and is read back: by its line's own send through Claude
/// Code's transcript, which the surface carries none of; or by the surface's own send — Claude Code's
/// transcript door on another's endpoint, Codex's rollout, or the pane program's inbox.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Sends {
  Transcript,
  Endpoint,
  Rollout,
  Inbox,
}

impl Declared {
  /// The media a model of this provider reads natively: those of the longest rule whose `model` is a
  /// case-free start of the name the run goes out with, none where no rule reaches it
  /// (docs/provider-order.md, 「The media a model reads」).
  pub fn media_of(&self, model: &str) -> &[Media] {
    let model = model.to_lowercase();

    self
      .reads
      .iter()
      .filter(|rule| model.starts_with(&rule.model.to_lowercase()))
      .max_by_key(|rule| rule.model.chars().count())
      .map(|rule| rule.media.as_slice())
      .unwrap_or(&[])
  }
}

/// The effort words a mapping of the provider may hold, and what a launch makes of the one it names.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Effort {
  pub words: Vec<String>,
  /// Whether a mapping may name no effort at all.
  pub none_held: bool,
  pub launch: Launch,
  /// What a launch the rule refuses says.
  pub fault: Option<String>,
}

/// What a launch makes of a mapping's effort word.
#[derive(Debug, Deserialize, PartialEq, Eq, Clone, Copy)]
#[serde(rename_all = "lowercase")]
pub enum Launch {
  /// A run goes out only with an effort.
  Required,
  /// A run goes out only with none.
  Refused,
  /// A run goes out either way.
  Either,
}

impl Effort {
  /// Every word a mapping may hold, no effort first where a mapping may name none.
  pub fn vocabulary(&self) -> Vec<Option<&str>> {
    let none = self.none_held.then_some(None);

    none.into_iter().chain(self.words.iter().map(|word| Some(word.as_str()))).collect()
  }

  /// Whether a mapping may hold this word.
  pub fn holds(&self, effort: Option<&str>) -> bool {
    match effort {
      None => self.none_held,
      Some(word) => self.words.iter().any(|one| one == word),
    }
  }

  /// Why a run of the provider cannot go out with the effort its mapping named, or nothing where it
  /// can.
  pub fn fault(&self, effort: Option<&str>) -> Option<&str> {
    let refused = match self.launch {
      Launch::Required => effort.is_none(),
      Launch::Refused => effort.is_some(),
      Launch::Either => false,
    };

    refused.then(|| self.fault.as_deref().unwrap_or("this provider refuses the effort"))
  }
}
