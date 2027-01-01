# Known traps

Facts about a tool or a library that have cost a session time and can bite
again. This is the third home of a defect's lesson
([verification.md](verification.md), "Defects"): what a guard can check goes
in a guard, what is a duty goes in a rule.

Read only the section of the zone you are about to touch. Nothing here is
required reading before acting.

Keeping it small:

- One line per class of failure, never per incident. A new case of a listed
  class edits that line.
- No dates, unit ids or history: the evidence holds those.
- A section holds at most 12 lines. To add to a full one, first merge two
  lines or move one up to a guard or a rule.
- A line leaves in the commit that adds the guard or the test covering it.
- A line names the trap and the way round it, in one or two sentences.

## Landing and commits

- The commit hook accepts only the verbs in `IMPERATIVE_VERBS`
  (`scripts/commit_scope.py`). Pass `--summary` from the first run and check
  it with `echo <path> | python3 scripts/commit_scope.py --check "<subject>"`;
  without piped paths the check waits on stdin for ever.
- A commit on a unit branch is `<prefix>-maintenance:`. Only the landing bumps
  a version, so `-bug` and `-milestone` are refused there.
- Preflight needs the unit's ledger row `active` with its evidence link, and
  the branch may change the plan only in that row.
- A landing with a project prefix refuses suite-owned files, whatever the
  prefix of the branch commit that holds them. Keep them off the branch.
- A landing runs the canonical checkout's tool as it was before the landing,
  so a change to a landing tool never tests itself. A new test that reads
  real repository files and runs only in CI must be listed in
  `REGISTRY_COUPLED_TESTS` (`scripts/land-unit.py`), or a later unit lands
  green and turns `main` red.
