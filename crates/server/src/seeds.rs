//! The seeds agency's server settles its store with (docs/store.md, 「Its seeds」): the values agency's
//! policy declares — the account, the catalogue's entries, the base prompts and the roles — with the
//! account's credential the machine's own Claude Code login directory, each base prompt's text its seed file
//! in the code tree, and each role's prompt and provider prompts their files there and its description the
//! policy's.

use std::collections::BTreeMap;
use std::path::Path;

use harness_providers::Machine;
use harness_providers::claude_code::ClaudeCode;
use policy::base_prompts::BASE_PROMPTS;
use policy::peak_hours::PEAK_HOURS;
use policy::roles::{ROLES, Role};
use policy::seeds::SEEDS;
use policy::work_checks::WORK_CHECKS;
use store::prompt_source::Slot;
use store::seed::{
  AccountSeed, BasePromptSeed, CatalogueSeed, PeakHoursSeed, RoleSeed, Seeds, WorkCheckSeed,
};

use crate::control::claude_accounts::Credential;
use crate::order::{Entry, Order};
use crate::places::machine_code_root;

/// The seeds the deployment's store is settled with on this machine.
pub fn deployment(machine: &Machine) -> Seeds {
  // The seeded account's login is the machine's own Claude Code login directory.
  let login = Credential::Directory {
    home: ClaudeCode::machine_config_dir(machine),
  };

  Seeds {
    account: Some(AccountSeed {
      id: SEEDS.account.id.clone(),
      name: SEEDS.account.name.clone(),
      credential_kind: login.kind().word().to_owned(),
      credential_path: login.path().to_string_lossy().into_owned(),
    }),
    catalogue: SEEDS
      .catalogue
      .iter()
      .map(|entry| CatalogueSeed {
        name: entry.name.clone(),
        label: entry.label.clone(),
        file: entry.file.clone(),
        bytes: entry.bytes,
        sha256: entry.sha256.clone(),
        source: entry.source.clone(),
        engine: entry.engine.clone(),
        registration: entry.registration.clone(),
        thinking: entry.thinking,
        temperature: entry.temperature,
        top_p: entry.top_p,
        presence_penalty: entry.presence_penalty,
        max_tokens: entry.max_tokens,
        note: entry.note.clone(),
      })
      .collect(),
    base_prompts: base_prompt_seeds(&machine_code_root(machine)),
    roles: role_seeds(&machine_code_root(machine)),
    work_checks: work_check_seeds(),
    peak_hours: peak_hours_seeds(),
  }
}

/// The peak hours the policy declares.
fn peak_hours_seeds() -> Vec<PeakHoursSeed> {
  PEAK_HOURS
    .seed
    .iter()
    .map(|window| PeakHoursSeed {
      name: window.name.clone(),
      provider: window.provider.clone(),
      days: window.days.clone(),
      starts: window.starts.clone(),
      ends: window.ends.clone(),
      timezone: window.timezone.clone(),
    })
    .collect()
}

/// The checks the policy declares, each with its command and words as the policy writes them.
pub fn work_check_seeds() -> Vec<WorkCheckSeed> {
  WORK_CHECKS
    .seed
    .iter()
    .map(|check| WorkCheckSeed {
      name: check.name.clone(),
      label: check.label.clone(),
      command: check.command.trim().to_owned(),
      words: check.words.trim().to_owned(),
      repositories: check.repositories.clone(),
      once: check.once,
      enabled: check.enabled,
      timeout_seconds: check.timeout_seconds as i64,
    })
    .collect()
}

/// The roles the policy declares, each with the text of the prompt file and the provider prompt files it
/// names under the code tree. One whose file cannot be read is said and left out, so it is given by the first
/// settling that can read it.
pub fn role_seeds(code: &Path) -> Vec<RoleSeed> {
  ROLES
    .roles
    .iter()
    .filter_map(|role| match role_texts(code, role) {
      Ok(texts) => Some(role_seed(role, texts)),
      Err(why) => {
        eprintln!("agency: the role seed {} is not given: {why}", role.name);

        None
      }
    })
    .collect()
}

