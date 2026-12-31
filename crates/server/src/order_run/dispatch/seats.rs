//! The seats a request may take and what each one answers.

use super::*;

/// One agent a request may be let in on: its name, and the road the request goes out on there or why that
/// road cannot answer now.
#[derive(Clone, Debug)]
pub struct Seat {
  pub agent: String,
  pub road: Result<Entry, String>,
  /// Why the road of the supervisor the agent follows was passed over for the agent's own, where it was: that
  /// supervisor and its road, and the sentence the road answered (docs/role-agents.md, 「An agent that follows its
  /// asker」).
  pub passed_over: Option<String>,
  /// Why the agent's own road gave way to one of its fallback roads, where it did: which fallback, and the
  /// sentence the road before it answered (docs/role-agents.md, 「An agent's fallback roads」).
  pub fell_back: Option<String>,
  /// Where the agent's road in use is spent and the request goes out on another road of its list: the road its row
  /// marked when this was read, and the road to move it to (docs/role-agents.md, 「An agent's roads」).
  pub moved: Option<(Option<crate::road::Road>, Entry)>,
}

/// The agents a request may be let in on (docs/role-agents.md, 「Which agent a run takes」), in the order it
/// looks for a free one, each with whether its road answers now. A request that names a road takes the agents
/// on that road, or the agents that name none where no agent of the role is on it; one that names none
/// takes every agent of the role that is switched on: an agent that follows its asker on the road of the
/// supervisor that asked the request, where one did, its own road standing where none did or that road cannot
/// answer now, and any other agent on its own road.
pub async fn seats_for(ground: &Ground, held: &Request, role: &AgentRole) -> Result<Vec<Seat>, Fault> {
  // A run that names no agent asks every agent's own road before any agent's fallback (docs/role-agents.md,
  // 「An agent's fallback roads」); one that names its agent asks that agent's fallbacks as its own road gives way.
  if held.agent_wanted.is_some() {
    return seats_on(ground, held, role, true).await;
  }

  let own = seats_on(ground, held, role, false).await?;

  if own.iter().any(|seat| seat.road.is_ok()) {
    return Ok(own);
  }

  seats_on(ground, held, role, true).await
}

// The node the checkout a job's ask names stands on, where that ask is a stage's naming no agent: the run works in
// that checkout, so the seat it is let in on must stand there too. None for another ask, or a checkout on this
// machine, which holds no node (docs/role-agents.md, 「What an agent is」).
async fn asked_node(ground: &Ground, held: &Request) -> Result<Option<String>, Fault> {
  if held.source != JOB || held.agent_wanted.is_some() {
    return Ok(None);
  }
  let Some(place) = held.place_key.as_deref().filter(|place| !place.is_empty()) else {
    return Ok(None);
  };

  Ok(
    crate::queue::workers::worker_row(&ground.db, place)
      .await
      .map_err(|why| why.detail)?
      .and_then(|worker| worker.node)
      .filter(|node| !node.trim().is_empty()),
  )
}

