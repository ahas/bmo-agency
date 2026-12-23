//! A role agent as a test writes one.

use agency_server::role_agents::RoleAgent;

/// An agent of the deployment's own, switched on, on no road and in the queue's global place; a test names what
/// differs by struct update.
pub fn role_agent(name: &str, role: &str) -> RoleAgent {
  RoleAgent {
    account: None,
    name: name.to_owned(),
    label: None,
    role: role.to_owned(),
    owner_account: None,
    owner_unit: None,
    home_node: None,
    provider: None,
    model: None,
    effort: None,
    thinking: None,
    thinking_budget: None,
    answer_tokens: None,
    advisor: None,
    subagent_model: None,
    enabled: true,
    keeps_cache: false,
    place: Some("todo".to_owned()),
    rest: false,
    peak_rest: false,
    peak_work_until: None,
    project_use: true,
    declared: false,
    editable: true,
    fixed: Vec::new(),
    locked: false,
    withdrawn: false,
    mcp_off: Vec::new(),
    declared_from: None,
    declared_by: None,
    copied_from: None,
    sessions: Default::default(),
    fold_ratio: None,
    prompt: None,
    provider_prompts: Default::default(),
    bundles: None,
    skills: None,
    added_at: 0,
    follows_asker: None,
    fallbacks: Vec::new(),
    road_in_use: None,
    overrides: Vec::new(),
    ending: false,
  }
}
