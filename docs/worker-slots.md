# A repository's checkouts

- **What this says:** how any number of jobs of one repository run at once — its base checkout, the numbered
  checkout each job is handed under the data root's workbench, made fresh from main at the launch and taken away
  at the job's end, the checkouts lent to a
  job beyond its own and the umbrella repository whose job works in them, how a job's work lands on main and how
  the base's main follows it, and what a job may write outside its own checkout. Which role a job runs as and
  which agent takes it are `docs/role-slots.md`'s and `docs/role-agents.md`'s; no checkout ever holds a launch
  back, and what may is an agent's being busy and the machine's room (「A checkout for every launch」).

## The base checkout and the support checkouts

- **The base checkout:** the path the repository's row names (`docs/repositories.md`). It stands on main for
  the repository: what other repositories build against by path and what every support checkout is cut from. A job
  never works in a base on this machine, its own or lent.
- **Support checkouts:** numbered places, from 2, one for each job at work in the repository at once, each in
  the workbench of its own name under the data root (「Names and places」). They are the repository's, never rows
  of their own, and each is recorded by its slot with the folder it stands at.
  - **Of a repository whose base is a git checkout,** a support checkout is a worktree of it (「Names and
    places」).
  - **Of a repository whose base is no checkout,** a folder that holds no `.git` such as one made under
    `worker-homes/` for a repository added with no directory (`docs/worker-bench.md`, 「Working directory」), a
    support checkout is an empty workbench.
- **There is no count to set.** A repository has as many support checkouts as it has had jobs at once, and a
  launch that finds none free makes the next.
- **A repository whose base stands on a work node** keeps its base as the one checkout of its own machine,
  beside its node checkouts (「Checkouts on the nodes」): this machine makes nothing for a node.
- **A TODO item names the repository, never a checkout.**

## A checkout for every launch

- **A launch on this machine always has a checkout.** `POST /assignments` holds a job checkout of the
  repository that nothing holds, recorded or not, and records it where it was not: the checkout its holder last
  worked in of that repository comes first where it still stands free, so a seat goes back to the folder whose
  prompt prefix the engine still holds warm, and beside a holder that worked elsewhere since, the
  lowest-numbered free one; its folder is made at the launch (「Names and places」). Nothing is refused for want
  of a checkout, and nothing waits for one.
- **Only the machine's room holds a checkout back.** The same judgement the launcher reads before every launch
  (`docs/agent-control.md`, 「A launch waits for room」) — the machine's own reasons, memory it lacks now among them,
  beside any notice a launcher left of the launches it holds: where it holds, the
  hold is refused 422 `machine-room-held`, its sentence naming each reason with its figure, and the item waits for
  the room. The queue reads that one judgement the same way, so no seat asks for an item while it stands
  (`docs/agent-control.md`, 「A free seat asks for the top item of its place」).
- **Which agent carries the job is its launch's to judge,** as every launch does (`docs/role-slots.md`;
  `docs/role-agents.md`, 「Which agent a run takes」, 「When an agent is busy」): a launch whose agent carries a
  run at work is refused 409 `agent-busy`, and one naming no agent is refused for that, while the checkout held
  for it waits for its harness to launch it or let it go.
- **One launch holds one checkout at a time.** The repository's row is held for the hold's transaction, so two
  launches at once never take the same slot.
- **A borrowing takes a checkout the same way** (「A job writes only in its own checkout」), bounded by the
  machine's memory, load and disk alone: a borrowed checkout seats no agent and adds no job, so the machine's
  count of jobs, which holds back launches, never holds back a loan to a job it already let in.
- **A launch naming one checkout,** and a repository whose base stands on a work node, take the first free of
  the checkouts named, and where every one is held the launch is refused 422 `checkout-held`, naming them.

## A support checkout after its job

- **Its job's end takes it away.** Once the job is no longer at work in it — ended, stopped or failed — the next
  read of the assignments gives it back, reading held until it is done:
  1. in a worktree, what the job left — anything open, tracked or not, and any commit main does not hold —
     is parked on the job's branch `work/<item>`: committed onto the branch it stands on where that is not
     main, and otherwise onto `work/<item>` made at its `HEAD`, or `work/<item>-<commit>` where that branch
     already stands elsewhere;
  2. the worktree is then removed from the base's repository, and its whole job tree with it, the links to the
     sibling repositories removed as links;
  3. an empty-folder support checkout is removed.

  A folder in the slot's own job tree holding no `.git` at all is what a removal cut off partway left: it is
  deleted, here and at the slot's next launch, which makes the worktree anew. So is a worktree git fails to
  remove.

  A folder there whose `.git` names a registration that is gone, or one that now names another folder, has lost
  its worktree. It is told by the files alone, before git is run in it at the slot's next launch, at its job's
  end and when it is idle. Where every file in it, ignored ones aside, is content some commit of the repository
  has, the heads of its worktrees not counted, it is deleted; otherwise it holds someone's work and is moved to
  `workbench/<checkout>/kept/<folder>-<time>`, its `.git` removed, and the move said on the error stream.

  The slot's record stays, so the next job's launch of it makes the folder again from main at the same path
  (「Names and places」), and a job is always handed a copy fresh from main. The Cargo build output stands
  outside the checkout under the testbed's target root, keyed by the path, and Bun's installs hard-link out of
  its cache, so a fresh copy at the same path builds and installs warm.
