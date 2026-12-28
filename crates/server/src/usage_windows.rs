//! The accounts' usage windows as agency keeps them (docs/usage-windows.md): the keeping on agency's store
//! with the readers this machine runs, the registered Claude logins those readers ask for, the run of the
//! CLI that renews a login the Claude reader finds expired, each provider's balance as its member declares
//! the reading, and a send's answer kept under the login that answered.

use std::borrow::Cow;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::{Pin, pin};
use std::sync::{Arc, OnceLock, Weak};

use std::time::Duration;

use harness_providers::balance::{OffersBalance, key_in_file};
use harness_providers::{Machine, Provider};
use policy::resident_run::RESIDENT_RUN;
use sea_orm::DatabaseConnection;
use serde_json::{Value, json};
use tokio::time::Instant;
use usage_windows::balance::{Asking, Balance, BalanceAsk, BalanceReader, BalanceSource, Requests};
use usage_windows::claude::{ClaudeAccounts, Login, Logins, Renewals};
use usage_windows::codex::CodexReader;
use usage_windows::{Keeping, Reader, Slot, Window};

use crate::control::claude_accounts::{self, Account, Credential, SEED_ACCOUNT, accounts};
use crate::door::place_run::{ProgramLogin, StatusRecord, status_at, status_newest_since};
use crate::door::record::{CLAUDE_CODE, Reply, ReplyWindow, status_figures};
use crate::door::resident::account_of_login;
use crate::events::{Bus, Named};
use crate::job_run::claude::failure::AccountFailure;
use crate::job_run::claude::renewal;
use crate::keepalive::logins;
use crate::now_ms;
use crate::places::{Ground, locks};

const CODEX: &str = "codex";

/// The event that says a provider's usage windows may have moved: a send's reading kept, or a reader's pass
/// (docs/api.md, 「Events」).
pub const READING_MOVED: &str = "usage.changed";

/// Every registered Claude directory account, on or off, as the store holds it now: the accounts the reader
/// asks of.
struct StoreLogins {
  db: DatabaseConnection,
  data_root: PathBuf,
}

impl Logins for StoreLogins {
  fn logins(&self) -> Pin<Box<dyn Future<Output = Result<Vec<Login>, String>> + Send + '_>> {
    Box::pin(async move {
      let held = accounts(&self.db).await.map_err(|refused| refused.error)?;

      Ok(window_logins(held, &self.data_root, now_ms()))
    })
  }
}

/// The logins the Claude account reader asks of, one each directory account whose
/// credential stands on this machine: a person's login signed in on their node is read off its sends'
/// answers alone (docs/supply.md, 「Signing a person's login in」). Nor is an ended login a token backs,
/// marked or past its end at `now`, which the endpoint would only refuse.
pub fn window_logins(held: Vec<Account>, data_root: &Path, now: i64) -> Vec<Login> {
  let ended = |account: &Account| {
    account.needs_login_at.is_some()
      || claude_accounts::login_end(account).is_some_and(|end| end <= now as f64)
  };

  held
    .into_iter()
    .filter(|account| !account.on_own_node())
    .filter(|account| !(account.backed_by_token(data_root) && ended(account)))
    .filter_map(|account| {
      Some(Login {
        credential_file: account.credential.window_credential()?,
        account: window_account(&account).to_owned(),
      })
    })
    .collect()
}

// The account a reader's slot names an account by.
fn window_account(account: &Account) -> &str {
  if account.id.is_empty() { SEED_ACCOUNT } else { &account.id }
}

/// The run of the CLI the Claude account reader asks on a directory account's login it finds expired or
/// refused (docs/usage-windows.md, 「The Claude account reader」), on the ground the readers pass on once
/// they stand on one; none runs before.
#[derive(Clone, Default)]
pub struct LoginRenewals(Arc<OnceLock<Weak<Ground>>>);

impl LoginRenewals {
  /// The ground the runs go out on, from now on.
  pub fn stand_on(&self, ground: &Arc<Ground>) {
    let _ = self.0.set(Arc::downgrade(ground));
  }
}

impl Renewals for LoginRenewals {
  fn renew(&self, account: &str) -> Pin<Box<dyn Future<Output = Result<(), String>> + Send + 'static>> {
    let ground = self.0.get().and_then(Weak::upgrade);
    let account = account.to_owned();