async fn seats_on(
  ground: &Ground,
  held: &Request,
  role: &AgentRole,
  fallbacks: bool,
) -> Result<Vec<Seat>, Fault> {
  // A job's stage that names no agent is let in only on a seat of its role that stands where the job's checkout
  // does, since its run works in that checkout (docs/repositories.md, 「An agent an item names」).
  let node = asked_node(ground, held).await?;
  // A request that names an agent is let in on that agent alone (docs/role-agents.md, 「Which agent a run
  // takes」).
  // A request is let in only on the agents its account may take: its own (docs/role-slots.md, 「Accounts」).
  let on = role.agents.iter().filter(|agent| {
    role.takes(agent, held.account.as_deref())
      && agent.stands_on(node.as_deref())
      && held
        .agent_wanted
        .as_deref()
        .map_or_else(|| agent.open_to_unnamed(held.run_place()), |wanted| wanted == agent.name)
  });
  // Peak hours are each agent's own, judged ahead of its roads and never kept in `judged`, which agents share.
  let peaks = match held.under_way {
    true => Peaks::default(),
    false => Peaks::read(&ground.db, on.clone()).await.map_err(|why| why.error)?,
  };
  let mut judging = Judging {
    ground,
    held,
    role,
    peaks,
    now: peak_hours::now(),
    judged: vec![],
  };

  if held.provider.is_empty() {
    // An agent that follows its asker takes the request on its asking supervisor's road; one that names no road
    // takes none of a request no supervisor asked (docs/role-agents.md, 「An agent that follows its asker」).
    let followed = match (on.clone().any(|agent| role.follows(agent)), held.asked_by.as_deref()) {
      (true, Some(name)) => crate::supervisors::named(&ground.db, name)
        .await
        .map_err(faulted)?
        .as_ref()
        .and_then(|supervisor| supervisor.road()),
      _ => None,
    };
    let mut seats: Vec<Seat> = vec![];

    for agent in on {
      seats.extend(judging.own_road_seat(agent, followed.as_ref(), fallbacks).await?);
    }

    return Ok(seats);
  }

  let named: Vec<&RoleAgent> = on.clone().filter(|agent| agent.on(&held.provider, &held.model)).collect();
  let taken: Vec<&RoleAgent> = match named.is_empty() {
    false => named,
    // None on it first: the seats that hold it as a fallback, and those that name no road.
    true => on
      .filter(|agent| agent.entry().is_none() || agent.holds(&held.provider, &held.model))
      .collect(),
  };

  judging.named_road_seats(taken).await
}

// What the seats of one request are judged by.
struct Judging<'a> {
  ground: &'a Ground,
  held: &'a Request,
  role: &'a AgentRole,
  peaks: Peaks,
  now: i64,
  // One road, the login it names with it, is asked of its provider once, whichever agents stand on it.
  judged: Vec<RoadJudged>,
}

// One agent's roads as they are walked: what each refused road said and what the road taken came after.
#[derive(Default)]
struct Walk {
  refusals: Vec<String>,
  fell_back: Option<String>,
  moved: Option<(Option<crate::road::Road>, Entry)>,
  // The road refused last and why.
  before: Option<(String, String)>,
  in_use_spent: bool,
}

impl Walk {
  // The road at `at` answered; past the first, what it stands in for is said.
  fn taken(&mut self, agent: &RoleAgent, at: usize, road: &Entry) {
    if let (true, Some((road_words, why))) = (at > 0, &self.before) {
      self.fell_back = Some(format!(
        "on its fallback road {}/{} (fallback {at}), its road {road_words} cannot answer now: {}",
        road.provider,
        road.model,
        one_line(why)
      ));

      if self.in_use_spent {
        self.moved = Some((agent.road_in_use.clone(), road.clone()));
      }
    }
  }

  // The road refused; whether the road after it may be asked.
  fn refused(&mut self, road: &Entry, refused: Refused) -> bool {
    self.before = Some((format!("{}/{}", road.provider, road.model), refused.why.clone()));
    self.refusals.push(refused.why);
    refused.clear
  }

  fn seat(self, agent: &RoleAgent, road: Option<Entry>, passed_over: Option<String>) -> Seat {
    Seat {
      agent: agent.name.clone(),
      road: road.ok_or_else(|| self.refusals.join("; on its own road, ")),
      passed_over,
      fell_back: self.fell_back,
      moved: self.moved,
    }
  }
}

// A seat whose road was not walked: taken or refused as said.
fn bare_seat(agent: &RoleAgent, road: Result<Entry, String>) -> Seat {
  Seat {
    agent: agent.name.clone(),
    road,
    passed_over: None,
    fell_back: None,
    moved: None,
  }
}

