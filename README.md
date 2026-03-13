# opera

Development workflow orchestrator. Manages projects, branches, and tasks using git worktrees and tmux sessions so you can work on multiple branches simultaneously without context-switching overhead. Includes a Telegram bot for remote development — create tasks, approve plans, and manage branches from your phone via AFK mode.

## Architecture

Opera has three components that communicate via Unix sockets (NDJSON protocol):

```
CLI (opera) ──unix socket──▶ Opera Server (opera-server)
                                   │              │
                             [state.json]    unix socket (bidirectional)
                                   │              │
                          tmux / git / claude      ▼
                                            Telegram Bot (bun)
                                                   │
                                              [TG Bot API]
```

- **`opera`** — CLI client. Parses commands, sends to server, prints results.
- **`opera-server`** — long-running daemon. Manages state, tmux sessions, git worktrees, Claude Code instances. Communicates with the Telegram bot via `bot.sock`.
- **`telegram-bot`** — TypeScript/Bun Telegram bot. Forum topics per branch, task approval flow, inline keyboards. Communicates back to opera server via `opera.sock`.

Communication is bidirectional:
- **Server → Bot** (`bot.sock`): `project:create`, `branch:created`, `branch:removed`
- **Bot → Server** (`opera.sock`): `claude:spawn`, `claude:stop`, `branch:create`, `branch:remove`

## Quick start

### 1. Build

```sh
cd opera
cargo build --release
```

Binaries are placed in `opera/target/release/`:
- `opera` (CLI)
- `opera-server` (daemon)

### 2. Configure

Run the interactive setup wizard:

```sh
opera init
```

This walks you through project root, default branch, tmux windows, env files, and Claude permissions mode. Generates `~/.config/opera/opera.json`.

Or create the config manually:

```json
{
  "projects": {
    "myapp": {
      "root": "~/dev/myapp",
      "defaultBranch": "main",
      "windows": ["claude", "editor", "shell"],
      "envFiles": [".env", ".env.local"]
    }
  },
  "botSocket": "~/.local/share/opera/bot.sock"
}
```

| Field | Default | Description |
|-------|---------|-------------|
| `root` | *(required)* | Path to the project's git repo |
| `defaultBranch` | `"main"` | Primary branch (not removable) |
| `windows` | `["claude", "editor", "shell"]` | Tmux windows created per branch session |
| `envFiles` | `[]` | Files copied from root into new worktrees |
| `setupCommand` | `null` | Command to run after creating a worktree |
| `claudeMode` | `"interactive"` | `"interactive"` or `"auto"` (dangerously skip permissions) |
| `botSocket` | `"~/.local/share/opera/bot.sock"` | Path to Telegram bot's Unix socket |

### 3. Start the server

```sh
opera-server
```

The server auto-starts from the CLI if not running.

### 4. Use the CLI

```sh
# Start a project (creates tmux sessions for all branches)
opera myapp start

# Create a new branch (git worktree + tmux session)
opera myapp branch auth-refactor

# List branches
opera myapp branch ls

# Attach to a branch session
opera myapp auth-refactor start

# Create a task and spawn Claude
opera myapp auth-refactor task fix-login
opera myapp auth-refactor fix-login claude

# Remove a branch (fails if worktree is dirty)
opera myapp auth-refactor remove

# Force-remove a dirty branch
opera myapp auth-refactor remove --force
```

Run `opera --help` for the full command reference, or `opera <project>` / `opera <project> <branch>` for contextual help.

## Telegram integration

The Telegram bot enables remote development when you're away from the keyboard.

### Setup

```sh
cd telegram-bot
bun install
```

Create `telegram-bot/.env`:

```
TG_BOT_TOKEN=your-bot-token
TG_ALLOWED_USERS=your-telegram-user-id
OPERA_SERVER_SOCKET_PATH=~/.local/share/opera/opera.sock
```

```sh
bun run dev
```

### Deep link flow (project ↔ TG group linking)

Each project maps to a Telegram supergroup with Forum Topics enabled:

1. `opera afk` — sends `project:create` to the bot for each project
2. Bot returns a deep link URL for unlinked projects
3. Click the link → create/select a TG group → bot is added automatically
4. Bot links the project to the group, syncs existing branches as forum topics

### AFK mode