- **A support checkout made before the folders moved under the data root** stands beside its base with no folder
  on its record, and is used there until its job's end takes it away the same way; its record then names its
  folder under the data root, where the next launch makes it.
- **A job under review keeps its checkout** through every round and pause of it (`docs/job-review.md`), so its
  work stands where it left it when the review hands it back.
- **A checkout no ended job of its own takes away** — one lent to a job, or a review's paused one — **is taken
  away once idle for `support_idle_hours`** (6, `policy/workers.toml`): no assignment of it has
  changed and nothing has held it since, counted from when it was recorded where nothing ever has. Agency
  looks on the heads' clock, every ten minutes, and only on its own data root.
- **What is never taken away:** a checkout something holds — an assignment `held` or `running`, or a job at
  work in it — or whose checkout lock a job or a fold holds; and a worktree with anything open in it, which
  stays and is named on the error stream each pass, one that lost its worktree apart (「A support checkout after
  its job」). Its branches and commits are the repository's and stay
  with it, and its workbench folder under the data root stays for the slot's next making.
- **The taking away** is `git worktree remove` from the base checkout, or the folder removed for an
  empty-folder support checkout, then the record dropped. A record whose folder is already gone is dropped alone.
- **A worktree standing at a slot's path with no record** is recorded on the same pass, from that moment, and
  leaves once idle like any other.
- **Each checkout is settled apart,** so one that cannot be taken away holds back no other of its repository.
- **A folder at a slot's path that is no worktree of the base,** such as a repository cloned there on its own,
  is never removed: `git worktree remove` cannot take it, and its branches may be nowhere else. A folder in
  the slot's own job tree with no `.git` at all holds no branch and is not one of these, nor is one there that
  lost its worktree (「A support checkout after its job」).
- **A checkout that cannot be taken away is told once.** The first pass that fails on it says why on the error
  stream and owes the owner's private room one notice naming the checkout, its path, what failed and how it is
  fixed; for a folder that is no worktree of the base the fix is to keep its local branches in the base
  (fetched under `kept/<checkout>/`), move the folder aside rather than delete it, and let the next launch make
  the worktree at the path. Later passes failing the same way say nothing more. Once the checkout is taken
  away, or kept for a reason of its own, the failure is let go and said so on the standard output, and a later
  failure is told again.

## Names and places

- **Name:** `<repository>-w<n>`, with `n` counting from 2 — the base is the first of its repository.
- **Label:** the repository's label followed by `#<n>`.
- **Directory:** under the checkout's own workbench, `$BMO_DATA_DIR/workbench/<repository>-w<n>/tree/`:
  - **for a git base,** the job tree mirrors the deepest folder holding the folders every git base on this
    machine stands in — umbrellas, node bases and bases that are no checkout passed over — and the worktree
    stands at the base's path below it, so `tree/services/<name>` for a base at `<root>/services/<name>`. Every
    other entry of each folder on the way down is a link to the real one, so the sibling repositories a
    repository reaches by relative paths stand where it looks for them. A sibling reads as its main copy
    (「The main copies」), else as its base checkout, but where its job holds a checkout of it (「A checkout lent
    to a job」); a worktree standing among them that no main copy stands for, a leftover of someone's work, is
    left unlinked, so no search through the tree reads it for the repository it was cut from. The links are
    settled again at every launch, and a worktree the job stood in its tree itself is left as it is, its links
    with it;
  - **for a base that is no checkout,** the `tree` folder itself, empty.

  The folder is written on the slot's record when the slot is first made, so the root is read once.
- **The path belongs to the slot, not to the job.** Each job is handed a copy made fresh from main, yet the
  lowest free number is taken first, so the same few paths come back: the directory is part of every Claude
  session's prefix, and a session is kept under its directory's name, so a path that moved per job would
  cold-start every session and could resume none of them, and the build output keyed by the path would be
  made again for every job.
