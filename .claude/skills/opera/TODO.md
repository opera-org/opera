# Opera — TODO

> **Important for Claude:** Do NOT start working on any of these items without explicit user confirmation. These are future tasks to be discussed and scoped before implementation. When a user asks to work on one, plan the approach first and get approval.

---

## Current State Summary

### What's Built & Working

**Opera CLI + Server (Rust):**
- Full project/branch/task/claude lifecycle via CLI commands
- tmux session management (project/branch naming, window creation, auto-attach)
- Git worktree operations (create, remove, prune merged branches, env file copying)
- Claude Code spawning with hooks (`opera notify` → desktop notifications via terminal-notifier + tmux bell)
- Interactive init wizard, shell completions (zsh/bash), status dashboard, reset
- Config file watching with hot reload
- State persistence (state.json) on every mutation
- Auto-start server from CLI if not running
- Install script

**Telegram Bot (TypeScript/Bun):**
- Full task lifecycle state machine: `created → planning → plan_ready → approved → executing → executed → committed → pushed`
- Forum topics per task, inline keyboards for approval/stage/commit/push
- Iterative re-planning from any state via freeform messages
- Non-destructive cancel flow (keep or delete topic)
- Deep link guided flow for project ↔ group linking
- Pending branches buffer (queued before group is linked, synced after)
- Auth middleware, topic router, message splitting

**Socket Integration (opera server → bot):**
- `project:create` — creates pending project, returns deep link
- `project:sync` — syncs tasks as forum topics
- `project:remove` — soft-deletes project
- `branch:created` — creates forum topic + task (or queues as pending)
- `branch:removed` — cancels task, deletes forum topic

### What's NOT Built

- Telegram auth in `opera init` — optional tdlib/userbot login for automated group creation
- `opera afk` / `opera atk` — stubbed with `todo!()` in Rust
- Real pipeline — `StubPipelineHandler` returns fake data with delays
- Reverse socket (bot → opera server) — bot can't trigger execution
- Branch creation from TG (`/task` → opera server)
- Pipeline interruption
- Interactive prompts from Claude in TG

---

## 1. Telegram auth in `opera init` (optional)

An optional step in the init wizard where the user logs into Telegram via phone number + OTP. This enables **Path A (automated)** group creation — when `opera afk` runs, the system can automatically create supergroups, enable forum topics, and add the bot as admin with the right permissions. Without auth, the system falls back to **Path B (manual deep link)** which is already fully implemented.

### Two paths for project ↔ group linking

**Path A — Automated (requires TG auth):**
`opera afk` → for each project, tdlib/userbot creates a supergroup → enables Topics → adds bot as admin (manage_topics, pin_messages, delete_messages) → project linked automatically

**Path B — Manual deep link (no auth, current flow):**
`opera afk` → sends `project:create` to bot → bot returns deep link → CLI prints it → user clicks → creates/selects group → adds bot → `/start@bot project` links it

### What needs to happen

1. **Add optional TG auth step to `opera init`** — after the Claude section, ask "Connect Telegram? (optional)" with a description of what it enables
2. **If yes:** prompt for phone number → call TG API to send OTP → prompt for OTP code → store session/auth token securely
3. **Store auth state** in config or a separate credentials file (NOT in `opera.json` — sensitive data)
4. **tdlib or grammjs userbot client** — need a library that can act as a Telegram user (not bot). Options:
   - `tdlib` (C++ lib with Rust bindings via `tdlib-rs` or `rust-tdlib`)
   - `grammjs` / `gramme.rs` (MTProto implementation)
   - Shell out to a Python/Node script that handles the userbot part
5. **Group creation logic** — when `opera afk` detects auth is available and a project has no linked group:
   - Create supergroup named after project (e.g. "Opera: myapp")
   - Enable forum topics on the group
   - Add the bot to the group as admin with required permissions
   - Bot's `my_chat_member` handler picks it up and links the project automatically

### Open questions

- Which tdlib binding / MTProto library to use in Rust?
- Where to store the session token? `~/.config/opera/telegram-session` or keychain?
- Should the auth flow be in `opera init` only, or also available as `opera telegram auth`?
- Should we support re-auth / logout?

### Dependencies

- None — this is a standalone auth flow. `opera afk` will check for auth and choose Path A or B accordingly.

---

## 2. `opera afk` / `opera atk` implementation

The trigger for the entire TG-based remote development flow. Without `afk`, there's no way to initiate the bot ↔ server bridge (it's what sends `project:create` to the bot and returns the deep link).

### What `opera afk` needs to do

1. **Snapshot tmux state** — save current sessions, active windows per project to state.json
2. **Sync to Telegram** — for each project, send `project:create` to bot (returns deep link if not yet linked)
3. **Print deep links** for any projects that need group linking
4. **Optionally spin up executors** — create tmux window with Claude in auto mode per project (deferred, can be manual via `opera <proj> <branch> <task> claude`)
5. **Set AFK flag** in state so `opera status` reflects it

### What `opera atk` needs to do

1. **Restore tmux snapshot** — reselect active windows
2. **Kill executor windows** if any were created
3. **Clear AFK flag** from state
4. **Optionally disconnect TG sync** (or just leave it running)

### Dependencies

- None — all building blocks exist (socket client in Rust, `project:create` handler in bot, tmux snapshot functions stubbed)

### Open questions

- Should `afk` be project-scoped (`opera afk -p myapp`) or global?
- Should executors be auto-created or manual?
- What happens to running Claude sessions when entering AFK?

---

## 3. Real pipeline (replace stub with Claude Code CLI)

