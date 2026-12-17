//! What a failed Claude send was: a full window, a login gone, a run that died, and how each travels.

use agency_server::job_run::claude::failure::*;

#[test]
fn a_full_window_is_a_limit_with_the_reset_it_names() {
  assert_eq!(
    of_unanswered("Claude AI usage limit reached|1791430000", "job-worker"),
    Failure::Limit {
      resets_at: Some(1_791_430_000),
      account: None,
      silenced: false,
      named: None,
      model: None,
    }
  );
  assert_eq!(
    of_unanswered("You've hit your session limit · resets 3pm", "job-worker"),
    Failure::Limit {
      resets_at: None,
      account: None,
      silenced: false,
      named: Some("session".into()),
      model: None,
    }
  );
}

// The CLI names one model's limit by the model's family word, a word of its id; a window's name, a version
// number or no name at all names no model.
#[test]
fn a_limit_named_for_a_model_is_told_from_the_logins_own() {
  let fable =
    "You've reached your Fable limit. Run /usage-credits to continue or switch models with /model.";

  assert_eq!(limit_named(fable).as_deref(), Some("Fable"));
  assert_eq!(of_errored(fable, None, "job-worker"), Failure::limit(None, Some("Fable".into())));
  assert_eq!(limit_named("You've hit your limit · resets 7pm"), None);
  assert!(names_model("Fable", "claude-fable-5-2"));
  assert!(!names_model("Fable", "claude-opus-5-5"));
  assert!(!names_model("session", "claude-fable-5-2"));
  assert!(!names_model("5 hour", "claude-opus-5-5"));
}

#[test]
fn a_login_gone_is_read_off_the_last_line_and_named_by_the_key() {
  let failed = of_unanswered("banner\n\nInvalid API key · Please run /login\n", "job-worker");

  assert_eq!(
    failed,
    Failure::Account {
      failure: AccountFailure::Login,
      detail: "job-worker: banner\nInvalid API key · Please run /login".to_owned(),
    }
  );
  assert_eq!(failed.account_failure(), Some(AccountFailure::Login));

  // A long-lived token expired or revoked, in the words the CLI says it.
  for said in [
    "OAuth token has expired",
    "Failed to authenticate: OAuth token revoked.",
    "Invalid bearer token",
  ] {
    assert_eq!(
      of_unanswered(said, "job-worker").account_failure(),
      Some(AccountFailure::Login),
      "{said}"
    );
  }
}

#[test]
fn anything_else_died_with_the_tail_of_what_it_said() {
  let failed =
    of_unanswered("\x1b[31m────\x1b[0m\nNo conversation found with session ID x\n", "job-worker");

  assert_eq!(
    failed,
    Failure::Died {
      ending: RunEnding::Exit { code: 1 },
      said: Some("No conversation found with session ID x".to_owned()),
      message: "claude exited with code 1: No conversation found with session ID x".to_owned(),
    }
  );
  assert_eq!(failed.account_failure(), None);
}

#[test]
fn a_long_text_keeps_its_tail_from_a_whole_line() {
  let long = format!("{}\n{}", "a".repeat(10), "b".repeat(FAILURE_TEXT_LIMIT));
  let kept = failure_text(&format!("{long}\nlast"));

  assert!(kept.starts_with("…\n"));
  assert!(kept.ends_with("last"));
}

#[test]
fn a_failure_travels_by_its_kind() {
  assert_eq!(
    serde_json::to_value(Failure::Limit {
      resets_at: Some(5),
      account: None,
      silenced: false,
      named: None,
      model: None,
    })
    .unwrap(),
    serde_json::json!({ "kind": "limit", "resetsAt": 5 })
  );
  assert_eq!(
    serde_json::to_value(of_unanswered("boom", "k")).unwrap(),
    serde_json::json!({ "kind": "died", "ending": { "kind": "exit", "code": 1 }, "said": "boom", "message": "claude exited with code 1: boom" })
  );
}