impl Judging<'_> {
  // An agent's seat for a request that names no road; none for an agent with no road to ask.
  async fn own_road_seat(
    &mut self,
    agent: &RoleAgent,
    followed: Option<&Entry>,
    fallbacks: bool,
  ) -> Result<Option<Seat>, Fault> {
    // The asker's road first where the agent follows it, then the agent's own, which stands where no
    // supervisor's road does or where that road cannot answer now, then its fallbacks in order, each asked
    // only where the road before it cannot answer for a clear reason.
    let asker = followed.filter(|_| self.role.follows(agent));
    let asker_road = asker.map(|asker| format!("{}/{}", asker.provider, asker.model));
    // The agent's own road stands even where it is the asker's: its judgement is the asker's, read once, so a
    // refusal of no clear reason there gives way to no fallback.
    let roads: Vec<Entry> = agent.walk();

    if asker.is_none() && roads.is_empty() {
      return Ok(None);
    }

    let carrying = crate::supply::seat_logins(self.ground, agent).await;
    let mut walk = Walk::default();
    let mut taken: Option<Entry> = None;
    let mut asker_refused: Option<String> = None;

    if let Some(asker) = asker {
      let answered = match peak_refused(&self.peaks, agent, asker, self.now) {
        Some(refused) => Err(refused),
        None => answers_now(self.ground, self.role, asker, carrying, &mut self.judged).await?,
      };

      match answered {
        Ok(()) => taken = Some(asker.clone()),
        Err(refused) => {
          asker_refused = Some(refused.why.clone());
          walk.refusals.push(refused.why);
        }
      }
    }

    if taken.is_none() {
      for (at, road) in roads.iter().enumerate() {
        if at > 0 && !fallbacks {
          break;
        }

        let answered = match peak_refused(&self.peaks, agent, road, self.now) {
          Some(refused) => Err(refused),
          None => answers_in_list(self.ground, self.role, &roads, at, carrying, &mut self.judged).await?,
        };

        match answered {
          Ok(()) => {
            walk.taken(agent, at, road);
            taken = Some(road.clone());
            break;
          }
          Err(refused) => {
            if at == 0 {
              walk.in_use_spent = refused.spent;
            }

            if !walk.refused(road, refused) {
              break;
            }
          }
        }
      }
    }

    // The asker's road answered first where it was tried, so a refusal before a road taken is the asker's.
    let passed_over = match (&taken, &asker_road, &asker_refused) {
      (Some(_), Some(asker_road), Some(why)) => Some(format!(
        "it follows {}, whose road {asker_road} cannot answer now: {}",
        self.held.asked_by.as_deref().unwrap_or_default(),
        one_line(why)
      )),
      _ => None,
    };

    Ok(Some(walk.seat(agent, taken, passed_over)))
  }

  // An agent on the road the request names is judged on its own roads of that provider and model, the login each
  // names with it, in its order: each asked only where the one before it cannot answer for a clear reason, as the
  // run that goes out there walks it (docs/role-agents.md, 「An agent's roads」). An agent that names no road takes
  // the request's road as asked.
  async fn named_road_seats(&mut self, taken: Vec<&RoleAgent>) -> Result<Vec<Seat>, Fault> {
    let held = self.held;
    let mut seats: Vec<Seat> = vec![];
    let mut asked: Option<Result<Entry, String>> = None;

    for agent in taken {
      let own: Vec<Entry> = agent
        .walk()
        .into_iter()
        .filter(|road| road.provider == held.provider && road.model == held.model)
        .map(|road| Entry {
          effort: held.effort.clone().or(road.effort.clone()),
          ..road
        })
        .collect();

      let seat = match own.is_empty() {
        true => self.asked_road_seat(agent, &mut asked).await?,
        false => self.listed_road_seat(agent, &own).await?,
      };

      seats.push(seat);
    }

    Ok(seats)
  }

  // The seat of an agent that names no road of the request's: the road as asked, read once for every such agent.
  async fn asked_road_seat(
    &mut self,
    agent: &RoleAgent,
    asked: &mut Option<Result<Entry, String>>,
  ) -> Result<Seat, Fault> {
    let named = Entry {
      provider: self.held.provider.clone(),
      account: None,
      model: self.held.model.clone(),
      effort: None,
      thinking: None,
      thinking_budget: None,
      answer_tokens: None,
      advisor: None,
      subagent_model: None,
    };

    if let Some(refused) = peak_refused(&self.peaks, agent, &named, self.now) {
      return Ok(bare_seat(agent, Err(refused.why)));
    }

    let road = match asked {
      Some(road) => road.clone(),
      None => {
        let road = road_of(self.ground, self.held, self.role).await?;

        *asked = Some(road.clone());
        road
      }
    };

    Ok(bare_seat(agent, road))
  }

  async fn listed_road_seat(&mut self, agent: &RoleAgent, own: &[Entry]) -> Result<Seat, Fault> {
    let carrying = crate::supply::seat_logins(self.ground, agent).await;
    let in_use = agent.road();
    let mut walk = Walk::default();
    let mut chosen: Option<Entry> = None;

    for (at, road) in own.iter().enumerate() {
      let answered = match peak_refused(&self.peaks, agent, road, self.now) {
        Some(refused) => Err(refused),
        None => answers_now(self.ground, self.role, road, carrying, &mut self.judged).await?,
      };

      match answered {
        Ok(()) => {
          walk.taken(agent, at, road);
          chosen = Some(road.clone());
          break;
        }
        Err(refused) => {
          if at == 0 {
            walk.in_use_spent = refused.spent
              && in_use.as_ref().is_some_and(|in_use| {
                (&in_use.provider, &in_use.model, &in_use.account)
                  == (&road.provider, &road.model, &road.account)
              });
          }

          if !walk.refused(road, refused) {
            break;
          }
        }
      }
    }

    Ok(walk.seat(agent, chosen, None))
  }
}

