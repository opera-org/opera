---
name: opera
description: |
  Opera is a development workflow management system. Use this skill when the user asks about:
  building the Opera CLI or server (Rust), managing projects/branches/tasks, tmux session
  management, git worktree operations, Claude Code spawning and hooks, Telegram bot integration,
  AFK/ATK remote development mode, desktop notifications, opera.json configuration, or any
  component of the Opera system described here.
---

# Opera

Opera is a development workflow orchestrator that manages projects, git worktrees, tmux sessions,
Claude Code instances, and Telegram bot integration from a unified system. It lets a developer
spin up isolated working environments per branch, run Claude Code agents in tmux panes with
hooks for desktop notifications, and switch to remote development via Telegram when away from
the keyboard.

## Architecture Overview

Opera has three components that communicate via Unix sockets using NDJSON protocol:

```
User
 │
 ▼
CLI (Rust, short-lived) ──unix socket──▶ Opera Server (Rust, daemon)
                                              │              │
                                        [state.json]    unix socket
                                              │              │
                                     tmux / git / claude     ▼
                                                      Bot Server (TS/Bun, daemon)
                                                             │
                                                        [TG Bot API]
```

- **CLI** (`opera`): Short-lived process. Parses commands, sends socket message to Opera Server,
  prints response, exits.
- **Opera Server** (`opera-server`): Long-running daemon. Manages state, orchestrates tmux/git/claude
  operations, communicates with Bot Server.
- **Bot Server** (`telegram-bot/`): Existing TypeScript/Bun Telegram bot. Handles TG interactions,
  forum topics, task approval flows. Opera Server connects to it via its existing socket protocol.

> **Deep dive**: [references/architecture.md](references/architecture.md) — IPC protocol details,
> socket command lists, error handling, graceful shutdown.

## Tech Stack

| Component | Language | Key Crates/Packages |
|-----------|----------|-------------------|
| CLI | Rust | `clap`, `serde_json`, `tokio` (client only) |
| Opera Server | Rust | `tokio`, `serde_json`, `serde`, `nix`, `notify` (fs watcher) |
| Bot Server | TypeScript/Bun | `grammy`, `zod` |
| Config | JSON | `opera.json` at `~/.config/opera/opera.json` |

## Core Workflow

A typical session:

```bash
# 1. First-time setup — interactive wizard
opera init

# 2. Start working on a project — creates/attaches tmux socket + sessions
opera my-app start

# 3. Create a new branch — creates git worktree + tmux session
opera my-app branch auth-refactor

# 4. Start working on the branch
opera my-app auth-refactor start

# 5. Spin up a Claude Code task within the branch
opera my-app auth-refactor task fix-login-bug

# 6. Going away — sync to Telegram for remote dev
opera afk

# 7. Back at keyboard — restore local state
opera atk
```

> **Full command reference**: [references/cli-commands.md](references/cli-commands.md) — all 15
> commands with synopsis, args, options, examples.

## State Model

Opera manages a hierarchy: **Projects → Branches → Tasks**.

```
OperaState
├── projects: Map<name, ProjectState>
│   ├── name: String
│   ├── root_dir: PathBuf
│   ├── tmux_socket: String           # "opera-<project>"
│   ├── config: ProjectConfig         # windows, env patterns, etc.
│   └── branches: Map<name, BranchState>
│       ├── name: String
│       ├── worktree_path: PathBuf
│       ├── tmux_session: String
│       └── tasks: Map<name, TaskState>
│           ├── name: String
│           ├── tmux_window: String
│           ├── claude_session_id: Option<String>
│           └── mode: "plan" | "execute" | "idle"
├── afk_state: Option<AfkSnapshot>
└── global_config: OperaConfig
```

State is persisted to `~/.local/share/opera/state.json` on every mutation.

> **Deep dive**: [references/opera-server.md](references/opera-server.md) — full Rust struct
> definitions, state transitions, command handler dispatch.

## Config File

Opera reads its config from `~/.config/opera/opera.json`. Minimal shape:

```jsonc
{
  "projects": {
    "my-app": {
      "rootDir": "~/.dev/my-app",
      "windows": ["claude", "editor", "shell"],
      "envCopyPatterns": [".env", ".env.local"],
      "defaultBranch": "main"
    }
  },
  "botSocket": "~/.local/share/opera/bot.sock",  // default, can be omitted
  "telegram": null,  // optional — for future automated group creation
  "socketDir": "~/.local/share/opera",
  "logLevel": "info"
}
```