// A connection refused — the model gateway restarting with a deploy among them — is the service not answering,
// as a server error is; a request refused for its shape is the work's own.
#[test]
fn a_refused_connection_is_an_outage_and_a_request_refused_for_its_shape_is_the_work_s() {
  let refused = "API Error: Connection refused — a firewall or proxy may be blocking it (ECONNREFUSED)";

  assert_eq!(of_errored(refused, None, "bmo").account_failure(), Some(AccountFailure::Outage));
  assert!(!request_refused(refused, Some("server_error")));
  assert!(!request_refused("API Error: 503 Service is too busy", Some("server_error")));
  assert!(request_refused("API Error: 400 messages must alternate", None));
  assert!(request_refused("API Error: 422 unprocessable", None));
  assert!(request_refused("anything", Some("invalid_request")));
  assert!(request_refused("anything", Some("max_output_tokens")));
  assert!(!request_refused("API Error: 429 too many requests", Some("rate_limit")));
}

// The Anthropic API refuses every request on a key not scoped to a workspace with a 400: that is the key's
// refusal, read as a refused login, and no request's shape.
#[test]
fn a_key_not_scoped_to_a_workspace_is_a_refused_login_and_no_request_s_shape() {
  let unscoped = r#"API Error: 400 litellm.BadRequestError: AnthropicException - {"type":"error","error":{"type":"invalid_request_error","message":"This API key is not scoped to a workspace, so this request must include the anthropic-workspace-id header with the ID of the workspace to use."}}"#;

  assert!(!request_refused(unscoped, Some("invalid_request")));
  assert_eq!(of_errored(unscoped, None, "bmo").account_failure(), Some(AccountFailure::Login));
}

// The endpoint answers in HTTP status codes rather than in a subscription's words: a refused key or a
// spent balance waits for a person, and too many requests at once is a short limit. The text is what
// DeepSeek answered with, in the line Claude Code 2.1.304 writes around it.
#[test]
fn an_endpoints_refusals_are_read_as_its_accounts_and_never_as_the_works() {
  let refused = "API Error: 401 Authentication Fails, Your api key: ****0000 is invalid (request_id: cf3dd8cd-e802-4102-bd4d-e573aa73c839)";

  // The interactive line the resident program leaves, and the line a print run leaves.
  for said in [format!("Please run /login · {refused}"), format!("Failed to authenticate. {refused}")] {
    for failed in [of_unanswered(&said, "bmo"), of_errored(&said, None, "bmo")] {
      assert_eq!(failed.account_failure(), Some(AccountFailure::Login), "{said}");
    }
  }

  // The balance spent, as the endpoint's documented error shape names it, rendered and raw.
  for said in [
    "API Error: 402 Insufficient Balance",
    r#"API Error: {"error":{"message":"Insufficient Balance","type":"unknown_error","param":null,"code":"invalid_request_error"}}"#,
  ] {
    assert_eq!(of_errored(said, None, "bmo").account_failure(), Some(AccountFailure::Login), "{said}");
  }

  // A body read without a status in front is still its key refused.
  assert_eq!(
    of_errored(
      r#"API Error: {"error":{"message":"Authentication Fails, Your api key: ****0000 is invalid","type":"authentication_error","param":null,"code":"invalid_request_error"}}"#,
      None,
      "bmo"
    )
    .account_failure(),
    Some(AccountFailure::Login)
  );

  // Too many requests at once is a short rest, never a work failure.
  assert_eq!(
    of_errored(
      "API Error: Request rejected (429) · this may be a temporary capacity issue.",
      None,
      "bmo"
    ),
    Failure::Limit {
      resets_at: None,
      account: None,
      silenced: false,
      named: None,
      model: None,
    }
  );
  assert_eq!(
    of_unanswered("API Error: Request rejected (429) · Rate limit reached", "bmo").account_failure(),
    Some(AccountFailure::Limit)
  );
}