- `pre_guards` runs guards that `session-checks.py` does not:
  `check-crate-size.py` (20000 lines per package, an app included),
  `activation_contract.py` (allowlist rows for an app's interface literals)
  and `check-architecture-contract.sh`. Run them by hand before landing a new
  app or growth of a toolkit crate.
- A failure at the first step's `git fetch` changed nothing: run the same
  command again. A push that timed out after the seal: `--continue`, which
  repeats only the push.
- Keep the landing's whole output in a file. A pipe through `tail` hides the
  failing line.
- The documentation guard walks untracked directories. Scratch workspaces
  with relative links stay outside the checkout.
- The pre-commit hook compares a staged ledger with the canonical checkout's
  copy. Stage the ledger row after rebuilding the branch on current `main`.
- The root `AGENTS.md` sits at its preflight byte budget. A new rule goes in
  a standard or a contract.
- Product copy in another language passes the language guard only as a quoted
  string literal inside a code span or a fenced block.

## Stacked units and rebases

- A landed dependency is one squashed commit, not the bytes of its branch.
  Rebase the next unit with `git rebase --onto origin/main <old tip of the
  dependency>`, or reset to `origin/main` and cherry-pick the unit's own
  commits. A plain rebase replays the dependency and conflicts everywhere.
- In a ledger or a `VALIDATION.md` conflict, rebuild the file as
  `origin/main`'s copy plus the unit's own row or section. A hand merge of
  both sides leaves shared trailing lines under the wrong section.
- A rebase flips the sides: inside the landing worktree `--ours` is `main`.
- List conflicts with `git diff --name-only --diff-filter=U`, never from a
  cut `git status`, and run `cargo fmt --check` right after resolving.

## Tests and load

- A test that needs a burst to fall inside a real-time window fails on a busy
  runner. Extract the loop and drive the window from the test.
- Deadline and event-order tests fail above a load of about 8 and pass alone:
  `a_sigterm_right_after_the_spawn_does_not_kill_the_lock`,
  `failed_retries_start_no_watcher_and_a_lane_keeps_one_for_life`,
  `a_focused_minimize_is_confirmed_by_the_window_niri_resolved`. Rerun the
  failed test alone, record its name and the load, then `--continue`. Do not
  loop full passes under load.
- A process started from a background job ignores SIGINT and its children
  inherit that. A test that sends INT to a driver starts it through
  `env --default-signal=INT`.
- A wait loop on `pgrep -f` or `ps | grep` matches its own shell and other
  sessions' loops. Wait on a pid or a status file.
- Filtered tests miss contracts held in another module. Known ones: a bar
  piece's `face()` text must be a string its view draws
  (`a_face_text_is_the_string_the_bar_shows`); the lock guard refuses the
  word "unlock" in shell sources outside `#[cfg(test)]`, a `tests.rs` under
  `src/` included; `lock_scripts.rs` and `greeter_scripts.rs` read the
  literal `test --workspace --locked)` in the shell's verify entry.
- A headless gamescope has no refresh limit: what draws on every frame runs
  hundreds of times a second there. Count the frames (`attach` lines under
  `WAYLAND_DEBUG=1`) before quoting a processor share.
- A test helper that writes state by hand skips the gate production goes
  through. Drive the public entry, or the test passes on a path users never
  take.

## Processes and signals

- Never signal a process found by looking up a parent. An orphan's parent is
  `systemd --user`, and a TERM there ends the author's session. Stop only a
  pid or a process group you started.
- The `celestina-wayland` runtime blocks SIGINT and SIGTERM in the main
  thread, and every thread and child started later inherits the mask. A child
  that must stop on a signal is spawned with an empty mask, as
  `selenita_core::runner` does.

## D-Bus and the compositor

- An answer or a timer that can outlive its request names it: a slot that takes
  the next request otherwise gets the earlier one's yes. A call that reads before
  it takes the slot also checks for a cancel made during the read.
- A registration method must not emit its signal for a repeat registration:
  a client that registers again on that signal loops with the service at full
  CPU.
- zbus applies a connection's `method_timeout` in `call_method` only.
  `Proxy::call_with_flags` is unbounded: race it with a timer.
- While a surface holds `Exclusive` keyboard, niri reports no focused window.
  Read the focused workspace's `active_window_id`.
- niri's first model can carry workspaces and no windows, and a key can
  arrive before its modifiers. Act on neither alone.
- An `xdg_popup` grab does not close a menu for a press in the same client's
  window. The host closes it.
- obexd forgets a transfer's `Filename` in the step that signals `complete`,
  takes `Transfer1.Cancel` only from the agent's own connection, and accepts a
  push whose agent has not answered in 60 s. Read the name while `active`,
  cancel on that connection, refuse sooner.
- `open_app` takes the desktop id with its `.desktop` suffix.

## Drawing and layout

- femtovg builds its antialiasing fringe for counter-clockwise solid
  contours: a clockwise one grows a device pixel. Mark contours `Solid` and
  never compensate with an inset. A zero-length segment spikes the fringe.
- Two contours that cross on translucent glass blend their fringes twice.
  Draw what touches a shape as part of its outline.
- taffy panics when a node with absolutely placed children is left with none
  or is hidden. Renew the layout node.
- libmpv bakes black bars into a render target of another shape than the
  video. Ask for the video's shape (`frame_fitted`) to draw it into a fitted rect.
- A body change behind a sheet's revision draws no frame unless the Island
  is marked stale. A probe that moves the pointer after a click hides this.
- `Tree` slides lag one frame. Rows that follow a growing card use
  `slide_with(Duration::ZERO, ..)`.
- A closure that borrows the painter mutably fails silently inside a frame,
  which already holds it. Pass the frame's measure in.
- A node with no definite size takes its content's: a root's `grow()` means
  nothing and a pane of absolute children is 0 px wide. Size the root with
  `cx.size` and test the page's rect against the window.
- `glass_plate()` is blurred by the compositor, which sees only what lies
  behind the window. A card over the window's own content is `frosted()`.

## CEF

- `CefStringList::clone` (cef-rs) copies the opaque handle, not the list:
  the copy reads as empty and printing it crashes. Read a lent list through
  a borrowed view, `cef::strings`.
- Blink may install its interfaces again on an empty document's window, and
  a property a page script made non-configurable there ends the renderer
  (V8 `FromJust`). Lock a global only in a document that is not
  `about:blank`.
- A Chromium prompt that draws in Chrome's own window (FedCM's account chooser,
  digital credentials) ends the browser process in a windowless view.
  Turn its feature off, or prove it in the harness, before a page can reach it.
- A windowless view has no window size: `FileChooserMinWindowSize` cancels
  every file dialog before `CefDialogHandler` hears of it.
- Cancelling a pop-up in `on_before_popup` and loading its address in another
  view loses `window.opener`; sign-in pages then stay blank.