The config auto-reloads on file changes (via `notify` crate with debounce).

> **Full schema**: [references/config-schema.md](references/config-schema.md) — complete field
> definitions, validation rules, migration from existing `.env` approach.
>
> **Example file**: [assets/opera.example.json](assets/opera.example.json)

## tmux Layout

Each project gets an isolated tmux **socket** (`tmux -L opera-<project>`). Within that socket:

- Each **branch** gets a tmux **session** (named after the branch)
- Each **task** gets a tmux **window** within its branch's session
- Configured windows (default: claude, editor, shell) are also created per session

```
tmux -L opera-my-app          # project socket
├── session: main             # main branch session
│   ├── window: claude
│   ├── window: editor
│   ├── window: shell
│   └── window: fix-login     # task window with Claude
├── session: auth-refactor    # branch session
│   ├── window: claude
│   ├── window: editor
│   ├── window: shell
│   └── window: add-oauth     # task window with Claude
```

> **Deep dive**: [references/tmux-management.md](references/tmux-management.md) — Rust command
> templates, session detection, cleanup patterns, AFK snapshot/restore.

## Git Worktrees

Each branch maps to a git worktree. Directory layout:

```
~/.dev/
├── my-app/                    # rootDir (main branch)
├── my-app-auth-refactor/      # worktree for auth-refactor branch
└── my-app-fix-payments/       # worktree for fix-payments branch
```

Worktrees are created at `<parentDir>/<project>-<branch>/`. The main branch uses `rootDir`
directly. `.env` files are copied from main per `envCopyPatterns` config.

> **Deep dive**: [references/git-worktree.md](references/git-worktree.md) — creation, `.env`
> copying, cleanup, dirty checks.

## Claude Code Integration

Claude Code instances run in tmux windows. Opera:

1. Spawns Claude via `tmux send-keys` into a task window
2. Configures hooks in `.claude/hooks.json` per worktree for notifications
3. Hook `Stop` event → `opera-hook-notify complete <project> <branch> <task>` → socket message
   to Opera Server → macOS desktop notification via `osascript`

Two modes: **plan** (read-only, generates plans) and **execute** (makes changes).

> **Deep dive**: [references/claude-integration.md](references/claude-integration.md) — spawning,
> hooks config, plan vs execute mode, session tracking.
>
> **Example hooks**: [assets/hooks.example.json](assets/hooks.example.json)

## AFK/ATK Mode

AFK mode enables remote development via Telegram:

- `opera afk` — sends `project:create` for each project (returns deep link if not yet linked),
  syncs existing branches as forum topics via `branch:created`, sets AFK flag with timestamp.
  Prints per-project status with deep links for unlinked projects and branch sync counts.
- `opera atk` — clears AFK flag, persists state.

In AFK mode, the TG bot becomes the primary interface for approvals and feedback.

**Not yet implemented**: tmux snapshot/restore, executor Claude auto-spawn, project-scoped AFK.

> **Deep dive**: [references/afk-atk-mode.md](references/afk-atk-mode.md) — state machine,
> entry/exit flows, edge cases, scoped AFK with `--project`.

## Telegram Integration

Communication is **bidirectional** via Unix sockets:

- **Opera Server → Bot** (`bot.sock`): `project:create`, `project:sync`, `project:remove`,
  `branch:created`, `branch:removed` — syncs state to Telegram
- **Bot → Opera Server** (`opera.sock`): `claude:spawn`, `claude:stop`, `branch:create`,
  `branch:remove` — triggers actions from TG approval flow

The bot handles:

- Supergroups per project, forum topics per branch (BranchState)
- Multiple tasks (Claude sessions) per branch, one active at a time
- `/branch` in General → creates topic + branch. `/task` in topic → creates task within branch.
- Task approval flow (plan → approve → execute → stage → commit → push)
- Active task resolution: all topic commands operate on `branch.activeTaskId`
- User feedback capture in forum topics
- Reverse socket calls are non-blocking: if opera server is down, TG state transitions still proceed

> **Deep dive**: [references/telegram-integration.md](references/telegram-integration.md) —
> existing bot architecture, gradual integration strategy, new socket commands.
>
> **Existing code patterns**: [references/existing-codebase.md](references/existing-codebase.md) —
> Manager+Store pattern, socket server, bot commands, code style.