```sh
# Enter AFK mode — sync projects to Telegram
opera afk

# Return from AFK mode
opera atk
```

`opera afk` registers all projects with the bot, syncs existing branches as forum topics, and prints deep links for any projects not yet linked to a TG group. The bot becomes the primary interface for approvals and feedback.

### What the bot does

- Creates a **Forum Topic** per branch in the project's TG group
- Multiple **tasks** (Claude sessions) per branch, one active at a time
- `/branch <name> [prompt]` in General → creates topic + branch (+ initial task if prompt given)
- `/task <name> <prompt>` in branch topic → creates new task within the branch
- `/tasks` lists tasks, `/switch N` changes active task
- Full task lifecycle: planning → approval → execution → stage → commit → push
- Iterative re-planning via freeform messages in the topic
- Inline keyboards for approve/reject, stage, commit, push confirmations
- On approval, sends `claude:spawn` to the opera server to start Claude
- On cancel, sends `claude:stop` and optionally `branch:remove`
- Graceful degradation: if opera server is down, TG state transitions still proceed

### Bot commands

| Command | Where | Description |
|---------|-------|-------------|
| `/branch <name> [prompt]` | Group General | Create a branch topic (+ initial task if prompt given) |
| `/task <name> <prompt>` | Branch topic | Create a new task within the branch |
| `/tasks` | Branch topic | List tasks with active marker |
| `/switch <N>` | Branch topic | Switch active task by number |
| `/status` | DM or Group | Show project/branch status |
| `/plan` | Branch topic | Show active task's current plan |
| `/output` | Branch topic | Show active task's last execution output |
| `/gdiff` | Branch topic | Show git diff |
| `/files` | Branch topic | List changed files |
| `/cancel` | Branch topic | Cancel active task |
| `/stage` | Branch topic | Stage changes |
| `/commit` | Branch topic | Commit changes |
| `/push` | Branch topic | Push to remote |
| `/help` | Anywhere | Command reference |

## CLI reference

### Static commands

| Command | Description |
|---------|-------------|
| `opera init` | Interactive project setup wizard |
| `opera ls` | List all projects |
| `opera go` | Interactive project/branch navigator — select and attach |
| `opera status` | Show system status dashboard |
| `opera reset` | Kill server, clear state, and restart fresh |
| `opera afk` | Enter AFK mode — sync projects to Telegram |
| `opera atk` | Return from AFK mode |
| `opera project init` | Add another project |
| `opera project remove <name>` | Remove a project |

### Dynamic commands (positional)

**Project-level:**

| Command | Description |
|---------|-------------|
| `opera <project> start` | Start project (tmux sessions for all branches) |
| `opera <project> remove` | Remove a project |

**Branch-level:**

| Command | Description |
|---------|-------------|
| `opera <project> branch <name>` | Create a new branch (worktree + tmux) |
| `opera <project> branch ls` | List branches |
| `opera <project> prune [--force]` | Remove branches merged into default branch |
| `opera <project> <branch> start` | Attach to a branch session |
| `opera <project> <branch> remove [--force\|-y]` | Remove a branch |

**Task-level:**

| Command | Description |
|---------|-------------|
| `opera <project> <branch> task <name>` | Create a task |
| `opera <project> <branch> task ls` | List tasks |
| `opera <project> <branch> <task> remove` | Remove a task |
| `opera <project> <branch> <task> claude` | Spawn Claude on a task and attach |
| `opera <project> <branch> <task> stop` | Stop Claude on a task |

## How it works

When you run `opera myapp start`, the server:

1. Reads the project config from `opera.json`
2. Discovers existing git worktrees
3. Creates a tmux server with socket `opera-myapp`
4. Creates a tmux session per branch, each with the configured windows
5. Persists state to `~/.local/share/opera/state.json`

When you create a branch with `opera myapp branch feature-x`:

1. Creates a git worktree at `~/dev/myapp-feature-x/`
2. Copies any configured env files into the worktree
3. Creates a tmux session `feature-x` under the project's tmux socket
4. Notifies the Telegram bot (`branch:created`) — creates a forum topic if project is linked
5. You attach with `tmux -L opera-myapp attach -t feature-x`

Removing a branch tears down the tmux session, removes the git worktree, and notifies the bot to close the forum topic. Use `--force` or `-y` to skip the dirty-worktree check.

## License

MIT