    Box::pin(async move {
      let ground = ground.ok_or("no ground stands to run the CLI on")?;

      renew_login(&ground, &account).await
    })
  }
}

/// One run of Claude Code on a directory account's own login, so the CLI renews its token as it goes out
/// (`renewal::run`), under the account's renewal lock, waited for where a run near its login's end holds it
/// for the same renewal. A token or endpoint account, a login waiting for a person and a login past its end
/// are never run on. A run its login refuses marks the account as waiting for a person and tells the owner
/// once where no token backs it, as a send's refusal does (docs/cache-fallback.md, 「A login that is about to
/// end」).
pub async fn renew_login(ground: &Ground, id: &str) -> Result<(), String> {
  let account = accounts(&ground.db)
    .await
    .map_err(|refused| refused.error)?
    .into_iter()
    .find(|account| window_account(account) == id)
    .ok_or("no such account is registered")?;

  if !matches!(account.credential, Credential::Directory { .. }) {
    return Err("it holds no login the CLI renews".to_owned());
  }

  let now = now_ms();

  if account.needs_login_at.is_some() && !account.login_back_here(&ground.roots.data, now) {
    return Err("its login waits for a person to sign in again".to_owned());
  }

  if claude_accounts::login_end(&account).is_some_and(|end| end <= now as f64) {
    return Err("its login has ended and waits for a person to sign in again".to_owned());
  }

  let _held = locks::hold(renewal::lock_path(&ground.roots.data, &account))
    .await
    .map_err(|why| format!("the account's renewal lock: {why}"))?;

  match renewal::run(ground, &account).await {
    Ok(()) => Ok(()),
    Err(failure) if failure.account_failure() == Some(AccountFailure::Login) => {
      let now = now_ms();
      let marked = async {
        logins::mark_gone(&ground.db, &account.id, now).await?;

        if let Some(held) = accounts(&ground.db)
          .await
          .map_err(|refused| crate::lines::fault(refused.error))?
          .into_iter()
          .find(|one| one.id == account.id)
        {
          logins::tell(&ground.db, &ground.events, &held, &ground.roots.data, now).await?;
        }

        Ok::<(), crate::Refusal>(())
      };

      if let Err(why) = marked.await {
        eprintln!("claude account {}: its refused login was not marked: {}", account.id, why.detail);
      }

      Err(failure.message())
    }
    Err(failure) => Err(failure.message()),
  }
}

/// One provider's balance as its member declares the reading: its own road where it can answer on this
/// machine, and every endpoint account of the store whose endpoint is the provider's, with the account's own
/// key file.
pub struct ProviderBalances {
  pub provider: &'static dyn Provider,
  pub offers: &'static dyn OffersBalance,
  pub machine: Machine,
  pub db: DatabaseConnection,
}

impl ProviderBalances {
  /// The provider's balance on this machine, where it offers one.
  pub fn of(provider: &'static dyn Provider, machine: &Machine, db: &DatabaseConnection) -> Option<Self> {
    Some(Self {
      provider,
      offers: provider.balance()?,
      machine: machine.clone(),
      db: db.clone(),
    })
  }
}

impl BalanceSource for ProviderBalances {
  fn mode(&self) -> &str {
    self.provider.name()
  }

  fn cadence(&self) -> Duration {
    Duration::from_secs(self.offers.declared().pass_seconds)
  }

  fn fresh(&self) -> Duration {
    self.cadence() * self.offers.declared().fresh_passes
  }

