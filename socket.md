# Opera TG Bot — Socket Protocol

The Telegram bot server exposes a unix socket for the opera CLI/server to communicate with it. This is the primary integration point — the opera server sends commands, the bot executes them and responds.

## Connection

- **Transport:** Unix domain socket (not TCP)
- **Socket path:** `~/.local/share/opera/bot.sock` (configurable via `OPERA_SOCKET_PATH` env var in the bot's `.env`)
- **The bot must be running** for the socket to exist. It creates the socket file on startup and removes it on shutdown.

## Protocol

**Newline-delimited JSON (NDJSON).** Each message (request or response) is a single JSON object followed by a `\n` newline character.

The opera server connects to the socket using Node's `net.connect()` (or equivalent in any language), writes a JSON command + `\n`, and reads the response until `\n`.

### Client implementation pattern (Node.js/Bun)

```ts
import { connect } from "node:net";

function sendCommand(socketPath: string, command: object): Promise<object> {
  return new Promise((resolve, reject) => {
    const conn = connect(socketPath);
    let buffer = "";

    conn.on("connect", () => {
      conn.write(JSON.stringify(command) + "\n");
    });

    conn.on("data", (chunk) => {
      buffer += chunk.toString();
      const idx = buffer.indexOf("\n");
      if (idx !== -1) {
        const response = JSON.parse(buffer.slice(0, idx));
        conn.end();
        resolve(response);
      }
    });

    conn.on("error", reject);
  });
}

// Usage:
const result = await sendCommand("~/.local/share/opera/bot.sock", {
  command: "project:create",
  payload: { projectName: "my-app", chatId: -1002345678901 },
});
// result: { ok: true, data: { projectId: "uuid", projectName: "my-app" } }
```

### Testing with CLI tools

```bash
echo '{"command":"project:create","payload":{"projectName":"test","chatId":-100123}}' \
  | nc -U ~/.local/share/opera/bot.sock
```

## Commands

Every command is a JSON object with `command` (string) and `payload` (object).

### `project:create`

Creates a new project linked to a Telegram supergroup. Call this after the opera server has created the group via GramJS and added the bot to it.

**Request:**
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
| `chatId` | number | Telegram chat ID of the supergroup. Negative number, typically starts with `-100`. Get this from the GramJS response when creating the group. |

**Success response:**
```json
{
  "ok": true,
  "data": {
    "projectId": "e41e58e6-1901-4ae1-befb-0d95817fa10d",
    "projectName": "my-app"
  }
}
```

**Error responses:**
```json
{"ok": false, "error": "Project \"my-app\" already exists with a different chatId"}
```

**Idempotent:** If the project already exists with the same `chatId`, returns success with the existing project data. Only errors if the `chatId` conflicts.

**What the bot does:** Creates a ProjectState with status `active`, persists it to `./telegram-bot/data/projects.json`. The group is now linked — users can run `/task <name> <prompt>` in the group to create tasks (forum topics).

---

### `project:sync`

Syncs active tasks to the Telegram group as forum topics. Useful after reconnecting or if tasks were created while the group wasn't set up.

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
    "projectId": "e41e58e6-1901-4ae1-befb-0d95817fa10d"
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

Notifies the bot that a new branch (git worktree + tmux session) was created. The bot sends a notification message to the project's Telegram group.

**Request:**
```json
{
  "command": "branch:created",
  "payload": {
    "projectName": "my-app",
    "branchName": "auth-refactor",
    "chatId": -1002345678901
  }
}
```

| Field | Type | Description |
|-------|------|-------------|
| `projectName` | string | Project name |
| `branchName` | string | Branch that was created |
| `chatId` | number | Telegram chat ID of the project's supergroup |

**Success response:**
```json
{"ok": true}
```

**What the bot does:** Sends a message to the project's Telegram group (General topic) announcing the new branch.

---

### `branch:removed`

Notifies the bot that a branch was removed. The bot sends a notification message to the project's Telegram group.

**Request:**
```json
{
  "command": "branch:removed",
  "payload": {
    "projectName": "my-app",
    "branchName": "auth-refactor",
    "chatId": -1002345678901
  }
}
```

| Field | Type | Description |
|-------|------|-------------|
| `projectName` | string | Project name |
| `branchName` | string | Branch that was removed |
| `chatId` | number | Telegram chat ID of the project's supergroup |

**Success response:**
```json
{"ok": true}
```

**What the bot does:** Sends a message to the project's Telegram group (General topic) announcing the branch removal.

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
- **Business logic errors** — duplicate project names, not found, no linked group, etc.
- **Unexpected exceptions** — caught and returned as `{"ok": false, "error": "<exception message>"}`

## Expected integration flow

1. User adds project to `opera.json` with a `chatId` (Telegram supergroup linked to the project)
2. User runs `opera <project> start` — opera server starts tmux sessions
3. Opera server sends `project:create` + `project:sync` to the bot socket (idempotent — safe to call on every start)
4. Bot links the project — users can now use `/task` in the group
5. User runs `opera <project> branch <name>` — opera server creates worktree + tmux session
6. Opera server sends `branch:created` to the bot — bot posts notification in the TG group
7. User runs `opera <project> <branch> remove` — opera server cleans up
8. Opera server sends `branch:removed` to the bot — bot posts notification in the TG group

## Important notes

- The socket only exists while the bot is running. If the bot isn't running, `connect()` will fail with ENOENT. The opera server should handle this gracefully (retry or inform the user).
- The bot also detects being added to groups via Telegram's `my_chat_member` update. If there are pending projects (created via socket without a chatId, or with a chatId that doesn't match), the bot will try to auto-link. But the primary flow is `project:create` with a known chatId.
- The supergroup **must have forum topics enabled** for `/task` to work (it creates forum topics). The opera server should enable this when creating the group.
- One socket connection can send multiple commands (separated by newlines). The bot processes them sequentially per connection.