## Terminology

The TG bot now uses the same terminology as the Opera CLI:

| Term | Opera CLI | TG Bot | Description |
|------|-----------|--------|-------------|
| **Project** | Project | Project | A codebase/repository. Maps to a TG supergroup. |
| **Branch** | Branch (worktree + tmux session) | BranchState (forum topic) | A unit of work with its own git branch. |
| **Task** | Task (tmux window + Claude) | TaskState (Claude session) | A Claude Code instance within a branch. Multiple per branch. |

`branch:created` on the server side creates a `BranchState` on the bot side. Tasks are created within branches via `/task` or freeform messages.

## Implementation Order

Build Opera in this order, each step building on the previous:

1. **Config system** — `opera.json` loader, Zod-like validation in Rust, file watcher
2. **Opera Server skeleton** — tokio async, socket listener, state management, command dispatch
3. **CLI framework** — clap command parser, socket client, response printing
4. **Project management** — `init`, `project init/remove`, `ls`
5. **tmux integration** — socket/session/window creation, `start` commands
6. **Git worktree management** — `branch` command, worktree creation, `.env` copying
7. **Claude Code spawning** — `task` command, tmux pane spawning, hooks setup
8. **Desktop notifications** — `opera-hook-notify` script, `osascript` integration
9. **TG bot integration** — Opera Server ↔ Bot Server socket communication
10. **AFK/ATK mode** — state snapshot, TG sync, executor management
11. **Cleanup commands** — all `remove` commands with confirmation
12. **`opera init` wizard** — interactive setup flow

## Repo Structure

The Rust code lives alongside the existing TypeScript bot:

```
opera-org/main/
├── opera/                      # Rust workspace
│   ├── Cargo.toml
│   └── src/
│       ├── bin/
│       │   ├── opera.rs        # CLI entry point
│       │   └── opera-server.rs # Server entry point
│       └── lib/
│           ├── mod.rs          # Shared library root
│           ├── config.rs       # Config loading + validation
│           ├── state.rs        # State types + persistence
│           ├── socket.rs       # NDJSON socket client/server
│           ├── tmux.rs         # tmux command wrappers
│           ├── git.rs          # git worktree operations
│           ├── claude.rs       # Claude Code spawning + hooks
│           ├── notify.rs       # Desktop notifications (osascript)
│           └── commands/       # Command handlers
│               ├── mod.rs
│               ├── project.rs
│               ├── branch.rs
│               ├── task.rs
│               ├── afk.rs
│               └── config.rs
├── telegram-bot/               # TS/Bun Telegram bot
│   ├── src/
│   │   ├── index.ts
│   │   ├── config.ts
│   │   ├── bot/
│   │   ├── socket/
│   │   ├── branches/           # BranchState — one per forum topic
│   │   ├── projects/
│   │   ├── tasks/
│   │   └── pipeline/
│   └── package.json
└── README.md
```

## Reference Index

Read these files when you need deeper detail on a specific subsystem:

| File | When to Read |
|------|-------------|
| [references/architecture.md](references/architecture.md) | IPC protocol, socket commands, process model |
| [references/cli-commands.md](references/cli-commands.md) | Implementing any CLI command |
| [references/config-schema.md](references/config-schema.md) | Config loading, validation, schema |
| [references/opera-server.md](references/opera-server.md) | Server internals, state structs, command dispatch |
| [references/tmux-management.md](references/tmux-management.md) | tmux operations, lifecycle, snapshots |
| [references/git-worktree.md](references/git-worktree.md) | Worktree creation, cleanup, `.env` copying |
| [references/claude-integration.md](references/claude-integration.md) | Claude spawning, hooks, plan/execute modes |
| [references/telegram-integration.md](references/telegram-integration.md) | Bot integration, new socket commands |
| [references/afk-atk-mode.md](references/afk-atk-mode.md) | AFK/ATK state machine, flows |
| [references/existing-codebase.md](references/existing-codebase.md) | Current TS/Bun code patterns, conventions |
| [references/socket-protocol.md](references/socket-protocol.md) | Bot socket NDJSON protocol, all commands |
| [references/test-script.md](references/test-script.md) | Manual test script for TG bot features |
| [references/manual-test-opera.md](references/manual-test-opera.md) | Manual test script for Opera CLI branch commands |
| [TODO.md](TODO.md) | Future work items — do NOT start without user confirmation |