- **Nothing of the checkout is stood ahead of a job.** No head, no program and no place of the checkout's
  own is stood for it before it goes: a job launched at it runs in a place of its own (`docs/agent-control.md`,
  「Nothing of a role stands between runs」), and what carries over is the sessions kept under its path
  (`docs/sessions.md`, 「A role's session」). A word said where no job runs is the one send that stands a
  program in the checkout's own place (`docs/agent-control.md`, 「Words said to a worker」).
- **The worktree is made at the launch, before the job's prompt is composed and the run's program is
  stood, whenever a job lands on a slot whose folder is not there** — on whichever road the launch takes. The
  job tree's folders and links above it are made first. The prompt's header
  reads the checkout's directory (`docs/worker-bench.md`, 「Preamble」), so it reads the worktree as it
  stands for the job. It is detached at the base's main branch, read
  off the base checkout, and the repository's own setup is then run in it: the script named
  `worktree:setup` in its `package.json`, where there is one. What it installs and links is that
  repository's own; the operations repository's installs its workspace from its lockfiles and links
  its env files, the way the base checkout has them.
  - **The submodules come first,** in every repository and before its script: each submodule the
    commit pins is cloned where it is missing and put on the pinned commit, so a project kept in a
    repository of its own stands in every checkout as it does in the base. A submodule that does not
    stand on its pin has that commit fetched first, from the checkout the place is a worktree of and
    otherwise from the submodule's own remote, before the move is tried again, so a pin standing on a
    branch outside the submodule's default, or one its remote never received, comes up as it does in
    the base. A submodule whose remote does not answer the clone is cloned from the base's copy of it
    instead and names its declared address as its remote again. A folder an older commit
    tracked where a submodule now stands keeps only what git ignored in it, installs and builds,
    which would refuse the clone, so it is emptied first. What is open inside a submodule is left
    as it stands, and a submodule git will not move over it fails the setup. A repository's own
    script may bring them the same way before it installs, so a checkout set up by hand has them too.
- **A support checkout whose worktree is missing gets it made again at its next launch,** by the same
  cut: detached at the base's main, the submodules first and the repository's setup after them. A
  directory holding anything that is not a checkout is somebody's and is refused rather than taken
  over, and a worktree whose setup failed is taken away so that the next launch starts it afresh. The
  setup runs until its script exits, however long a cold install takes, and a second launch of the same
  checkout waits for the first to finish making the worktree, then finds it standing.
- **A repository's `git worktree` commands run one at a time,** each under `flock` on
  `bmo-worktrees.lock` in the repository's common git directory, which the testbed takes too: a removal drops
  its registration by name after the files, so a worktree made meanwhile under that name would lose it.
- **An empty-folder support checkout is made empty at its launch** where it is missing, and runs no setup.
- **The setup is run again every time agency moves a checkout's files under its installs:** whenever it
  puts a checkout lent to a job on that job's branch (「A checkout lent to a job」) and whenever it brings a
  support checkout up to main at a launch. Main moves under every checkout as other jobs land, and a lockfile it brought along
  leaves the installs behind the code, so a check would fail on something the job never touched.
- **So a repository's setup is cheap when nothing moved,** and deciding what moved is the
  repository's own: a setup may hash its lockfiles and install only where that hash differs from the
  one written beside its installs when they were last made, or where nothing is installed. A setup that
  fails stops the job from starting, or refuses the loan, and says why.
- **What is shared and what is not:**
  1. The package installs share Bun's install cache, which hard-links the files, so a job
     worktree's `node_modules` costs links rather than copies and is still right for its own branch.
  2. Build output is each worktree's own, because several dev servers write it at once.
  3. Each support checkout has its own workbench folder under its own name, so its dev server reads
     a data copy of its own and never the live data.

## A job's own checkout

- **A job starts on a branch of its own, fresh from the remote's main** (「A job's own branch」). A support worktree is
  made at the launch from main, detached, and set up, its last job's end having taken the earlier one away (「A
  support checkout after its job」); one still standing at a launch — its taking away failed, or it stands beside its
  base from before the folders moved — is brought up to main where it stands detached with nothing open in it, and
  otherwise handed as it stands, a failure said on the error stream. One standing on a branch is never brought up, so a
  job keeps its branch from stage to stage. It is then put on the job's branch. Past that agency moves no branch
  in it while the job holds it: what the job commits stays on its branch until its close lands it (「Landing on
  main」).
- **Main is the branch the base checkout stands on,** read off the base checkout — the one the
  repository's row names — and never off a support worktree. Main is what a new worktree is detached at
  and what a lent checkout's job branch is made from (「A checkout lent to a job」).
  - Where the base checkout itself stands on a `work/` branch, main is the branch that `work/` branch was
    put on from, where the repository's git config writes it down beside the branch and that branch still
    exists.
  - Where nothing is written down, it is the branch the remote's own head names, and failing that
    `main`, then `master`.
- **A job launched again stands in the same checkout.** Where a job's road stopped answering and the job goes
  out again on it once it answers (`docs/cache-fallback.md`, 「The road judgement」), its send goes out in the
  same checkout: what the send before left open there stays open, and the new send is told it continues
  work already in the checkout.
- **A verb run inside the worktree works on the worktree.** The job carries agency's
  environment, whose `BMO_SOURCE_DIR` names the base checkout, so every verb that reads or writes
  the checkout's own files asks for the working checkout instead: the worktree the
  command was started inside, where git registered it under the base checkout's repository, and the
  source root everywhere else. The deploy tree is such a worktree too and never counts.

## A job's own branch

- **One job, one worktree, one branch.** A job's own support checkout and every checkout lent to it stand on
  `work/<item>` from the launch on, so every commit of every stage piles up there and main moves only by the close
  (「Landing on main」). An umbrella's own folder, a checkout on a work node and one standing on main with something
  open are left as they stand.
- **A new branch is cut from the remote's main, fetched just before:** the remote the base's main follows, else
  `origin`, fetched within `branch_fetch_seconds` (`policy/workers.toml`) where git here has fetched its main
  before; a remote nothing tracks is left alone. The branch is cut from what the remote's main stands at, whatever
  the base's own main holds: a commit made there and never pushed is nobody's reviewed work, and a branch over it
  would carry it onto the remote's main at the job's close. Only where git knows no remote main is the branch cut
  from the base's main. A fetch that fails or hangs is said on the error stream and the branch is cut from what git
  last knew. The branch follows no remote
  branch, and main is written down beside it in the repository's git config.
