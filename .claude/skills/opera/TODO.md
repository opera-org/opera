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
- Branch/task hierarchy: forum topics per branch, multiple tasks (Claude sessions) per branch
- `/branch <name> [prompt]` in General → creates forum topic + BranchState (+ initial task if prompt given)
- `/task <name> <prompt>` in branch topic → creates new task within branch, sets as active
- `/tasks` lists tasks with `[active]` marker, `/switch N` changes active task
- Full task lifecycle state machine: `created → planning → plan_ready → approved → executing → executed → committed → pushed`
- Active task resolution: `topicId → BranchState → activeTaskId → TaskState` (with legacy fallback)
- Inline keyboards for approval/stage/commit/push
- Iterative re-planning from any state via freeform messages
- Non-destructive cancel flow (keep or delete topic, auto-switch to remaining tasks)
- Deep link guided flow for project ↔ group linking
- Pending branches buffer (queued before group is linked, synced after)
- Auth middleware, topic router, message splitting

**Socket Integration (opera server ↔ bot, bidirectional):**
- `project:create` — creates pending project, returns deep link (server → bot)
- `project:sync` — syncs tasks as forum topics (server → bot)
- `project:remove` — soft-deletes project (server → bot)
- `branch:created` — creates forum topic + BranchState, or queues as pending (server → bot)
- `branch:removed` — cancels all tasks, removes branch, deletes forum topic (server → bot)
- `claude:spawn` — spawn Claude on a task (bot → opera server)
- `claude:stop` — stop Claude on a task (bot → opera server)
- `branch:create` — create worktree + tmux session (bot → opera server)
- `branch:remove` — remove worktree + tmux session (bot → opera server)

**AFK/ATK mode:**
- `opera afk` — sends `project:create` for each project, syncs existing branches as forum topics, sets AFK flag, prints deep links for unlinked projects
- `opera atk` — clears AFK flag

**Config:**
- `bot_socket` decoupled from `TelegramConfig` — top-level field in `OperaConfig` with default `~/.local/share/opera/bot.sock`, so bot notifications work without telegram auth

### What's NOT Built