// A 403 is the account's own refusal, the firewall in front of the API answering it among them, read so
// whether the CLI asks for `/login` beside it or not, and in its own words.
#[test]
fn a_403_is_the_account_s_refusal_whatever_stands_beside_it() {
  // The resident program's line, and the line a print run of the CLI leaves.
  for said in [
    "Please run /login · API Error: 403 Attention Required! | Cloudflare",
    "Failed to authenticate. API Error: 403 Attention Required! | Cloudflare",
  ] {
    for failed in [of_unanswered(said, "coder"), of_errored(said, None, "coder")] {
      assert_eq!(failed.account_failure(), Some(AccountFailure::Login), "{said}");
      assert_eq!(failed.message(), format!("coder: {said}"));
    }
  }
}

#[test]
fn a_server_error_is_an_outage_and_every_failure_names_its_cause_in_english() {
  assert_eq!(
    of_errored("API Error: 529 overloaded", None, "k").account_failure(),
    Some(AccountFailure::Outage)
  );

  let untrusted = Failure::Untrusted {
    folder: "/work".into(),
    config: "/home/tester/.claude.json".into(),
  };

  assert!(untrusted.cause().starts_with("JobFolderUntrusted: Claude Code did not get past"));
  assert!(
    untrusted.message().contains("/work") && untrusted.message().contains("/home/tester/.claude.json")
  );
  assert!(Failure::Exhausted { attempted: vec![] }.message().is_ascii());
}

// The Anthropic API's credit spent reaches the run as Claude Code's whole text with no status in front: a balance
// refused, read as a refused login, so its road gives way to its agent's fallback.
#[test]
fn the_anthropic_api_s_credit_spent_is_a_refused_balance() {
  assert_eq!(
    of_errored("Credit balance is too low", None, "bmo").account_failure(),
    Some(AccountFailure::Login)
  );
  assert!(!request_refused("Credit balance is too low", None));
}

// A full window is a full window whatever words the program chose beside it: the weekly limit's sentence
// carries no wording the patterns know, and the kind the failure names decides on its own. Both are the
// login's window full, so the job goes to the next road rather than standing at the menu.
#[test]
fn a_rate_limit_is_the_login_s_window_whatever_words_it_wore() {
  let weekly = "You've hit your weekly limit · resets Oct 16, 6am (Asia/Seoul)";

  assert_eq!(
    of_errored(weekly, Some("rate_limit"), "job-worker"),
    Failure::limit(None, Some("weekly".into()))
  );
  assert_eq!(
    of_errored(weekly, Some("rate_limit"), "job-worker").account_failure(),
    Some(AccountFailure::Limit)
  );

  // The kind names the window where the words say nothing of one.
  for said in ["the request failed", "API Error: something the CLI never said"] {
    let failed = of_errored(said, Some(RATE_LIMIT_KIND), "job-worker");

    assert_eq!(failed, Failure::limit(None, None), "{said}");
    assert_eq!(failed.account_failure(), Some(AccountFailure::Limit), "{said}");
  }

  // The kind alone decides: without it the same words are no window.
  assert_eq!(
    of_errored("the request failed", None, "job-worker").account_failure(),
    None,
    "a plain error stays a plain error"
  );
}

// The door's own reading of a run apart hands a rate_limit ending to the same classification, so a job's
// send that ended at the limit menu is a limit failure and its road moves on.
#[test]
fn the_errored_kind_a_run_apart_ends_on_is_the_same_limit() {
  use agency_server::door::apart::answered;
  use agency_server::door::resident::Ending;

  let failed = answered(
    Ending::Errored {
      error: "You've hit your weekly limit · resets Oct 16, 6am (Asia/Seoul)".to_owned(),
      kind: Some(RATE_LIMIT_KIND.to_owned()),
    },
    "job-1",
  )
  .expect_err("an errored ending is no answer");

  assert_eq!(failed.account_failure(), Some(AccountFailure::Limit));
  assert_eq!(failed, Failure::limit(None, Some("weekly".into())));

  // The kind alone carries the judgement through the door's reading too.
  let said = answered(
    Ending::Errored {
      error: "the request failed".to_owned(),
      kind: Some(RATE_LIMIT_KIND.to_owned()),
    },
    "job-1",
  )
  .expect_err("a rate_limit is a window whatever it said");

  assert_eq!(said.account_failure(), Some(AccountFailure::Limit));
}
