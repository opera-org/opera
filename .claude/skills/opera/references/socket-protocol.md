# Opera TG Bot — Socket Protocol

The Telegram bot server exposes a unix socket for the opera CLI/server to communicate with it. This is the primary integration point — the opera server sends commands, the bot executes them and responds.

The **bot is the source of truth for `chatId`** — the opera server never stores or passes Telegram chat IDs. The bot manages project-to-group linking via deep links and auto-detection.

## Connection

- **Transport:** Unix domain socket (not TCP)
- **Socket path:** `~/.local/share/opera/bot.sock` (configurable via `OPERA_SOCKET_PATH` env var in the bot's `.env`)
- **The bot must be running** for the socket to exist. It creates the socket file on startup and removes it on shutdown.

## Protocol

**Newline-delimited JSON (NDJSON).** Each message (request or response) is a single JSON object followed by a `\n` newline character.

The opera server connects to the socket using Node's `net.connect()` (or equivalent in any language), writes a JSON command + `\n`, and reads the response until `\n`.

### Testing with CLI tools

```bash
echo '{"command":"project:create","payload":{"projectName":"test"}}' \
  | nc -U ~/.local/share/opera/bot.sock
```

## Commands

Every command is a JSON object with `command` (string) and `payload` (object).

### `project:create`

Creates or retrieves a project. The bot is the source of truth for group linking.

**Request (without chatId — manual deep link flow):**
```json
{
  "command": "project:create",
  "payload": {
    "projectName": "my-app"
  }
}
```

**Request (with chatId — future automated flow):**
```json
{
  "command": "project:create",
  "payload": {
    "projectName": "my-app",
    "chatId": -1002345678901
  }
}
```

| Field | Type | Description |
|-------|------|-------------|
| `projectName` | string | Unique project name (used as identifier) |
| `chatId` | number? | Optional. If provided, creates an active project linked to this group directly. If omitted, creates a pending project and returns a deep link. |

**Response (pending — needs group linking):**
```json
{
  "ok": true,
  "data": {
    "projectId": "e41e58e6-...",
    "projectName": "my-app",
    "status": "pending_group",
    "deepLink": "https://t.me/mybot?startgroup=my-app&admin=can_manage_topics+can_pin_messages+can_delete_messages"
  }
}
```

**Response (active — already linked):**
```json
{
  "ok": true,
  "data": {
    "projectId": "e41e58e6-...",
    "projectName": "my-app",
    "status": "active"
  }
}
```

**Idempotent:** If project exists and is active, returns success with `status: "active"`. If pending, returns the deep link again. Only errors if a chatId conflicts with an existing project.

**What the bot does:**
- Without chatId: Creates a project with status `pending_group`. Returns a deep link URL that the user clicks to create/select a TG group. When the user clicks the link, Telegram sends `/start@bot <projectName>` in the group — the bot links the project automatically.
- With chatId: Creates an active project immediately.

---

### `project:sync`

Syncs active tasks to the Telegram group as forum topics. Only works if the project is active (has a linked group).

**Request:**
```json
{
  "command": "project:sync",
  "payload": {
    "projectName": "my-app"
  }
}
```

**Success response:**
```json
{"ok": true}
```

**Error responses:**
```json
{"ok": false, "error": "Project \"my-app\" not found"}
{"ok": false, "error": "Project \"my-app\" has no linked group"}
```

**What the bot does:** Finds all active tasks for the project, creates a forum topic in the supergroup for each one, and optionally posts their plan/execution output. If no active tasks exist, it sends a message to the group saying so.

---

### `project:remove`

Marks a project as removed.

**Request:**
```json
{
  "command": "project:remove",
  "payload": {
    "projectName": "my-app"
  }
}
```

**Success response:**
```json
{
  "ok": true,
  "data": {
    "projectId": "e41e58e6-..."
  }
}
```

**Error responses:**
```json
{"ok": false, "error": "Project \"my-app\" not found"}
```

**What the bot does:** Sets the project's status to `removed` in the store. Does not delete the Telegram group or its topics.

---

### `branch:created`

Notifies the bot that a new branch (git worktree + tmux session) was created. The bot creates a forum topic and BranchState for the branch.

**Request:**
```json
{
  "command": "branch:created",
  "payload": {
    "projectName": "my-app",
    "branchName": "auth-refactor"
  }
}
```

| Field | Type | Description |
|-------|------|-------------|
| `projectName` | string | Project name (bot looks up chatId) |
| `branchName` | string | Branch that was created |

**Success response:**
```json
{"ok": true}
```

**Error response (project not found):**
```json
{"ok": false, "error": "Project \"my-app\" not found"}
```

**What the bot does:**
- **Project linked (has chatId):** Creates a forum topic named after the branch, creates a BranchState linked to the topic, and posts "Send a message here to start planning, or use /task to create a task." No task is created yet — the user types a message or uses `/task` in the topic. Idempotent — skips if a branch with the same name already exists.
- **Project not linked (no chatId):** Stores the branch name in `project.pendingBranches`. When the project gets linked to a group, all pending branches are synced as forum topics automatically.

---

### `branch:removed`

Notifies the bot that a branch was removed. The bot cancels all associated tasks, removes the BranchState, and closes the forum topic.

**Request:**
```json
{
  "command": "branch:removed",
  "payload": {
    "projectName": "my-app",
    "branchName": "auth-refactor"
  }
}
```

| Field | Type | Description |
|-------|------|-------------|
| `projectName` | string | Project name (bot looks up chatId) |
| `branchName` | string | Branch that was removed |

**Success response:**
```json
{"ok": true}
```

**What the bot does:**
- **Project linked (has chatId):** Finds the BranchState matching the branch name, cancels all tasks in the branch, removes the BranchState, deletes the forum topic, and posts a notification in the General topic.
- **Project not linked (no chatId):** Removes the branch name from `project.pendingBranches`.

## Response format

Every response is one of:

```ts
// Success
{ ok: true, data?: Record<string, unknown> }

// Error
{ ok: false, error: string }
```

Always check `ok` first. The `data` field is only present on success responses that return data.

## Error handling

The bot handles these error cases:
- **Invalid JSON** — responds with `{"ok": false, "error": "Invalid JSON"}`
- **Missing command/payload** — responds with `{"ok": false, "error": "Missing command or payload"}`
- **Unknown command** — responds with `{"ok": false, "error": "Unknown command: foo:bar"}`
- **Business logic errors** — project not found, no linked group, chatId conflicts, etc.
- **Unexpected exceptions** — caught and returned as `{"ok": false, "error": "<exception message>"}`

## Expected integration flow

### Manual group setup (current)

1. User runs `opera afk` — opera server enters AFK mode
2. For each project without a linked TG group, opera server sends `project:create { projectName }` to the bot
3. Bot creates pending project, returns deep link
4. CLI prints the deep link(s) for the user
5. User clicks deep link → selects/creates a TG group → Telegram adds the bot
6. Bot receives `/start@bot <projectName>` → links the project to that group
7. Project is now active — users can use `/branch` in the group
8. On subsequent `opera afk`, `project:create` returns `status: "active"` (idempotent)

### Automated group setup (future)

1. User runs `opera init` with Telegram authorization
2. Opera server creates the TG supergroup via tdlib, enables forum topics, adds the bot
3. Opera server sends `project:create { projectName, chatId }` — bot creates active project directly
4. No deep link needed

### Branch lifecycle (CLI → TG)

1. `opera <project> branch <name>` → opera server creates worktree + tmux
2. Opera server sends `branch:created { projectName, branchName }` → bot creates forum topic + BranchState (or stores in `pendingBranches` if project not linked)
3. When project gets linked (deep link flow), all `pendingBranches` are synced as topics automatically
4. `opera <project> <branch> remove` → opera server cleans up
5. Opera server sends `branch:removed { projectName, branchName }` → bot cancels all tasks, removes BranchState, deletes topic (or removes from `pendingBranches`)

### Branch lifecycle (TG → CLI, future)

Not yet implemented. The `/branch` command in TG will send `branch:create` to the opera server (via reverse socket) to create a worktree + tmux session. `/cancel` on the last task + delete topic will send `branch:remove`. The `OperaClient` with `branchCreate`/`branchRemove` methods already exists — just needs to be wired into the `/branch` command.

### Pipeline integration for CLI-created branches

When a branch topic is created, the bot posts "Send a message here to start planning, or use /task to create a task." The user types their prompt in the topic, and the topic-router auto-creates a task with the message as prompt and starts planning. Users can also create named tasks via `/task <name> <prompt>`.

Currently uses the stub pipeline. When the real pipeline is implemented (Claude Code CLI in tmux), the same flow applies — the branch/worktree already exists, so it skips creation and goes straight to planning.

### Iterative re-planning

Branch topics behave like a continuous conversation. Users can type a freeform message at any point in the active task's lifecycle to start a new planning cycle:

- **No active task** — message auto-creates a task with the message as prompt, planning starts
- **Created** — message becomes the initial prompt, planning starts
- **Planning / Approved / Executing** — bot replies "Pipeline is working" (message ignored)
- **Plan ready / Awaiting changes / Executed / Committed / Pushed / Cancelled / Failed** — message is treated as feedback, triggers a new planning cycle via `replan()`

For terminal states (`pushed`, `cancelled`, `failed`), this effectively reopens the task. The original prompt is preserved — the new message is additional feedback passed alongside it.

## Important notes

- The socket only exists while the bot is running. If the bot isn't running, `connect()` will fail with ENOENT. The opera server handles this gracefully (logs and continues).
- The bot detects being added to groups via Telegram's `my_chat_member` update as a **fallback**. The primary linking mechanism is the `/start@bot <projectName>` deep link handler.
- The supergroup **must have forum topics enabled** for `/branch` to work. The deep link requests `can_manage_topics` admin permission.
- One socket connection can send multiple commands (separated by newlines). The bot processes them sequentially per connection.
- The opera server uses `send_to_bot` (synchronous) for `project:create` to capture the deep link response. For `branch:created`, `branch:removed`, and `project:sync`, it uses `notify_bot` (fire-and-forget, logs errors).
- `project:create` and deep link flow are triggered by `opera afk`, not `opera start`. `project:start` is purely local (tmux + worktrees).