- **A detached commit main lacks is carried onto the job's branch:** where a checkout stands detached at a commit the
  base's main does not hold, the branch is made there, or moved there where the commit carries on from it. A branch it
  does not carry on from leaves the checkout as it stands, said on the error stream for the job's own checkout.
- **The setup runs on the fresh branch:** the submodules brought to their pins, then the repository's
  `worktree:setup` script where its `package.json` names one, and otherwise its testbed declaration's `[test]
  setup` through `bmo-testbed setup`, within `setup_seconds`, with the ready mark the job's own change check reads,
  so that check installs nothing again. A failing declared line fails the move; a testbed that is missing, too old
  for the verb or cut short is said on the error stream and the checkout goes on as it stands.
- **The job's own checkout is put on its branch after its making,** under the checkout's lock; one git cannot put
  there, such as a branch already checked out in another worktree, is said on the error stream and the job works
  where it stands.
- **A branch the close landed is deleted:** as a checkout moves off a `work/` branch to the next job's, and as an
  ended job's support checkout is cleared, the branch goes where main here or at the remote holds all of it. A
  branch still holding work main lacks stays.

## An item's workspace

- **An item's workspace is its `work/<item>` branch in every repository it stands in,** read off git in the base
  checkouts on this machine: where the branch is checked out and which checkout that is, how many commits it
  stands ahead of and behind the remote's main, the files it changes with what is open in the checkout, its diff cut
  at `workspace_patch_most` characters, and the dev server of the checkout standing on it with the addresses its
  process group listens on, read from the kernel's socket tables, and the last `workspace_log_lines` lines of its log.
  The console's item page shows it with the item's jobs, each saying whether it stands under review at its last
  stage (`GET /items/{itemId}/workspace`).
- **Clashes are read among the live items' branches** (jobs starting, running or under review, parked ones too),
  each merged onto main first (`GET /workspace-overlaps`):
  - a branch names the files it clashes with main on;
  - a branch stacked on another's work counts only what it added;
  - a pair names the files both change and those `git merge-tree` cannot merge, a file either side clashes with
    main on left out of both;
  - a pair names the item that merges later where the merge order is set: by stacking or by `merge-after` labels,
    followed through other live items, and by neither where two items wait for each other.
- **After every job send** what is new is told to orderers; what merges cleanly is told to no one and stays readable
  there. So the orderer holds one item back or has a job rebase before its close:
  - a branch's clash with main to its item's orderer (`workspace-main-clash`), once until it has been clean against
    main again;
  - a pair's clash to the later-numbered item's orderer (`workspace-overlap`), when a file not yet told clashes;
  - nothing of a pair with a set merge order, so taking the label off brings the notice.
- **The clean takes an item's workspace down once no job of it is at work** (`POST /items/{itemId}/workspace/clean`,
  refused `job-at-work` before): in each support checkout on the branch that nothing holds, its dev server taken
  down, what the item's runs left running there swept, the checkout cleared as an ended job's is and taken away as
  an idle one is; a branch no checkout stands on is deleted where main holds all of it. A base checkout stays
  where it stands.
- **The owner merges from the console** by passing the job's last stage himself (`docs/job-review.md`, 「The
  owner's pass」), which hands the job its close; the close lands the branch on main.

## A checkout lent to a job

- **A job may hold checkouts of other repositories beside its own,** each an assignment held in the job's
  name, `job:<jobId>` (`docs/api.md`, 「assignments and jobs」): it reads held everywhere a held checkout is
  read, and nothing is launched into it. The job writes, commits and closes there as in its own (「A job
  writes only in its own checkout」, 「Landing on main」).
- **Two roads lend one:**
  1. **At the launch,** each repository the item's label `repositories` names, comma-separated as the job
     unit's `job add` writes it, other than the job's own repository. The list is read as the job is
     written and held fixed with the rest of what the launch read (`docs/repositories.md`, 「An agent an item
     names」).
  2. **During the job,** `bmo job borrow <repository>` (「A job writes only in its own checkout」).
- **Which checkout,** on the job's own machine:
  1. the checkout of the repository that has the job's branch checked out, where one has: git lets a branch
     stand checked out in one worktree of a repository at a time, so it is the only one that can take the
     branch, and it is waited for while something holds it;
  2. otherwise the lowest free support checkout, recorded or new, as a launch takes it (「A checkout for every
     launch」), passing over one standing on main with something open, which is somebody's work; for a
     repository whose base stands on a work node, the base there.

  A support checkout not made yet is made first, as a launch makes it (「Names and places」).
- **A launch takes its loans together or waits.** Before the job's first send every repository its item
  names is lent in one pass. Where any of them cannot be lent, every loan the pass took is given back and the job
  waits `starting`, its `heldFor` saying what it waits for, told to its item's orderer once, with no clock, as a
  launch waits for its seat (`docs/role-slots.md`). Its hold is `room` where the machine has no room for the loan, the
  sentence naming each reason with its figure, and `checkout` where a repository has no checkout to give
  (`docs/api.md`, 「assignments and jobs」). It is written again only as what holds the loan changes, so a figure that
  moves does not restart the wait. It looks again whenever a job or an assignment changes, and at least every
  `loan_look_seconds` (`policy/workers.toml`). A job stopped while it waits goes no further. Taking all or none keeps
  a launch from holding one repository while it waits on another.
- **Each lent checkout is put on the job's branch** before it is handed over, `work/<item>`, on this machine:
  1. where it stands on a branch other than main and the job's with something open, that is committed onto
     the branch it stands on: the earlier job's work, parked;
  2. `work/<item>` is checked out where it exists, and otherwise cut as 「A job's own branch」 says;
  3. the branch it stood on is deleted where main already holds all of it;
  4. the repository's setup is run on what the branch holds, where the branch was moved.

  A checkout that cannot be put on the branch is given back, and the launch fails or the borrowing is
  refused with what git said. A checkout on a work node, and a directory that is no git checkout, is lent as it
  stands.
- **The job's checkouts reach one another.** Each job tree among the checkouts the job holds on this machine,
  its own and its loans, links every other held repository's base path to that checkout, so a consumer whose
  path dependency names a base library's folder builds on the lent library's checkout, and the library's
  tree reaches the consumer's; one joint check and one close then cover the change on both sides. A folder
  above such a link that was one link becomes a real folder of links; nothing is written through a link, so
  the base checkouts stay as they are.
  - The links are settled from what the job holds at its launch, at each send that takes its loans again and
    at each borrowing, and set back to the base checkouts as a loan is given back, both on the lent checkout
    and on the job's own; a link an earlier job left goes at the next settling.
  - A checkout that stands in no job tree, a base checkout or one on a work node, keeps its siblings as they
    stand, so a consumer worked in its base checkout still builds on the library's base.
  - A link moved this way leaves the consumer's path unchanged, so the testbed's Cargo verb, which notices a
    sibling resolving elsewhere, compiles the library again (bmo-testbed's `docs/deploy.md`, 「The Cargo build
    directory」).
- **The job's prompt names them.** The prompt of a job holding loans opens, under its title, with every lent
  repository, its checkout's path and its branch, in the words of `policy/job-prompt.toml`; a review send
  that took loans again after a pause carries the same list ahead of its words (「Loans across a job's
  review」).
- **How many:** one job holds at most `job_checkouts_most` checkouts (`policy/workers.toml`), its own among
  them. An item naming more is refused at its filing and at its launch, and a borrowing past the bound is
  refused.

## Loans across a job's review

- **A loan stands while the job is at work:** `starting`, `running`, or `reviewing` with its checkout kept
  (`docs/job-review.md`, 「The states of a job under review」), so every round of the review keeps it.
- **A job that gives its checkout up gives its loans up:** its review paused past the owner's due time, or
  the job ended, stopped or failed. Each loan is given back on the next read of the assignments:
  1. on this machine, what is open in the checkout is committed onto the job's branch, parked;
  2. a lent checkout that is the repository's own git checkout is put back on main, and the job's branch
     deleted where main already holds all of it; a support worktree stays on the branch;
  3. the job trees of the lent checkout and of the job's own link to the base checkouts again (「A checkout
     lent to a job」);
  4. the loan is released.

  A checkout being given back still reads held, so nothing takes it half parked. A give-back cut short by a
  stop of agency is taken up again once `loan_return_seconds` (`policy/workers.toml`) have passed.
- **A paused job takes its loans again** before its next send, after its own checkout: every repository it
  kept a loan of, chosen as a launch chooses, so a support worktree still on the job's branch is taken again
  where it is free and waited for where it is not.
- **Every send takes the loans the job kept, and only those:** the loans it holds and those given back as it
  gave its checkout up. A loan let go at once, because its lending could not keep it, was never the job's, so a send launched again under review neither asks for it nor counts it against the bound.

## An umbrella repository

- **A repository row may be an umbrella:** its path is the folder that holds other repositories' checkouts
  below it, and its own tree is written by none of its jobs. It is marked on its row (`umbrella`,
  `docs/repositories.md`) and registered with the repository verbs like any other; its path is deployment
  data.
- **Its jobs stand in the folder, any number at once.** Each job is handed a support checkout of its own by
  number, `<umbrella>-w<n>`, as any repository's job is, but every one of them names the umbrella's own folder:
  no job writes the umbrella's tree, so there is nothing to keep apart, and a worktree of it would hold none of
  the checkouts below. The session opens at the umbrella's path, so the rules each checkout below it carries
  and the owner's documents there are read as files of that folder, and its cached prefix is the one row's.
  Its work is done in the checkouts lent to it, which stand below the folder.
- **Nothing is made, cleared or taken away for its support checkouts** but their records, since the folder is the
  umbrella's own. Each has its own name, so its sends and its workbench are its own.
- **Its jobs share one dev server, the umbrella's own,** since they share one tree, its build output and the
  ports its command binds (「Dev servers」).
- **It takes no node checkouts,** refused at the add and the change, and one umbrella row stands at a path,
  never two.
- **Its own tree is guarded, against every job:** the job guard refuses a write to a file the umbrella's git
  tracks and git changing the umbrella's own repository, its own job's as much as any other's, and lets a write
  in a checkout lent to the job through (「A job writes only in its own checkout」; `docs/live-claude-guard.md`).
  The umbrella is no other worker's checkout beyond its tracked files, so a place below its folder that no
  checkout names stays as unguarded as it was.

## Host work

- **Host work is an item naming no repository,** and it goes to the one repository marked `host` on its row
  (`docs/repositories.md`, 「What a repository row holds」): its assignment, its launch and the queue's notices
  all read the mark at each use, so the repository is found by its row and never by a name. At most one row
  holds the mark; marking another takes it off the first.
- **Its place is an empty workbench.** The repository marked `host` is one added with no directory, so its
  base is `worker-homes/<name>/` under the data root and each host job is handed an empty folder of its own,
  `workbench/<name>-w<n>/tree/` (「Names and places」): any number of host jobs run at once, each in a folder
  nothing else writes, removed at its end. The job's prompt says it stands in no
  checkout, so it commits, pushes and deploys nothing there, and any repository it changes it borrows
  (`docs/worker-bench.md`, 「The bundle is agency's header plus the owner's text」; 「A job writes only in its own
  checkout」). A repository with a directory may hold the mark as well, and its host jobs then take its job
  checkouts like any of its jobs.
- **Host work always has a place.** Where no row holds the mark, the first assignment of an item naming no
  repository adds the repository the policy names (`host_repository` in `policy/workers.toml`) with no directory,
  marks it and files it under the account of the assignment's holder, as every repository is someone's, so the
  item starts in an empty workbench like any other. The item is refused 422 `no-host-repository` only where that
  name already stands on an unmarked row, somebody's own repository that is never taken over, with the change that
  marks one as its next step, or where the holder is of no account, which adds none (`docs/api.md`, 「assignments
  and jobs」). The repository's owner's work takes it as any of theirs, and other work only where the relations
  let it (「A repository takes the work of its own side alone」 in `docs/api.md`).

## A renamed repository

- **A repository renamed is declared in the renames** (`docs/policy.md`, 「The renames」), and agency carries it
  out as its server starts and on the heads' clock, on the machine whose data root it owns.
- **The rename waits for its checkouts to be free.** While an assignment or a job holds one of them, or another
  holds its job lock or its pane lock, it is put off to the next pass, so a job running at the switch ends under
  the name it began with.
- **Its row and every record of its checkouts move in one write:** the row, its support and node checkouts,
  the supervisors working in it, the base prompt it chooses under its checkout key, and the assignments,
  jobs, lent repositories, runs, run clocks, logs and slot requests naming one of its checkouts, a support
  worktree or a node checkout by its new repository name with its own mark kept. A name another repository or
  one of its checkouts stands under is refused, and nothing moves; a supervisor of the same name is no clash
  (`docs/agents.md`, 「Two axes」).
- **Then its checkouts' workbenches move** to their new names, where nothing stands there yet; its herdr
  workspace under the earlier name is closed on the heads' pass, and its head stands under the new one. The
  checkout's path stays where it is.
- **The job service's items follow:** once the row stands under its new name, every item assigned the earlier
  name, in every state, is assigned the new one on each pass; an item under a lease keeps the assignee its lease
  took and is moved on a pass after the lease ends.
- **The earlier name still answers** until nothing names it: an assignee, an item, a route's repository or a
  checkout named by it reaches the repository under its new name (`docs/api.md`, 「assignments and jobs」).

## A repository whose base is a worktree of another's

- **A repository's path may be a linked worktree of another repository's checkout** — a repository kept
  for one pinned model beside the code tree's own row, `<checkout path>-<name>`. It is a repository of its
  own: its own name, label, pin, rules and queue, and no other repository's settings count it.
- **A repository renamed with its checkout has the worktree moved by agency,** as its server starts and on
  the heads' clock, the rename read off agency's policy (`policy/agent-renames.toml`): git moves it to the
  directory the rename names while agency holds the checkout's job lock, so no job is at work in it, and the
  row is pointed at the new directory only once it stands there. A job holding the lock puts the move off to
  the next pass.
- **Its checkout is its own:** its jobs hold that worktree's lock alone, so a job of the other repository
  never holds it up nor it the other's.
- **Its jobs take support checkouts like any repository's** (「Names and places」), each a worktree of the same
  git repository. Main is read off the repository's main worktree — the checkout git keeps the repository in —
  and never off the worktree, which cannot have main checked out while that checkout does, and the close lands
  what a job's `HEAD` holds on that main.
- **The worktree is made once, by hand:** `git worktree add --detach <path> main` in the main checkout, the
  repository's setup (`worktree:setup`) run in it, and the row then pointed at it with `bmo-agency agent
  --set <repository> --path <path>`. Nothing makes or removes it for the row.

## Landing on main

- **The job unit's close lands a job's work,** `bmo-job job close`, which a job runs once its work and its
  commits are done; its canonical statement is the job unit's `docs/cli.md`, 「bmo-job job close」. Agency
  holds no part of it: no lock, no line, no rebase and no check of its own.
- **What it does, in short:** it fetches the remote's main, rebases the job's commits onto it where another close
  landed meanwhile, refuses a commit message holding Hangul, runs the change check over what changed since main,
  pushes `HEAD` onto the remote's main, and writes where it stands onto the item's labels, a pair for each repository
  it closed. It runs no suite.
- **Several checkouts in one close:** a job holding loans closes every checkout it changed in one run, each
  named by a repeated `--checkout`, its own and the lent ones alike. Which order they are pushed in, and the
  one check over all of them, are the close's and the testbed's; agency only lent the checkouts.
- **A rebase that stops on a conflict** is the job's to settle in its checkout before it closes again.

## The base checkout's main brought up to the remote's

- **The close moves the remote's main alone,** so the repository's main on this machine is agency's to bring
  up. Main read off the base checkout is what a new support worktree is detached at (「Names and places」), so a
  main left behind hands a job old code; what other repositories build against by path is the main copy
  (「The main copies」), kept apart from the base.
- **What moves:** the repository's main branch, read off the base checkout (「A job's own checkout」), brought
  up to the same branch on the remote that branch follows, else `origin`, by a fast-forward alone. A main
  ahead of the remote's, or gone apart from it, is left as it stands.
- **Where main stands decides how it moves:**
  1. checked out in the base checkout: the checkout is fast-forwarded in place and what is open there stays
     open. Where the move would overwrite an open file git moves nothing, and the base is named on the error
     stream on every pass until that file is cleared;
  2. checked out nowhere, the base standing on a job's branch or detached: the branch is moved alone,
     guarded by the commit it was read at. The checkout does not follow it, so a repository building against
     the base by path still sees the old tree; the same pass then puts the base back on main where its
     branch is spent: it has the shape of a job's branch, `work/<item>` or `work/<item>-<commit>`, nothing
     stands open, main holds every commit of it, and no other worktree has main checked out. The base is
     switched to main and set up again, and the branch stays in the repository. Any other branch, a detached
     base, and work main does not hold are left as they stand;
  3. checked out in another worktree: left to the repository whose base that worktree is.
- **Only an idle base is moved:** nothing holds it (an assignment `held` or `running`, or a job at work in
  it), no job or fold holds its checkout lock or its agent's lock, it stands on this machine, and it is no
  umbrella. A base passed over is brought up on a later pass.
- **A base checkout fast-forwarded in place, or put back on main, is set up again,** as every checkout agency moves under its
  installs is (「Names and places」); a setup that fails is said on the error stream, and the move stands.
- **When it runs:** as each job's send ends, from what git on this machine already knows of the remote, since
  a close run here pushes from a checkout of the same repository and git records the remote's main as it
  pushes; and every ten minutes on a clock of its own, with the remote's main fetched first, which brings what
  was pushed from elsewhere, a node's checkout among it. Only on agency's own data root.

## The main copies

- **Each repository whose base is a git checkout on this machine has a main copy:** a worktree of its base,
  detached at its remote's main — the remote's `HEAD`, else its `main`, else its `master` — standing under the
  workbench's `mains` folder at the path its base stands at below the folder the job trees mirror. An umbrella and
  a base on a node have none.
- **It is what other repositories read and build against by path.** A job tree links each sibling repository
  to its main copy where one stands (「Names and places」), so a job compiles and tests against what landed,
  whatever the base checkout holds: people and harness sessions work in the base, on any branch and with files
  open, and none of it reaches a job.
- **Two move it:** the pass that brings the bases' mains up (「The base checkout's main brought up to the
  remote's」), which makes it where it is missing, and the testbed, as a check or a test is about to read it
  (the testbed's `docs/checks.md`, 「The main copies」), to the remote's main before a merge and else to the one
  git here knows. Either puts away what was left in it. Neither takes any of
  the base's locks or asks what holds the base. A folder standing where a copy goes that is no worktree is
  somebody's and is left.
- **The file `bmo-main-copy` in its git directory marks it.** The testbed moves no work tree without it. The file
  is the copy's lock, held alone to move the copy, submodules included, and shared to copy from it; the pass
  leaves a held copy for its next turn. It holds the commit the pass last set the copy up on.
- **The pass sets the copy up where that commit is not the one it stands on,** whoever moved it, holding no lock
  on the mark; a setup that fails is said once, and its commit is recorded.
- **No job writes in one.** The job guard reads every main copy as another worker's checkout, by its own path as
  well as through the trees, and names the repository to borrow (`docs/live-claude-guard.md`).

## Checkouts on the nodes

- **A repository may also have one checkout on each work node that takes jobs,** named `<repository>@<node>`
  with no number, set in its settings as the list of its node checkouts
  (`docs/api.md`, 「repositories, prefix-checks and room-holdings」; `docs/work-nodes.md`, 「Which nodes take
  jobs」). Its base stands on this machine. Its path is the one the setting names, written from the node's home
  or absolute, else the base's folder name followed by the node's beside the base; one removed from the list
  while no job holds it goes from the row, and its checkout on the node stays there.
- **Its jobs work in it as in any job's own checkout** (「A job's own checkout」), and close it with the job
  unit's close run on the node, which pushes onto the remote's main as every close does (「Landing on main」;
  `docs/work-nodes.md`, 「Ending a job on a node」).
- **A loan of it is lent and given back as it stands:** agency moves no branch on a node.

## Parking

- **Agency parks only what it lent.** A loan given back commits what is open in its checkout onto the job's
  branch (「Loans across a job's review」), and a loan of a checkout standing on another branch than main with
  something open parks that onto its branch first (「A checkout lent to a job」).
- **A job's own checkout is parked at its end,** onto the job's branch, before it is taken away
  (「A support checkout after its job」): what it left open stays on that branch, for its report to name.

## The queue with support checkouts

- **A repository takes as many jobs at once as there are agents to carry them,** each waiting for a slot of the
  role it runs as (`docs/role-slots.md`) and for the machine's room, and for nothing of the repository's. Every
  open item is told as awaiting a launch, each still waiting on its agent, so the queue is offered one item per
  free agent.
- **The launcher picks the checkout** (「A checkout for every launch」). A launch naming a support checkout or a
  node checkout directly takes that one or is refused while something holds it. A repository with checkouts on
  the nodes takes one there only where the launch names it.
- **A stopped work order at the head of the queue is its runner's to resume** in the checkout it holds; the
  items behind it are still told as waiting.
- **An item already at work is not launched a second time,** on any checkout of its repository; the refusal
  names the job that has it.
- **A checkout is not room on the machine.** A launch with a free agent is still held while the machine is
  short of memory, threads or job places (`docs/agent-control.md`, 「Room on the machine」), and the queue is
  told again once it has room.

## Dev servers

- **A support checkout's dev server stands only while a job in it runs and has asked for it,** as
  every checkout's does (`docs/worker-bench.md`, 「It stands only while a job runs」). It runs the
  repository's dev command in the support checkout, from its own workbench, and stops once the job is
  no longer at work in the checkout or leaves it unused; a fold holding the checkout's job lock does not
  stand it.
- **An umbrella's support checkouts share the umbrella's one dev server.** Their jobs work in the one folder,
  so the server is the umbrella's own: its pane stands in the umbrella's workspace, it runs from the umbrella's
  workbench with no number, and its log, its process and a restart are the umbrella's. Each job's request stays
  in its own workbench, so a job starting or stopping touches only its own: the server stands while any of the
  umbrella's jobs is at work and asks for it, a stop leaves it up while another still does, and a restart
  reaches every job on it.
- **It is told its number:** the pane runs it with `BMO_WORKER_SLOT=<n>` in its environment, and a
  dev server that binds ports moves them by that number. The operations repository's bench does
  (`docs/worker-bench.md`); a base's dev server, on a node, runs with none and keeps its ports.
- **The job's preamble says which checkout it is:** a job in a support checkout carries, under its
  title, the repository's preamble under a header saying it is support checkout `n` of the repository, in
  its own worktree, with its own workbench, that its dev server stands only once the job starts it, the
  lines that start, restart and stop that dev server, and that where the owner's text names the base's
  workbench, console or ports, it means the support checkout's own. An umbrella's support checkout is told
  instead that it stands in the umbrella's folder beside the umbrella's other jobs, and that the dev server, its
  console, its ports and its log are the umbrella's one, shared with them. A job whose checkout stands on its item's
  branch is told the branch, and that the close lands it rather than a
  push (`docs/worker-bench.md`, 「The bundle is agency's header plus the owner's text」).

## A job writes only in its own checkout

- **Every repository's checkout is someone's.** A job may write in its own checkout and in a checkout it
  has borrowed, and in no other checkout of any repository — base or support — whoever holds it. A place no
  repository names is not guarded by this.
- **The job guard refuses the write,** from the file tools and from the shell alike, and the refusal names
  whose checkout it is and the verb that borrows one (`docs/live-claude-guard.md`, 「The same hook keeps a job
  to its own checkout」). It is a reading of text, so the rule stays the job's own to keep where the
  reading cannot see, such as a script file.
- **Borrowing:** `bmo job borrow <repository>`, run inside a job, lends it a checkout of that repository for
  the rest of the job, chosen and put on the job's branch as every loan is (「A checkout lent to a job」), and
  prints its path. The job commits and closes there as in its own checkout (「Landing on main」). A job's own
  repository is refused, and so is a loan past the job's bound of checkouts.
  - **Where no checkout can be given** — every one at work and none to grow — the plain form says so and asks
    nothing to wait.
  - **`--wait`** waits for one instead: the server holds the ask until a checkout comes free, looking again
    whenever a job or an assignment changes, for at most `borrow_wait_seconds` (`policy/workers.toml`), and
    the verb prints a line saying what it waits for each time the server answers that it still waits, then
    asks again, so the call is never quiet long enough for the call clock. It ends lent, or refused for any
    other reason.
- **A job borrows with what its program holds.** A job's program is handed no control token, so the verb
  calls agency's server with the job's session token, and the server lends only to the job running in the
  checkout that token was issued for (`docs/api.md`, 「The control port」). A process holding neither token
  is refused, naming both. Nor is it handed the server's port: the verb reads it from the deployment's
  settings, `AGENCY_CONTROL_PORT` in `env/agency.env` under the data root the job's `BMO_DATA_DIR` names.
- **When the job gives its checkout up the loan ends,** parked onto the job's branch first (「Loans across a
  job's review」).
- **Why:** a loan given back parks everything open in its checkout as the job's own, so a write from any
  other job would leave with it. With every job in checkouts of its own, what is open in a checkout is its
  holder's, and parking needs to sort nothing.