- Telegram auth in `opera init` — optional tdlib/userbot login for automated group creation
- Pipeline interruption (`/stop` during planning/executing)
- Interactive prompts from Claude in TG (Claude's AskUserQuestion)
- AFK tmux snapshot/restore (afk currently only syncs to TG, doesn't snapshot tmux state)
- AFK executor Claude auto-spawn
- Test suite (no test files exist)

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

## 2. `opera afk` / `opera atk` — IMPLEMENTED

The trigger for the entire TG-based remote development flow. `opera afk` sends `project:create` to the bot for each project and syncs existing branches as forum topics.

### What's implemented

**`opera afk`:**
1. Sends `project:create` to bot for each configured project
2. Syncs existing non-default branches via `branch:created` notifications (creates forum topics)
3. Sets AFK flag in state with timestamp
4. Prints per-project status: linked/pending, deep link URLs for unlinked projects, branch sync count
5. Graceful degradation: if bot is unreachable, prints error but doesn't crash

**`opera atk`:**
1. Clears AFK flag from state
2. Persists state

### What's NOT yet implemented (future work)

- ~~Better deep link UX~~ — DONE: step-by-step instructions for group prep (Topics must be enabled), what the link does, and next steps
- Tmux state snapshot/restore on afk enter/exit
- Auto-spawning executor Claude sessions
- Project-scoped AFK (`opera afk -p myapp`)
- Switching running Claude sessions to plan-only mode during AFK

---

## 3. Real pipeline (replace stub with Claude Code CLI) — IMPLEMENTED

### What's implemented

The `RealPipelineHandler` replaces the stub. It uses `claude -p` (headless mode) with `--output-format stream-json --verbose` in tmux, communicating via the opera server socket.

**Planning:** `claude:spawn-plan` → Claude runs with `--allowedTools Read,Glob,Grep` and plan-mode system prompt → output streams to TG via `task:stream` → approval keyboard on completion.

**Execution:** `claude:spawn-execute` → `--resume <sessionId>` with `--dangerously-skip-permissions` → output streams → stage/commit/push flow.

**Interactive mode:** After execution, freeform messages go directly to execute mode (no approval). `/plan <msg>` re-enters plan mode.

**Completion detection:** Claude Code hooks don't fire in `-p` mode. Instead, a wrapper shell script runs `opera notify --phase <plan|execute>` after Claude exits, which reads the output file and sends `task:completed` to the opera server.

**Session tracking:** `plannerSessionId` and `executorSessionId` persisted per task for `--resume`.

**Git operations:** `git:diff`, `git:files`, `git:stage`, `git:commit`, `git:push` socket commands run git in the worktree and return output.

**Streaming:** Server-side `StreamRegistry` polls `.ndjson` output files every 2 seconds, extracts text deltas, sends `task:stream` to bot. Bot's `StreamingMessage` edits TG messages in-place.

**Commit messages:** Auto-generated conventional commit format (feat/fix/docs/refactor prefix detected from prompt keywords).

The `StubPipelineHandler` needs to be replaced with a real implementation that uses Claude Code CLI in tmux windows.

### Current bot architecture (important context for pipeline)

The TG bot now uses a **branch/task hierarchy** that aligns with the Opera server:

- **BranchState** = one per forum topic. Created by `/branch` in General topic or via `branch:created` socket event. Holds `activeTaskId`.
- **TaskState** = Claude session within a branch. Created by `/task` in a branch topic, or by freeform message in topic. Has `branchId` linking to its branch. `chatId`/`topicId` are denormalized from the branch.
- **Active task resolution**: all topic commands (`/plan`, `/output`, `/stage`, etc.) resolve via `branchManager.getActiveTaskForTopic(topicId)` → `topicId → BranchState → activeTaskId → TaskState`.
- **Multiple tasks per branch**: `/tasks` lists them, `/switch N` changes active. Cancel auto-switches to remaining tasks.

The real pipeline operates on **TaskState** (unchanged interface). It receives a task, runs Claude, and posts output to the task's topic. The branch layer is transparent to the pipeline — it only needs `task.chatId`, `task.topicId`, and the project/branch/task names for opera server commands.

### What needs to happen

**Planning phase:**
- Bot receives prompt (from `/task` in branch topic, or freeform message)
- Pipeline tells opera server to spawn Claude in the branch's tmux window with the prompt
- Claude generates a plan, outputs it
- Pipeline captures output and sends it back to the forum topic
- **Must call `taskManager.updateTask(task)` after setting `planOutput` and `status`** (see known issue below)
- Shows approval keyboard

**Execution phase:**
- User approves in TG → bot tells opera server to continue/re-run Claude
- Claude executes the plan
- Output streamed/captured back to topic
- **Must call `taskManager.updateTask(task)` after setting `executionOutput` and `status`**
- Shows stage/commit/push flow

### Known issue from stub pipeline

The current `StubPipelineHandler` mutates `task.planOutput` and `task.status` directly on the task object but does NOT call `taskManager.updateTask(task)` to persist the changes. This means `/plan` and `/output` commands return "No plan available yet" even though the plan was sent as a message to the topic. The real pipeline **must** call `taskManager.updateTask(task)` after setting `planOutput`, `executionOutput`, and `status` — otherwise these fields won't be persisted or retrievable.

### Key design decisions needed

- **How is output captured?** Options: Claude hooks (`Stop`/`Notification`), tmux capture-pane, log file tailing
- **How does the bot know Claude is done?** The `Stop` hook fires `opera notify` — could be extended to also notify the bot
- **Planning vs execution mode:** Does Claude get the full prompt once, or does it get "plan this" then separately "execute this plan"?

### Dependencies

- Reverse socket (item #4) — DONE. Bot sends `claude:spawn`/`claude:stop` to opera server via `OperaClient`.

---

## 4. Reverse socket (bot → opera server) — IMPLEMENTED

The bot connects to `opera.sock` as a client, sending NDJSON commands. This enables the TG approval flow to trigger real actions on the opera server.

### What's implemented

- `sendToOperaServer()` low-level NDJSON socket client (`telegram-bot/src/socket/client.ts`)
- `OperaClient` typed wrapper (`telegram-bot/src/socket/opera-client.ts`) with methods:
  - `claudeSpawn({project, branch, task})` — triggered on plan approval in TG
  - `claudeStop({project, branch, task})` — triggered on cancel in TG
  - `branchCreate({project, branch})` — for future `/task` → branch creation from TG
  - `branchRemove({project, branch, force?})` — triggered on cancel + delete topic in TG
- Connect-per-request pattern with 10s timeout
- `OperaClientError` with typed codes: `CONNECT_FAILED`, `TIMEOUT`, `PARSE_FAILED`, `READ_FAILED`
- Graceful degradation: `CONNECT_FAILED` → `{ok: false, error: "Opera server not running"}` (non-fatal, TG state transitions still proceed)
- `OPERA_SERVER_SOCKET_PATH` env var in bot config (defaults to `~/.local/share/opera/opera.sock`)

### Integration points

- `approve:<id>` callback → `operaClient.claudeSpawn()`
- `/cancel` command → `operaClient.claudeStop()`
- `cancel_delete:<id>` callback → `operaClient.claudeStop()` + `operaClient.branchRemove()`

---

## 5. Branch creation from Telegram (`/branch` → opera server) — IMPLEMENTED

### What's implemented

`/branch <name> [prompt]` in TG now creates the branch on the opera server (worktree + tmux session) via `operaClient.branchCreate()` before creating the forum topic. Always-on (not AFK-only). The branch:created echo from the server is deduplicated — bot registers the branch first, so the server's notification is a no-op.

During AFK mode, the user should be able to create new branches from Telegram that result in real branches on the opera server.

### Flow

1. User sends `/branch fix-auth Implement OAuth2 login` in the project's TG group (General topic)
2. Bot creates the forum topic + BranchState + initial TaskState (already works locally)
3. **NEW**: Bot sends `branch:create { project, branch: "fix-auth" }` to opera server via reverse socket
4. Opera server creates git worktree + tmux session for `fix-auth`
5. Pipeline proceeds (planning → approval → execution) on the initial task
6. User can create additional tasks within the branch via `/task <name> <prompt>` in the topic
7. When user runs `opera atk`, all branches/state created during AFK are already persisted — local tmux sessions exist and are ready to attach

### AFK-only vs always-on (confirm with human before implementing)

**Current decision: AFK-only.** The bot only sends `branch:create` to the opera server when the server is in AFK mode. This keeps TG as a remote-only interface — when at the keyboard, branches are created via `opera <project> branch <name>`.

**Alternative: always-on.** `/branch` always creates a branch on the opera server regardless of AFK state. This would make TG a first-class interface even while the developer is at their desk. Upside: simpler (no AFK gate), useful for collaborators who only use TG. Downside: branches appearing locally while you're actively working could be surprising.

> **Before implementing, ask Arjun or Matcha:** Are we sticking with AFK-only, or should `/branch` always create branches on the server regardless of AFK state?

### Other considerations

- The `branchCreate` method already exists in `OperaClient` — just needs to be wired into the `/branch` command flow
- Error handling: if opera server is down, the branch still gets created in TG (graceful degradation), but no local branch. When opera server comes back up, need a sync mechanism.
- `opera atk` sync: on ATK, opera server should verify its local state matches what the bot created during AFK (branches, tasks). May need a reconciliation step.

### Dependencies

- Reverse socket (item 4) — DONE
- Real pipeline (item 3) — for the planning/execution to actually work after branch creation

---

## 6. Pipeline interruption (escape key equivalent)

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

- Real pipeline (item 3) — interruption only matters with real Claude

---

## 7. Topic deletion → branch removal sync (TG → Opera Server)

When a forum topic is deleted in Telegram, the corresponding branch should be cleaned up.

### Recommended approach

Telegram doesn't send webhooks for topic deletion. Simplest path:
- Only allow topic deletion through the bot's UI (`/cancel` → Delete Topic, post-push Close & Delete)
- These flows already know to clean up state
- Add a `/sync` reconciliation command as safety net for orphaned state
- Once reverse socket (item #3) exists, bot can notify opera server to remove branches

### Dependencies

- Reverse socket (item 4) — DONE

---

## 8. Interactive prompts in TG (Claude's AskUserQuestion equivalent)

During planning, Claude sometimes asks the user to choose between approaches. The TG bot needs to support this.

### What needs to happen

- Pipeline interface gets `onPromptUser(task, question, options)` method
- Bot renders question as message + inline keyboard with options
- Task enters `awaiting_input` state while waiting
- User's selection resolves the pipeline's waiting promise
- Real pipeline: Claude outputs structured prompts via hooks → relayed to bot → answer sent back via tmux send-keys

### Dependencies

- Real pipeline (item 3) — prompts come from Claude
- Reverse socket (item 4) — DONE

---

## Known Issues (discovered during testing)

- **Claude Code hooks don't fire in `-p` mode** — worked around with a wrapper script that runs `opera notify` after Claude exits. If tmux shell doesn't have `opera` on PATH (e.g., `~/.cargo/bin` not in PATH), completion notifications fail silently.
- **Streaming granularity** — server polls output file every 2 seconds. For short/fast responses, output may appear all at once rather than streaming incrementally.
- **No `/stop` command** — no way to interrupt Claude mid-plan or mid-execution from TG yet (item #6).
- **Post-push cleanup** — close/delete topic flow after push not thoroughly tested with real pipeline.
- **No test suite** — zero test files for any of the pipeline, streaming, or git operations code.

---

## Priority Order

1. ~~**Real pipeline** (item 3)~~ — DONE
2. ~~**Branch creation from TG** (item 5)~~ — DONE
3. **Pipeline interruption** (item 6) — `/stop` button during planning/executing
4. **Telegram auth** (item 1) — optional, unblocks automated group creation
5. **AFK tmux snapshot/restore** (item 2) — save/restore tmux state on afk/atk
6. **Topic deletion sync** (item 7) — cleanup/consistency
7. **Interactive prompts** (item 8) — Claude's AskUserQuestion in TG

*Completed: `opera afk`/`opera atk` (item 2), reverse socket (item 4), branch/task architecture refactor, AFK deep link UX (item 2), real pipeline (item 3), branch creation from TG (item 5)*

---

## Reference

- [AFK/ATK Mode](references/afk-atk-mode.md) — detailed AFK/ATK flow design
- [Socket Protocol](references/socket-protocol.md) — current bot socket commands
- [Architecture](references/architecture.md) — IPC between CLI, server, and bot
- [Claude Integration](references/claude-integration.md) — Claude Code spawning, hooks, plan/execute modes
- [Telegram Integration](references/telegram-integration.md) — iterative re-planning, task lifecycle