The `StubPipelineHandler` needs to be replaced with a real implementation that uses Claude Code CLI in tmux windows.

### What needs to happen

**Planning phase:**
- Bot receives prompt (from `/task` or freeform message in topic)
- Pipeline tells opera server to spawn Claude in the branch's tmux window with the prompt
- Claude generates a plan, outputs it
- Pipeline captures output and sends it back to the forum topic
- Shows approval keyboard

**Execution phase:**
- User approves in TG → bot tells opera server to continue/re-run Claude
- Claude executes the plan
- Output streamed/captured back to topic
- Shows stage/commit/push flow

### Key design decisions needed

- **How does the bot trigger execution?** Requires reverse socket (item #3) or the bot connecting to the opera server socket as a client
- **How is output captured?** Options: Claude hooks (`Stop`/`Notification`), tmux capture-pane, log file tailing
- **How does the bot know Claude is done?** The `Stop` hook fires `opera notify` — could be extended to also notify the bot
- **Planning vs execution mode:** Does Claude get the full prompt once, or does it get "plan this" then separately "execute this plan"?

### Dependencies

- Reverse socket (item #3) — bot needs to tell opera server "run Claude"
- Or: the bot could directly call `opera <proj> <branch> <task> claude` via child process (simpler but couples bot to CLI)

---

## 4. Reverse socket (bot → opera server)

Currently communication is one-way: opera server → bot. For the bot to trigger actions (approve → execute, cancel → remove branch), it needs to talk back.

### Options

**A. Bot connects to opera server socket as client:**
- Bot sends NDJSON commands to `~/.local/share/opera/opera.sock`
- Reuses existing socket protocol
- Simplest to implement — opera server already has the dispatch table
- Bot just needs a `sendToOperaServer()` utility

**B. HTTP/webhook from bot to opera server:**
- More complex, less aligned with current architecture

**C. Bot shells out to CLI:**
- `exec("opera myapp my-branch my-task claude")`
- Quick and dirty, but workable for MVP

### Recommended approach

Option A — bot connects to opera server socket. Add a `sendToOperaServer(command, payload)` function in the bot that mirrors how the CLI talks to the server. The bot already knows project/branch/task names from its own state.

### New commands needed (bot → opera server)

| Command | When | What it does |
|---------|------|-------------|
| `claude:spawn` | User approves plan in TG | Spawn Claude in task's tmux window |
| `claude:stop` | User cancels in TG | Stop Claude in tmux window |
| `branch:create` | `/task` in TG (future) | Create worktree + tmux session |
| `branch:remove` | `/cancel` + delete in TG | Remove worktree + tmux session |

### Dependencies

- Opera server socket must be running and accessible from the bot process

---

## 5. Pipeline interruption (escape key equivalent)

In CLI Claude Code, pressing Escape interrupts the current operation. The TG bot needs an equivalent.

### What needs to happen

- Add `/stop` command or inline "Stop" button during active pipeline states (`planning`, `executing`)
- Pipeline handler gets an `onInterrupt(task)` method
- Real pipeline sends SIGINT/Escape to Claude Code tmux pane
- After interruption, task enters a state where user can type new message to continue

### Open questions

- Should interruption during `planning` vs `executing` behave differently?
- Should there be a confirmation? Or immediate?
- What state after interruption? New `interrupted` state, or reuse existing states?

### Dependencies

- Real pipeline (item #2) — interruption only matters with real Claude

---

## 6. Topic deletion → branch removal sync (TG → Opera Server)

When a forum topic is deleted in Telegram, the corresponding branch should be cleaned up.

### Recommended approach

Telegram doesn't send webhooks for topic deletion. Simplest path:
- Only allow topic deletion through the bot's UI (`/cancel` → Delete Topic, post-push Close & Delete)
- These flows already know to clean up state
- Add a `/sync` reconciliation command as safety net for orphaned state
- Once reverse socket (item #3) exists, bot can notify opera server to remove branches

### Dependencies

- Reverse socket (item #3) — for bot to tell opera server to clean up

---

## 7. Interactive prompts in TG (Claude's AskUserQuestion equivalent)

During planning, Claude sometimes asks the user to choose between approaches. The TG bot needs to support this.

### What needs to happen

- Pipeline interface gets `onPromptUser(task, question, options)` method
- Bot renders question as message + inline keyboard with options
- Task enters `awaiting_input` state while waiting
- User's selection resolves the pipeline's waiting promise
- Real pipeline: Claude outputs structured prompts via hooks → relayed to bot → answer sent back via tmux send-keys

### Dependencies

- Real pipeline (item #2) — prompts come from Claude
- Reverse socket (item #3) — answers need to reach Claude

---

## Priority Order

1. **Telegram auth** — optional, but unblocks automated group creation in `opera afk`
2. **`opera afk`** — unblocks the TG integration flow (works with or without auth — deep link fallback)
3. **Real pipeline** — makes the system actually useful
4. **Reverse socket** — unblocks bot → server communication
5. **Pipeline interruption** — safety feature for real pipeline
6. **Topic deletion sync** — cleanup/consistency
7. **Interactive prompts** — polish

---

## Reference

- [AFK/ATK Mode](references/afk-atk-mode.md) — detailed AFK/ATK flow design
- [Socket Protocol](references/socket-protocol.md) — current bot socket commands
- [Architecture](references/architecture.md) — IPC between CLI, server, and bot
- [Claude Integration](references/claude-integration.md) — Claude Code spawning, hooks, plan/execute modes
- [Telegram Integration](references/telegram-integration.md) — iterative re-planning, task lifecycle