  fn asks(&self) -> Asking<'_> {
    Box::pin(async move {
      let url = self.offers.url(&self.machine);
      let requests_url = self.offers.requests_url(&self.machine);
      let mut asks = Vec::new();

      if self.provider.missing(&self.machine).is_none() {
        asks.push(BalanceAsk {
          account: String::new(),
          url: url.clone(),
          key: self.offers.key(&self.machine),
          requests_url: requests_url.clone(),
        });
      }

      for account in accounts(&self.db).await.map_err(|refused| refused.error)? {
        if let Credential::Endpoint {
          url: endpoint,
          key_file,
          ..
        } = &account.credential
          && self.offers.serves(endpoint, &self.machine)
        {
          asks.push(BalanceAsk {
            account: account.id.clone(),
            url: url.clone(),
            key: key_in_file(key_file),
            requests_url: requests_url.clone(),
          });
        }
      }

      Ok(asks)
    })
  }

  fn balance_of(&self, answer: &Value) -> Result<Balance, String> {
    self.offers.read(answer).map(|read| Balance {
      amount: read.amount,
      currency: read.currency,
      requests: None,
    })
  }

  fn requests_of(&self, answer: &Value) -> Option<Requests> {
    self.offers.requests(answer).map(|read| Requests {
      used: read.used,
      limit: read.limit,
      left: read.left,
      scope: read.scope,
    })
  }
}

/// The readers this machine runs: every Claude account's, asking `renewals` to renew a login it finds
/// expired, Codex's where Codex is installed, and the balance of every provider that offers one.
fn readers(db: &DatabaseConnection, machine: &Machine, renewals: &LoginRenewals) -> Vec<Arc<dyn Reader>> {
  let mut readers: Vec<Arc<dyn Reader>> = vec![Arc::new(
    ClaudeAccounts::of_provider(Arc::new(StoreLogins {
      db: db.clone(),
      data_root: machine.data_root().to_path_buf(),
    }))
    .renewing(Arc::new(renewals.clone())),
  )];

  for provider in harness_providers::providers() {
    if let Some(balances) = ProviderBalances::of(provider, machine, db) {
      readers.push(Arc::new(BalanceReader::new(Arc::new(balances))));
    }
  }

  let codex = harness_providers::provider(CODEX)
    .filter(|codex| !codex.models_on_gateway() && codex.missing(machine).is_none());

  if codex.is_some() {
    let sessions = machine.home().join(".codex").join("sessions");
    let program = machine.program(CODEX).unwrap_or_else(|| PathBuf::from(CODEX));

    readers.push(Arc::new(CodexReader::new(sessions, program)));
  }

  readers
}

/// The keeping on agency's store, with the readers this machine runs, the Claude reader's renewals run by
/// `renewals`.
pub fn keeping(db: &DatabaseConnection, machine: &Machine, renewals: &LoginRenewals) -> Keeping {
  Keeping::new(db.clone(), readers(db, machine, renewals))
}

/// The windows a send's answer read, kept at `at` in epoch seconds under the login that answered: the
/// empty account on a provider that holds no logins of agency's, and nothing written where the provider
/// holds logins and the answer names none. An answer that read no windows leaves the slot as it was, and a
/// keeping that cannot be written is said with its cause rather than failing the send. Windows kept are said
/// once on `events`, naming the provider alone.
pub async fn keep_reply(keeping: &Keeping, events: &Bus, reply: &Reply, at: i64) {
  if reply.windows.is_empty() {
    return;
  }

  let holds_logins =
    harness_providers::provider(&reply.mode).is_some_and(|provider| provider.holds_logins());
  let account = match reply.account.as_deref().filter(|account| !account.is_empty()) {
    Some(account) if holds_logins => account,
    None if holds_logins => return,
    _ => "",
  };
  let windows: Vec<Window> = reply.windows.iter().map(Window::from).collect();
  let slot = Slot {
    mode: &reply.mode,
    account,
  };

  keep_windows(keeping, events, slot, &windows, at).await;
}

// Whether the slot's windows were kept, which is said on `events`; why not is said on the error stream.
async fn keep_windows(
  keeping: &Keeping,
  events: &Bus,
  slot: Slot<'_>,
  windows: &[Window],
  at: i64,
) -> bool {
  let Slot { mode, account } = slot;

  if let Err(fault) = keeping.replace(slot, windows, at).await {
    eprintln!(
      "{mode} windows of {}: not kept: {fault}",
      if account.is_empty() { "no login" } else { account }
    );

    return false;
  }

  events.publish_named(Named {
    id: 0,
    at: 0,
    name: Cow::Borrowed(READING_MOVED),
    body: json!({ "mode": mode }),
  });

  true
}

