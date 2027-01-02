//! What a supervisor's separate live talk session runs on (docs/supervisors.md, 「The live talk's own session」):
//! a road, and the effort, thinking and advisor the settings give the session alone, the fastest answer where
//! they name nothing. The supervisor's roads give it none of the three.

use bmo_agency_client::LiveTaken;
use policy::supervisors::SUPERVISORS;

use crate::control::claude_accounts::Judging;
use crate::control::harness;
use crate::control::supervisor_settings::Settings;
use crate::lines::worker::Reasoning;
use crate::order::Entry;
use crate::places::Ground;
use crate::road::Road;
use crate::supervisors::Supervisor;

/// The road the settings give the talk's session: the chosen one, else the supervisor's own in use; none where
/// neither stands.
pub fn configured(supervisor: &Supervisor, settings: &Settings) -> Option<Road> {
  match &settings.live_road {
    Some(named) => Some(Road {
      provider: named.provider.clone(),
      model: named.model.clone(),
      account: None,
    }),
    None => supervisor.road().map(|own| Road::of(&own)),
  }
}

/// The entry the talk's session goes out on, on `road`. An effort or an advisor the road's model does not take
/// is left out: the effort is then the lowest level it takes, none where it takes none.
pub async fn entry_on(ground: &Ground, supervisor: &Supervisor, settings: &Settings, road: &Road) -> Entry {
  let (mut effort, mut advisor) = (None, None);

  if let Some(provider) = harness_providers::provider(&road.provider) {
    let machine = ground.machine();
    let mut levels = harness::levels(Judging::of(ground), &machine, provider, &road.model).await;
    let chosen = levels.iter().position(|level| Some(level) == settings.live_effort.as_ref());

    effort = (!levels.is_empty()).then(|| levels.swap_remove(chosen.unwrap_or(0)));

    if let Some(named) = &settings.live_advisor
      && harness::advisor_refusal(Judging::of(ground), &machine, provider, &road.model, named)
        .await
        .is_none()
    {
      advisor = Some(named.clone());
    }
  }

  let thinks = settings.live_thinking.unwrap_or(SUPERVISORS.live_thinking);

  entry(supervisor, road, effort, thinks, advisor)
}

/// The entry a talk's first words go out on: the road's model at the lowest effort it takes, without thinking or
/// an advisor, whatever the talk's settings say.
pub async fn lowest_entry(ground: &Ground, supervisor: &Supervisor, road: &Road) -> Entry {
  let effort = match harness_providers::provider(&road.provider) {
    Some(provider) => harness::levels(Judging::of(ground), &ground.machine(), provider, &road.model)
      .await
      .into_iter()
      .next(),
    None => None,
  };

  entry(supervisor, road, effort, false, None)
}

fn entry(
  supervisor: &Supervisor,
  road: &Road,
  effort: Option<String>,
  thinks: bool,
  advisor: Option<String>,
) -> Entry {
  let same = |held: &Entry| (&held.provider, &held.model) == (&road.provider, &road.model);

  Entry {
    provider: road.provider.clone(),
    account: road.account.clone(),
    model: road.model.clone(),
    effort,
    thinking: Some(if thinks { "on" } else { "off" }.to_owned()),
    thinking_budget: None,
    answer_tokens: supervisor.ranked().into_iter().find(same).and_then(|held| held.answer_tokens),
    advisor,
    subagent_model: None,
  }
}

/// The thinking and effort a program on the talk's entry goes out with, in place of the deployment's and the row's.
pub fn reasoning(entry: &Entry) -> Reasoning {
  Reasoning {
    thinking: entry.thinks(),
    level: entry.effort.clone(),
  }
}

/// What the settings give the talk's next session, as the settings screen reads it.
pub async fn taken(ground: &Ground, supervisor: &Supervisor, settings: &Settings) -> Option<LiveTaken> {
  let road = configured(supervisor, settings)?;
  let entry = entry_on(ground, supervisor, settings, &road).await;
  let thinking = entry.thinks() == Some(true);

  Some(LiveTaken {
    provider: entry.provider,
    model: entry.model,
    effort: entry.effort,
    thinking,
    advisor: entry.advisor,
  })
}