/// The road a run of the role could go out on now over its switched-on seats, each seat's roads walked with its own
/// owner's logins and a fallback taken only where no seat's first road answers; else why every seat's roads cannot,
/// each seat named (docs/api.md, 「roles」).
pub async fn seat_answers(ground: &Ground, role: &AgentRole) -> Result<Result<Entry, String>, Fault> {
  let mut judged: Vec<RoadJudged> = vec![];
  let mut fallback: Option<Entry> = None;
  let mut refused: Vec<String> = vec![];
  let peaks = Peaks::read(&ground.db, &role.agents).await.map_err(|why| why.error)?;
  let now = peak_hours::now();

  for agent in role.agents.iter().filter(|agent| agent.enabled) {
    let roads = agent.walk();

    if roads.is_empty() {
      continue;
    }

    let carrying = crate::supply::seat_logins(ground, agent).await;
    let mut refusals: Vec<String> = vec![];

    for (at, road) in roads.iter().enumerate() {
      let answered = match peak_refused(&peaks, agent, road, now) {
        Some(refused) => Err(refused),
        None => answers_in_list(ground, role, &roads, at, carrying, &mut judged).await?,
      };

      match answered {
        Ok(()) if at == 0 => return Ok(Ok(road.clone())),
        Ok(()) => {
          fallback.get_or_insert_with(|| road.clone());
          break;
        }
        Err(Refused { why, clear, .. }) => {
          refusals.push(why);

          if !clear {
            break;
          }
        }
      }
    }

    refused.push(format!("{}: {}", agent.name, refusals.join("; on its own road, ")));
  }

  Ok(fallback.ok_or_else(|| refused.join("\n")))
}

// A road passed for its agent's peak hours: a clear reason, the road itself not spent, so the agent's road in use
// stays.
fn peak_refused(peaks: &Peaks, agent: &RoleAgent, road: &Entry, now: i64) -> Option<Refused> {
  peaks.closed(agent, road, now).map(|closed| Refused {
    why: closed.reason,
    clear: true,
    spent: false,
  })
}

// What the road at `at` of a seat's list answers: one that answers but stands blocked for a refused access or a
// limit gives way to the road after it, where the list holds one; an outage block gives way to nothing.
async fn answers_in_list(
  ground: &Ground,
  role: &AgentRole,
  roads: &[Entry],
  at: usize,
  user: Carrying,
  judged: &mut Vec<RoadJudged>,
) -> Result<Result<(), Refused>, Fault> {
  let answered = answers_now(ground, role, &roads[at], user, judged).await?;

  if answered.is_ok()
    && at + 1 < roads.len()
    && let Some(why) = clear_block(ground, &roads[at]).await
  {
    return Ok(Err(Refused {
      why,
      clear: true,
      spent: true,
    }));
  }

  Ok(answered)
}

// A road's sentence, which runs over several lines, on one line as a log keeps it.
fn one_line(why: &str) -> String {
  why.lines().map(str::trim).filter(|line| !line.is_empty()).collect::<Vec<_>>().join(" ")
}

