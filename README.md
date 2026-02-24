# opera

Development workflow orchestrator. Manages projects, branches, and tasks using git worktrees and tmux sessions so you can work on multiple branches simultaneously without context-switching overhead.

## Architecture

Opera is a client/server system:

- **`opera-server`** — long-running daemon that manages state, tmux sessions, git worktrees, and handles all commands via a Unix socket
- **`opera`** — CLI client that sends commands to the server and displays results
- **`telegram-bot`** — optional Telegram integration for remote notifications and AFK/ATK mode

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

Create `~/.config/opera/opera.json`:

```json
{
  "projects": {
    "myapp": {
      "root": "~/dev/myapp",
      "defaultBranch": "main",
      "windows": ["claude", "editor", "shell"],
      "envFiles": [".env", ".env.local"]
    }
  }
}
```

| Field | Default | Description |
|-------|---------|-------------|
| `root` | *(required)* | Path to the project's git repo |
| `defaultBranch` | `"main"` | Primary branch (not removable) |
| `windows` | `["claude", "editor", "shell"]` | Tmux windows created per branch session |
| `envFiles` | `[]` | Files copied from root into new worktrees |
| `setupCommand` | `null` | Command to run after creating a worktree |

### 3. Start the server

```sh
opera-server
```

### 4. Use the CLI

```sh
# Start a project (creates tmux sessions for all branches)
opera myapp start

# Create a new branch (git worktree + tmux session)
opera myapp branch auth-refactor

# List branches
opera myapp branch ls

# Get attach command for a branch
opera myapp auth-refactor start

# Attach to a branch session
tmux -L opera-myapp attach -t auth-refactor

# Remove a branch (fails if worktree is dirty)
opera myapp auth-refactor remove

# Force-remove a dirty branch
opera myapp auth-refactor remove --force
```

Run `opera --help` for the full command reference, or `opera <project>` / `opera <project> <branch>` for contextual help.

## CLI reference

### Static commands

| Command | Status | Description |
|---------|--------|-------------|
| `opera init` | working | Interactive project setup |
| `opera ls` | working | List all projects |
| `opera afk` | working | Enter AFK mode — sync projects to Telegram, print deep links |
| `opera atk` | working | Return from AFK mode |
| `opera project init` | working | Add another project |
| `opera project remove <name>` | working | Remove a project |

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
| `opera <project> <branch> start` | Get attach info for a branch |
| `opera <project> <branch> remove [--force\|-y]` | Remove a branch |

**Task-level:**

| Command | Description |
|---------|-------------|
| `opera <project> <branch> task <name>` | Create a task |
| `opera <project> <branch> task ls` | List tasks |
| `opera <project> <branch> <task> remove` | Remove a task |
| `opera <project> <branch> <task> claude` | Spawn Claude on a task |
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
4. You attach with `tmux -L opera-myapp attach -t feature-x`

Removing a branch tears down the tmux session and removes the git worktree. Use `--force` or `-y` to skip the dirty-worktree check.

## License

MIT
