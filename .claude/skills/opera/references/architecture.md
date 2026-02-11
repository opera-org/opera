# Architecture

## Process Model

Opera consists of three independent processes:

### CLI (`opera`)
- **Lifecycle**: Short-lived. Spawned per user command, exits after response.
- **Role**: Parse command → connect to Opera Server socket → send NDJSON command → print
  response → exit.
- **Binary**: `opera/src/bin/opera.rs`
- **No persistent state**. Reads `opera.json` for project name validation only.

### Opera Server (`opera-server`)
- **Lifecycle**: Long-running daemon. Started by `opera init` or manually.
- **Role**: Central orchestrator. Manages state, executes tmux/git/claude operations, bridges
  CLI requests to system operations and bot server communication.
- **Binary**: `opera/src/bin/opera-server.rs`
- **State**: `~/.local/share/opera/state.json` — persisted on every mutation.
- **Sockets**: Listens on `<socketDir>/opera-server.sock`. Connects to bot server's socket as
  a client when TG integration is needed.

### Bot Server (`telegram-bot/`)
- **Lifecycle**: Long-running daemon. Started by `opera init` or independently.
- **Role**: Telegram bot. Handles user interactions via TG, forum topic management, approval
  flows.
- **Binary**: `bun run src/index.ts`
- **State**: `./data/tasks.json`, `./data/projects.json` — JSON file persistence.
- **Socket**: Listens on configurable path (default `./data/opera.sock`).

## IPC Protocol

All inter-process communication uses **Unix domain sockets** with **NDJSON** (Newline-Delimited
JSON) protocol.

### Protocol Format

Each message is a JSON object followed by a newline (`\n`):

```
{"command":"project:list","payload":{}} \n
```

Each response is also a JSON object followed by a newline:

```
{"ok":true,"data":{"projects":[...]}} \n
```

### Request Format

```json
{
  "command": "namespace:action",
  "payload": { ... }
}
```

### Response Format

Success:
```json
{ "ok": true, "data": { ... } }
```

Error:
```json
{ "ok": false, "error": "Human-readable error message" }
```

### Connection Lifecycle

1. Client connects to Unix socket
2. Client writes JSON command + `\n`
3. Server processes command, writes JSON response + `\n`
4. Client reads response
5. Connection may be reused for multiple commands (line-buffered) or closed

### Socket Paths

| Socket | Default Path | Purpose |
|--------|-------------|---------|
| Opera Server | `~/.local/share/opera/opera-server.sock` | CLI → Server |
| Bot Server | `./data/opera.sock` (configurable) | Server → Bot |

## Opera Server Socket Commands

Commands the Opera Server accepts from CLI (and potentially other clients):

### Project Commands
| Command | Payload | Description |
|---------|---------|-------------|
| `project:init` | `{ name, rootDir, windows?, envCopyPatterns?, defaultBranch? }` | Register a new project |
| `project:remove` | `{ name }` | Remove project and all associated resources |
| `project:list` | `{}` | List all registered projects |
| `project:start` | `{ name }` | Create/attach tmux socket + sessions for project |

### Branch Commands
| Command | Payload | Description |
|---------|---------|-------------|
| `branch:create` | `{ project, name }` | Create git worktree + tmux session |
| `branch:start` | `{ project, name }` | Attach to branch's tmux session |
| `branch:remove` | `{ project, name, force? }` | Remove worktree + tmux session |
| `branch:list` | `{ project }` | List branches in project |

### Task Commands
| Command | Payload | Description |
|---------|---------|-------------|
| `task:create` | `{ project, branch, name }` | Create Claude Code window in branch session |
| `task:remove` | `{ project, branch, name }` | Kill Claude task window |
| `task:list` | `{ project, branch }` | List tasks in branch |

### Claude Commands
| Command | Payload | Description |
|---------|---------|-------------|
| `claude:spawn` | `{ project, branch, task, mode }` | Spawn Claude Code in tmux pane |
| `claude:stop` | `{ project, branch, task }` | Stop Claude Code session |

### AFK/ATK Commands
| Command | Payload | Description |
|---------|---------|-------------|
| `afk:enter` | `{ projects? }` | Enter AFK mode (optionally scoped) |
| `atk:enter` | `{}` | Exit AFK mode, restore local state |

### Config Commands
| Command | Payload | Description |
|---------|---------|-------------|
| `config:reload` | `{}` | Force config reload |

## Bot Server Socket Commands

Commands the existing bot server accepts (Opera Server acts as client):

### Existing (already implemented)
| Command | Payload | Description |
|---------|---------|-------------|
| `project:create` | `{ projectName, chatId }` | Register project in bot |
| `project:sync` | `{ projectName }` | Sync forum topics for active tasks |
| `project:remove` | `{ projectName }` | Mark project as removed |

### New (to be added)
| Command | Payload | Description |
|---------|---------|-------------|
| `branch:sync` | `{ projectName, branchName, status }` | Sync branch state to TG topic |
| `task:sync` | `{ projectName, branchName, taskName, status }` | Sync task state |
| `notify:progress` | `{ project, branch, task, message }` | Progress update from Claude hook |
| `notify:complete` | `{ project, branch, task }` | Completion notification from Claude hook |

## Error Handling

### Socket Errors
- **Invalid JSON**: Return `{ ok: false, error: "Invalid JSON: <parse error>" }`
- **Missing fields**: Return `{ ok: false, error: "Missing required field: <field>" }`
- **Unknown command**: Return `{ ok: false, error: "Unknown command: <command>" }`
- **Connection refused**: CLI prints error and exits with non-zero code

### Business Logic Errors
- **Project not found**: `{ ok: false, error: "Project 'foo' not found" }`
- **Branch already exists**: `{ ok: false, error: "Branch 'bar' already exists in project 'foo'" }`
- **Dirty worktree**: `{ ok: false, error: "Worktree has uncommitted changes. Use --force to override." }`

### CLI Error Display
The CLI formats errors for terminal output:
```
error: Project 'foo' not found
```

## Graceful Shutdown

### Opera Server
1. Receive SIGTERM/SIGINT
2. Stop accepting new connections
3. Finish processing current command
4. Persist final state to `state.json`
5. Remove socket file
6. Exit

### Bot Server (existing pattern)
1. Receive SIGTERM/SIGINT
2. Stop bot polling
3. Close socket server (removes socket file)
4. Exit