/// The block standing on a road for a refused access or a limit, as the reason its agent's fallback stands in for
/// it, where one stands; a block an outage left is none (docs/role-agents.md, 「An agent's fallback roads」).
pub async fn clear_block(ground: &Ground, road: &Entry) -> Option<String> {
  let selection = format!("{}::{}", road.provider, road.model);
  let standing = crate::queue::routes::standing_block(&ground.db, &selection, crate::now_ms())
    .await
    .ok()??;
  let kind = standing.kind.as_deref()?;

  (kind == crate::road::BlockKind::Access.word() || kind.starts_with("limit"))
    .then(|| format!("its road is blocked for {kind}: {}", standing.reason))
}

// One road's answer kept for the agents a request is judged on: the road, whom its run is for, and the answer.
type RoadJudged = (Entry, Carrying, Result<(), Refused>);

// Whether a road can take the request now, judged as it stands, the login it names with it, for whom the run on it is,
// and asked once however many agents stand on it: `judged` keeps each road's answer, two roads on one provider and
// model that name different logins, or whose runs are for different owners, answering apart.
async fn answers_now(
  ground: &Ground,
  role: &AgentRole,
  road: &Entry,
  user: Carrying,
  judged: &mut Vec<RoadJudged>,
) -> Result<Result<(), Refused>, Fault> {
  let same = |seen: &Entry, whose: &Carrying| {
    seen.provider == road.provider
      && seen.account == road.account
      && seen.model == road.model
      && *whose == user
  };

  if let Some((_, _, answers)) = judged.iter().find(|(seen, whose, _)| same(seen, whose)) {
    return Ok(answers.clone());
  }

  let answers = match judged_entry(ground, Some(road), role, &role.order, user).await? {
    Ok(_) => most_runs_met(&ground.db, road).await?.map_or(Ok(()), |why| {
      Err(Refused {
        why,
        clear: true,
        spent: false,
      })
    }),
    Err(refused) => Err(refused),
  };

  judged.push((road.clone(), user, answers.clone()));

  Ok(answers)
}

/// Why a road on the registry cannot take one more run now, where its registration's most runs at once stand let
/// in on it at work, each a send on the model: a clear reason, which the request waits out in its line or passes to another road, and which ends no
/// run already let in (docs/own-llm.md, 「What a registration holds」).
async fn most_runs_met<C: ConnectionTrait>(db: &C, road: &Entry) -> Result<Option<String>, Fault> {
  if road.provider != crate::control::registry::PROVIDER {
    return Ok(None);
  }

  let name = road.model.split_once('@').map_or(road.model.as_str(), |(name, _)| name);
  let Some(held) = crate::control::registry::registration(db, name)
    .await
    .map_err(|refused| refused.error)?
  else {
    return Ok(None);
  };

  if held.most_at_once().is_none() {
    return Ok(None);
  }

  let runs = runs_at_work_on(db, name).await?;

  Ok(crate::watches::availability::most_runs_met(
    &held,
    usize::try_from(runs).unwrap_or_default(),
  ))
}

/// How many runs stand let in on a registration now, by its name or pinned to one of its nodes, a job waiting
/// between its sends among them.
pub async fn runs_let_in_on<C: ConnectionTrait>(db: &C, registration: &str) -> Result<i64, Fault> {
  count_on(db, registration, "TRUE").await
}

/// How many runs let in on a registration are at work now, each a send on the model: a job standing resting or
/// under review counts for none, and one whose item's close merged its commit counts while its
/// send is on the model (docs/own-llm.md, 「What a registration holds」).
pub async fn runs_at_work_on<C: ConnectionTrait>(db: &C, registration: &str) -> Result<i64, Fault> {
  count_on(db, registration, crate::job_facts::ON_MODEL).await
}

async fn count_on<C: ConnectionTrait>(db: &C, registration: &str, condition: &str) -> Result<i64, Fault> {
  Ok(
    one(
      db,
      &format!(
        r#"SELECT COUNT(*) AS "runs" FROM "role_slot_requests"
           WHERE "state" = 'active' AND "provider" = $1 AND ("model" = $2 OR "model" LIKE $3) AND {condition}"#
      ),
      vec![
        crate::control::registry::PROVIDER.into(),
        registration.into(),
        format!("{registration}@%").into(),
      ],
    )
    .await
    .map_err(faulted)?
    .map(|row| row.try_get::<i64>("", "runs"))
    .transpose()
    .map_err(faulted)?
    .unwrap_or_default(),
  )
}