// A seeded role's row: its order, and its compaction threshold its first provider's
// declared default.
fn role_seed(role: &Role, texts: RoleTexts) -> RoleSeed {
  let order = Order {
    entries: role
      .order
      .iter()
      .map(|entry| Entry {
        provider: entry.provider.clone(),
        account: None,
        model: entry.model.clone(),
        effort: entry.effort.clone(),
        thinking: entry.thinking.map(|on| if on { "on" } else { "off" }.to_owned()),
        thinking_budget: entry.thinking_budget,
        answer_tokens: None,
        advisor: None,
        subagent_model: None,
      })
      .collect(),
    forced: None,
  };

  RoleSeed {
    name: role.name.clone(),
    label: role.label.clone(),
    bundles: role.bundles.clone(),
    line: role.line.clone(),
    order: order.entries_text(),
    max_concurrent: role.agents,
    prompt: texts.prompt,
    description: role.description.clone(),
    sessions: role.sessions.word().to_owned(),
    fold_ratio: order.default_fold_ratio(),
    provider_prompts: texts.provider_prompts,
    follows_asker: role.follows_asker,
  }
}

// A role's texts under the code tree: its prompt file's, where it names one, and each provider prompt file's
// by the provider it is for.
struct RoleTexts {
  prompt: Option<String>,
  provider_prompts: Vec<(String, String)>,
}

/// Every prompt the release gives, each by the slot it fills, read from the files the declarations name. A
/// file that cannot be read leaves its slot out, so a reader is told there is no text rather than a wrong one
/// (docs/store.md, 「The prompts follow the release」).
pub fn released_prompts(code: &Path) -> BTreeMap<Slot, String> {
  let mut texts = BTreeMap::new();

  for role in &ROLES.roles {
    if let Some(file) = &role.prompt
      && let Ok(text) = prompt_file(code, "roles", file)
    {
      texts.insert(Slot::Role(role.name.clone()), text);
    }

    for (provider, file) in &role.provider_prompts {
      if let Ok(text) = prompt_file(code, "roles", file) {
        texts.insert(Slot::Provider(role.name.clone(), provider.clone()), text);
      }
    }
  }

  for seed in &BASE_PROMPTS.seed {
    if let Ok(text) = prompt_file(code, "base", &seed.file) {
      texts.insert(Slot::Base(seed.name.clone()), text);
    }
  }

  texts
}

// One prompt file under the code tree.
fn prompt_file(code: &Path, folder: &str, file: &str) -> std::io::Result<String> {
  std::fs::read_to_string(code.join("prompts").join(folder).join(file))
}

fn role_texts(code: &Path, role: &Role) -> Result<RoleTexts, String> {
  let read = |file: &str| {
    let at = code.join("prompts").join("roles").join(file);

    prompt_file(code, "roles", file).map_err(|why| format!("{}: {why}", at.display()))
  };
  let prompt = role.prompt.as_deref().map(read).transpose()?;
  let provider_prompts = role
    .provider_prompts
    .iter()
    .map(|(provider, file)| Ok((provider.clone(), read(file)?)))
    .collect::<Result<_, String>>()?;

  Ok(RoleTexts {
    prompt,
    provider_prompts,
  })
}

/// The base prompts the policy declares, each with its seed file's text under the code tree. One whose
/// file cannot be read is said and left out, so it is given by the first settling that can read it.
pub fn base_prompt_seeds(code: &Path) -> Vec<BasePromptSeed> {
  BASE_PROMPTS
    .seed
    .iter()
    .filter_map(|seed| {
      let file = code.join("prompts").join("base").join(&seed.file);

      match prompt_file(code, "base", &seed.file) {
        Ok(text) => Some(BasePromptSeed {
          name: seed.name.clone(),
          label: seed.label.clone(),
          text,
          agents: seed.agents.clone(),
        }),
        Err(why) => {
          eprintln!("agency: the base prompt seed {} is not given: {}: {why}", seed.name, file.display());

          None
        }
      }
    })
    .collect()
}
