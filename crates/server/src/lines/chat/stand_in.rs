//! The chat's send composed for one stand-in step, one method for each road it can go out on.

use super::*;

/// The chat's send composed for one stand-in step: the agent's own program on the step's road, on the chat
/// line's system prompt, tools and MCP configuration, and the send's variables handed to its run beside a
/// command that keeps them out of the program's identity. A stand-in's program is handed the process's own
/// environment and none of Claude Code's launch variables.
pub async fn compose_stand_in(
  ground: &Ground,
  machine: &Machine,
  run: &ChatRun,
  step: &Step,
  door: &Door,
  answers: &[i64],
  began: i64,
) -> Result<ComposedSend, Refusal> {
  // A program that is a harness of its own takes its tools whole or not at all, so it cannot hold a limited
  // supervisor to the built-in tools its limit keeps (docs/supervisors.md, 「What each capability stands for」).
  if run.tools_kept.is_some() && !matches!(door, Door::Gateway { .. } | Door::Claude { .. }) {
    return Err(fault(format!(
      "{} holds a tool limit, so its sends go out on Claude Code alone and never on a harness of its own.",
      run.agent
    )));
  }

  let stand_in = StandIn {
    ground,
    machine,
    run,
    step,
    env: stand_in_env(run, answers, began),
    opened: run.opens.clone().unwrap_or_else(|| uuid::Uuid::new_v4().to_string()),
    effort: Some(step.effort.clone()).filter(|effort| !effort.is_empty()),
    began,
  };

  match door {
    Door::Codex { thread } => stand_in.on_codex(thread.as_deref()),
    Door::Inbox { provider } => stand_in.on_inbox(provider).await,
    Door::Gateway { held, placement } => stand_in.on_gateway(held, placement.as_ref()).await,
    Door::Claude { login } => stand_in.on_claude(login.as_deref()).await,
  }
}

fn stand_in_env(run: &ChatRun, answers: &[i64], began: i64) -> BTreeMap<String, String> {
  let mut env: BTreeMap<String, String> = run
    .env
    .iter()
    .filter(|(name, _)| {
      !CLAUDE_CODE.launch.variables.contains_key(*name)
        && name.as_str() != super::super::claude::THINKING_TOKENS
    })
    .map(|(name, value)| (name.clone(), value.clone()))
    .collect();

  env.insert(
    "BMO_RUN_MESSAGES".to_owned(),
    answers.iter().map(i64::to_string).collect::<Vec<_>>().join(","),
  );
  env.insert("BMO_RUN_BEGAN".to_owned(), began.to_string());

  env
}

// A session the road no longer holds is no session to resume: the send opens one of its own, as a fresh
// session would, on the words that carry what the named one held where the run names them. This is how a
// session left on another road or a deleted one is let go.
fn resumed_under(run: &ChatRun, home: &Path, cwd: &str) -> ChatRun {
  let kept = run.resume.as_ref().is_some_and(|id| {
    ClaudeCode::records_under(home, Path::new(cwd), id).iter().any(|record| record.exists())
  });

  match (run.resume.as_ref(), kept, run.resume_else.as_deref()) {
    (Some(_), false, Some(instead)) => ChatRun {
      resume: None,
      prompt: instead.to_owned(),
      ..run.clone()
    },
    (Some(_), false, None) => ChatRun {
      resume: None,
      ..run.clone()
    },
    _ => run.clone(),
  }
}

// A send composed for one stand-in step, before the road it goes out on is chosen.
struct StandIn<'a> {
  ground: &'a Ground,
  machine: &'a Machine,
  run: &'a ChatRun,
  step: &'a Step,
  env: BTreeMap<String, String>,
  // The id a session this send opens is given.
  opened: String,
  effort: Option<String>,
  began: i64,
}