/// The registered account a program's login belongs to, where that account runs by a token now: a token
/// account, or a directory account by its token for the work nodes.
pub async fn account_on_token(ground: &Ground, login: &ProgramLogin) -> Result<Option<Account>, String> {
  let held = accounts(&ground.db).await.map_err(|refused| refused.error)?;
  let data = &ground.roots.data;
  let Some(id) = account_of_login(&held, login, data) else { return Ok(None) };

  Ok(held.into_iter().find(|account| account.id == id).filter(|account| {
    account.credential.token_file().is_some() || account.carrying_token(data, now_ms()).is_some()
  }))
}

// What of a status reading a look counts: the program's running cost and the account's windows.
type Counted = (Option<Value>, Option<Value>);

fn counted_of(payload: &Value) -> Counted {
  (payload.pointer("/cost/total_cost_usd").cloned(), payload.get("rate_limits").cloned())
}

/// The windows of an account that runs by a token, kept off the status readings of the place a send's
/// program answers to, while it works and as it ends: the account reader cannot ask with that token.
pub struct TokenReadings {
  place: PathBuf,
  session: Option<String>,
  since: i64,
  counted: Option<Counted>,
  looked: Instant,
}

impl TokenReadings {
  /// The readings of a send taken up after a restart, begun at `since`: none counts as seen, since it may
  /// have ended while nothing looked, and no look for one reads back over the whole send.
  pub fn taken_up(place: PathBuf, since: i64) -> Self {
    Self {
      place,
      session: None,
      since,
      counted: None,
      looked: Instant::now(),
    }
  }

  /// The readings of the send begun at `since`, of the session named or of any: the newest reading made by
  /// then counts as seen.
  pub fn new(place: PathBuf, session: Option<String>, since: i64) -> Self {
    let counted = status_at(&place, since).map(|record| counted_of(&record.payload));

    Self {
      place,
      session,
      since,
      counted,
      looked: Instant::now(),
    }
  }

  /// The newest reading kept, where its cost or windows moved since the one counted last.
  pub async fn look(&mut self, ground: &Ground) {
    self.looked = Instant::now();

    let Some(record) = status_newest_since(&self.place, self.since, self.session.as_deref()) else {
      return;
    };
    let counted = counted_of(&record.payload);

    if self.counted.as_ref() != Some(&counted) && keep_token_reading(ground, &record).await {
      self.counted = Some(counted);
    }
  }

  /// A look, where the policy's span has passed since the last.
  pub async fn look_if_due(&mut self, ground: &Ground) {
    if self.looked.elapsed() >= Self::every() {
      self.look(ground).await;
    }
  }

  /// `work` waited out, with a look each time the policy's span passes beside it.
  pub async fn look_beside<T>(&mut self, ground: &Ground, work: impl Future<Output = T>) -> T {
    let mut work = pin!(work);

    loop {
      tokio::select! {
        done = &mut work => return done,
        () = async {
          tokio::time::sleep_until(self.looked + Self::every()).await;
          self.look(ground).await;
        } => {}
      }
    }
  }

  fn every() -> Duration {
    Duration::from_millis(RESIDENT_RUN.token_reading_ms)
  }
}

// Whether the reading is done with: its windows kept, or nothing of it to keep.
async fn keep_token_reading(ground: &Ground, record: &StatusRecord) -> bool {
  let windows: Vec<Window> = status_figures(None, Some(&record.payload))
    .windows
    .into_iter()
    .map(|window| Window::from(&ReplyWindow::Status(window)))
    .collect();
  let Some(login) = record.login.as_ref().filter(|_| !windows.is_empty()) else {
    return true;
  };
  let account = match account_on_token(ground, login).await {
    Ok(Some(account)) => account,
    Ok(None) => return true,
    Err(why) => {
      eprintln!("claude-code windows: the accounts were not read: {why}");

      return false;
    }
  };
  let slot = Slot {
    mode: CLAUDE_CODE,
    account: window_account(&account),
  };
  let at = record.at.div_euclid(1000);

  // Several sends share an account, and a reading older than the one kept says nothing newer.
  match ground.windows.read(slot).await {
    Ok(held) if held.windows.iter().any(|kept| kept.seen_at > at) => true,
    Ok(_) => keep_windows(&ground.windows, &ground.events, slot, &windows, at).await,
    Err(fault) => {
      eprintln!("claude-code windows of {}: not read: {fault}", slot.account);

      false
    }
  }
}