impl StandIn<'_> {
  fn composed(
    &self,
    command: ResidentCommand,
    session: String,
    effort: Option<String>,
    prompt: String,
  ) -> ComposedSend {
    ComposedSend {
      system_path: self.run.system_path.clone(),
      command,
      session,
      prompt,
      model: self.step.model.clone(),
      effort,
      placement: None,
      window: None,
      account: None,
      began: self.began,
      run_env: None,
      given: None,
    }
  }

  // The run as the road describes it, which a loop reads its send by.
  fn described(&self, delivery: &str, keep: bool, resume: Option<&str>) -> serde_json::Value {
    let mut given =
      serde_json::to_value(self.run.stand_in(&self.step.model, &self.step.effort, delivery, keep))
        .unwrap_or(serde_json::Value::Null);

    given["prompt"] = serde_json::json!(self.run.prompt);
    given["resumeSessionId"] = serde_json::json!(resume);
    given["env"] = serde_json::json!(self.env);
    given
  }

  fn on_codex(self, thread: Option<&str>) -> Result<ComposedSend, Refusal> {
    let run = self.run;
    let shape = Shape::of_line(
      run.line,
      &self.step.model,
      &self.step.effort,
      run.thinking,
      &run.cwd,
      Some(run.system_path.clone()),
      Some(run.mcp_config.clone()),
      &run.tools_shown,
      &run.tools_allowed,
    );
    let command = resident_command_of(&shape, thread, &self.env)?;
    let given = self.described("input", true, thread);
    let session = thread.map_or_else(|| self.opened.clone(), str::to_owned);

    Ok(ComposedSend {
      given: Some(given),
      run_env: Some(self.env.clone()),
      ..self.composed(command, session, self.effort.clone(), run.prompt.clone())
    })
  }

  async fn on_inbox(self, provider: &str) -> Result<ComposedSend, Refusal> {
    let (ground, run, step) = (self.ground, self.run, self.step);
    // The program in the pane is dsh, so the chat's tools paragraph names dsh's own tools.
    let system = run.system_on(ground, "dsh", &super::super::dsh::SESSION_TOOLS)?;
    // The chat line's session folds itself at its fold ratio; a thrown-away session's place keeps dsh's own.
    let compact_at = if run.line == LINE {
      super::super::dsh::compact_share(ground, &run.agent, provider).await
    } else {
      None
    };
    let laid = Composed {
      line: run.line,
      provider,
      system: Some(&system),
      rules: None,
      shown: Some(&run.tools_shown),
      allowed: Some(&run.tools_allowed),
      cwd: &run.cwd,
      model: &step.model,
      effort: &step.effort,
      chosen: run.reasoning.level.is_some(),
      thinking: run.thinking,
      mcp: Some(&run.mcp_config),
      compact_at,
    };
    let command = inbox_command(ground, self.machine, provider, &run.place, &run.agent, &laid, &self.env)?;

    Ok(ComposedSend {
      given: Some(serde_json::json!({ "prompt": run.prompt })),
      run_env: Some(self.env.clone()),
      ..self.composed(command, self.opened.clone(), None, run.prompt.clone())
    })
  }

  async fn on_gateway(
    mut self,
    held: &GatewayModel,
    placement: Option<&String>,
  ) -> Result<ComposedSend, Refusal> {
    // Claude Code on the gateway names its records after its folder's real path as on its own road.
    let cwd = claude_folder(self.ground, self.run)?;
    let sent_run = resumed_under(self.run, &held.home, &cwd);
    let (mut command, _) = gateway_command(
      self.ground,
      self.machine,
      held,
      self.asked_of_gateway(&sent_run, held, &cwd),
      self.step.answer_tokens,
      placement.cloned(),
      |name, effort, thinking, settings| self.gateway_args(&sent_run, (name, effort, thinking), settings),
    )
    .await?;

    // The road composes the program's environment of its own, so the run hands it names by name: the run's
    // own, its job's mark among them, which stand apart from the program's identity and in the place's run
    // record; the record's; and the supervisor's, which say whom the program acts as and whose key it spends.
    // A name the road owns, its address, its key and its model among them, is never carried over by a run.
    command.env.extend(std::mem::take(&mut self.env).into_iter().filter(|(name, _)| {
      is_run_variable(name)
        || name == super::super::agent_plugin::ROOM_SKILLS_VARIABLE
        || token::RECORD_VARIABLES.contains(&name.as_str())
        || crate::supervisors::SUPERVISOR_VARIABLES.contains(&name.as_str())
    }));

    let session = sent_run.resume.clone().unwrap_or_else(|| self.opened.clone());

    Ok(ComposedSend {
      placement: placement.cloned(),
      window: Some(Window {
        context_tokens: held.context_tokens,
        home: held.home.clone(),
      }),
      ..self.composed(command, session, self.effort.clone(), sent_run.prompt.clone())
    })
  }

  // What the gateway road is asked of the step.
  fn asked_of_gateway<'a>(
    &'a self,
    sent_run: &'a ChatRun,
    held: &GatewayModel,
    cwd: &'a str,
  ) -> OnGateway<'a> {
    let step = self.step;
    let (claude_effort, backend_effort, thinking) = match held.road {
      Some(road) => (
        harness_providers::provider(road).and_then(|provider| provider.claude_effort(&step.effort)),
        Some(step.effort.as_str()),
        Some(step.thinking),
      ),
      None => (None, None, None),
    };
    // A role's run on the worker line stands on the line whole, as on Claude Code's own road: its settings
    // and their hooks, its own guard among them, and its co-workers resolved on the road's provider.
    let worker = sent_run.worker.as_deref();

    OnGateway {
      agent: &sent_run.agent,
      place: &sent_run.place,
      model: &step.model,
      effort: &step.effort,
      cwd,
      settings: worker.map(|worker| read_settings(&worker.settings)).unwrap_or_default(),
      holds: Holds {
        shell_guard: worker.is_none(),
        ..Holds::of_line(sent_run.line)
      },
      sampling: None,
      // The supervisor's and a gate's runs are asked as the role their work key names, where it names one.
      role: policy::work_keys::WORK_KEYS
        .profile(&sent_run.agent)
        .and_then(|profile| profile.prefix_role.as_deref()),
      card_terms: sent_run.cards.terms.clone(),
      thinking,
      thinking_budget: step.thinking_budget,
      claude_effort,
      backend_effort,
      compact_at: worker.and_then(|worker| worker.compact_at),
    }
  }

  // The program's arguments on the gateway, under the name, effort and thinking the road answers with.
  fn gateway_args(
    &self,
    sent_run: &ChatRun,
    (name, effort, thinking): (&str, &str, bool),
    settings: &Path,
  ) -> Result<Vec<String>, Refusal> {
    // A step on a provider that takes no advisor carries none, whatever the run's own road names.
    let advised =
      harness_providers::provider(&self.step.provider).is_some_and(|provider| provider.takes_advisor());

    match sent_run.worker.as_deref() {
      Some(worker) => {
        let sent = WorkerRun {
          model: name.to_owned(),
          effort: effort.to_owned(),
          thinking,
          thinking_budget: self.step.thinking_budget,
          advisor: worker.advisor.clone().filter(|_| advised),
          ..worker.clone()
        };
        let session = match &sent_run.resume {
          Some(resumed) => Session::Resume(resumed.clone()),
          None => Session::Open(self.opened.clone()),
        };

        super::super::claude::worker_args(&sent, settings, Some(&session))
      }
      None => {
        let sent = ChatRun {
          model: name.to_owned(),
          effort: effort.to_owned(),
          thinking,
          advisor: sent_run.advisor.clone().filter(|_| advised),
          ..sent_run.clone()
        };

        resident_args(&sent, settings, &self.opened)
      }
    }
  }

  async fn on_claude(mut self, login: Option<&Account>) -> Result<ComposedSend, Refusal> {
    let (ground, run) = (self.ground, self.run);
    let cwd = claude_folder(ground, run)?;
    let home = login
      .and_then(|login| login.credential.own_home())
      .map_or_else(|| ClaudeCode::machine_config_dir(self.machine), Path::to_path_buf);
    // A session the login's records no longer hold is no session to resume, as on the gateway, and the fresh
    // one opens on the words that carry what it held.
    let resumed = resumed_under(run, &home, &cwd);
    let place = Place::of(&ground.roots.data, &run.place);
    // A role's run on the worker line stands on the line whole, its settings and their hooks among it.
    let worker = run.worker.as_deref();
    let holds = Holds {
      shell_guard: worker.is_none(),
      max_subagents: crate::notice_settings::max_subagents(&ground.db).await,
      ..Holds::of_line(run.line)
    };
    let given = worker.map(|worker| read_settings(&worker.settings)).unwrap_or_default();
    let settings = write_place_settings(&place.path, given, &status_root(ground), holds)?;
    let args = self.claude_args(&resumed, &settings)?;
    let handed = self.claude_env(login, &place)?;
    let command = ResidentCommand {
      args,
      cwd: PathBuf::from(&cwd),
      env: handed.into_iter().filter_map(|(name, value)| Some((name, value?))).collect(),
      login_file: Some(config_file(&home)),
    };
    let session = resumed.resume.clone().unwrap_or_else(|| self.opened.clone());

    Ok(ComposedSend {
      account: login.map(|login| login.id.clone()),
      ..self.composed(command, session, self.effort.clone(), resumed.prompt.clone())
    })
  }

  fn claude_args(&self, resumed: &ChatRun, settings: &Path) -> Result<Vec<String>, Refusal> {
    let step = self.step;

    match self.run.worker.as_deref() {
      Some(worker) => {
        let sent = WorkerRun {
          model: step.model.clone(),
          effort: step.effort.clone(),
          thinking: step.thinking,
          ..worker.clone()
        };
        let session = match &resumed.resume {
          Some(resumed) => Session::Resume(resumed.clone()),
          None => Session::Open(self.opened.clone()),
        };

        super::super::claude::worker_args(&sent, settings, Some(&session))
      }
      None => {
        let sent = ChatRun {
          model: step.model.clone(),
          effort: step.effort.clone(),
          thinking: step.thinking,
          thinking_budget: step.thinking_budget,
          resume: resumed.resume.clone(),
          ..self.run.clone()
        };

        resident_args(&sent, settings, &self.opened)
      }
    }
  }

  // The variables the program on Claude Code's own road is handed.
  fn claude_env(
    &mut self,
    login: Option<&Account>,
    place: &Place,
  ) -> Result<BTreeMap<String, Option<String>>, Refusal> {
    let (run, step) = (self.run, self.step);
    let runs = Runs::of_place(&self.ground.roots.data, &place.path);
    let mut handed = command_env(&run.env, login, &runs, step.thinking, step.thinking_budget)?;
    super::super::claude::name_subagent_model(&mut handed, run.subagent_model.as_deref());

    // A role's run compacts inside a send at its seat's threshold (docs/sessions.md, 「Session compaction」).
    if let Some(threshold) = run.worker.as_deref().and_then(|worker| worker.compact_at) {
      handed.insert(
        super::super::claude::COMPACT_SHARE.to_owned(),
        Some(super::super::standing::threshold_share(threshold)),
      );
    }

    // The send's own variables over the login's, never a variable of the process that would stand over it.
    handed.extend(
      std::mem::take(&mut self.env)
        .into_iter()
        .filter(|(name, _)| name.starts_with("BMO_RUN_"))
        .map(|(name, value)| (name, Some(value))),
    );
    handed.insert(
      agent_host::place::STDERR_VARIABLE.to_owned(),
      Some(place.path.join("stderr.log").to_string_lossy().into_owned()),
    );

    Ok(handed)
  }
}
