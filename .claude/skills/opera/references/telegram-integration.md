# Telegram Integration

The existing Telegram bot (`telegram-bot/`) is a fully functional TS/Bun application. Opera
Server integrates with it gradually — connecting via the bot's existing Unix socket protocol.

## Current Bot Architecture

The bot is a standalone process:

```
Bot Server (bun run src/index.ts)
├── grammy Bot (TG API polling)
│   ├── Commands: /task, /status, /plan, /output, /gdiff, /files, /stage, /commit, /push, /cancel, /help
│   ├── Middleware: error-handler, auth, topic-router
│   ├── Listeners: chat-member (auto-link on bot join)
│   └── Callback queries: approve/reject/stage/commit/push keyboards
├── Socket Server (Unix socket, NDJSON)
│   └── Commands: project:create, project:sync, project:remove, branch:created, branch:removed
├── Managers
│   ├── TaskManager (state machine: created → planning → ... → pushed/cancelled)
│   └── ProjectManager (pending_group → active → removed)
└── Stores (JSON file persistence)
    ├── TaskStore → ./data/tasks.json
    └── ProjectStore → ./data/projects.json
```

## Integration Strategy

The bot is the **source of truth for chatId** — the opera server never stores or passes Telegram chat IDs (except via the future automated path). The opera server connects to the bot's Unix socket as a client.

### Group Linking — Two Paths

**Path A (automated, future):** During `opera init`, user authorizes Telegram. Opera server creates groups via tdlib, enables forum topics, adds the bot, and sends `project:create { projectName, chatId }` — project becomes active immediately.

**Path B (manual, current):** `opera afk` sends `project:create { projectName }` (no chatId) for each unlinked project. Bot creates pending projects and returns deep link URLs. CLI prints the links. User clicks → selects/creates a TG group → Telegram adds the bot → bot auto-links the project via `/start` deep link payload or `my_chat_member` fallback. Note: `opera start` is purely local (tmux + worktrees) and does not interact with the bot.

### Phase 1: Basic Connection (done)
- Opera Server reads bot socket path from config
- Sends `project:create`, `project:sync`, `project:remove`, `branch:created`, `branch:removed`
- `project:create` captures deep link for manual flow; `project:sync` only fires if project is active

### Phase 2: New Socket Commands
Add new commands to the bot's socket server:

```typescript
// In telegram-bot/src/socket/server.ts, extend the switch:
case "branch:sync":
    return this.handleBranchSync(msg.payload);
case "task:sync":
    return this.handleTaskSync(msg.payload);
case "notify:progress":
    return this.handleNotifyProgress(msg.payload);
case "notify:complete":
    return this.handleNotifyComplete(msg.payload);
```

### Phase 3: Pipeline Integration
Replace `StubPipelineHandler` with a real implementation that sends commands to Opera Server:

```typescript
// telegram-bot/src/pipeline/opera.ts
class OperaPipelineHandler implements PipelineHandler {
    constructor(private operaSocketPath: string) {}

    async onTaskCreated(task: TaskState): Promise<void> {
        await this.sendToOpera("claude:spawn", {
            project: task.projectId,
            branch: task.branchName,
            task: task.taskName,
            mode: "plan"
        });
    }
    // ... etc
}
```

### Phase 4: AFK Mode Integration
Full bidirectional sync during AFK mode (see afk-atk-mode.md).

## Terminology Mapping

The Opera server maintains a mapping layer when communicating with the bot:

| Opera concept | Bot concept | Notes |
|--------------|------------|-------|
| Branch | Task | A branch in Opera maps to a "task" in the bot (forum topic) |
| Task | *(none)* | Claude Code instances don't have a direct TG concept |
| Project | Project | Same concept, same name |

When Opera sends `branch:sync { branchName: "auth-refactor" }` to the bot, the bot treats
this as syncing a task with `taskName: "auth-refactor"`.

## Bot Socket Commands — Implemented

These are implemented in `telegram-bot/src/socket/server.ts`:

### `project:create`

**Without chatId (manual deep link flow — current):**
```json
{
  "command": "project:create",
  "payload": { "projectName": "my-app" }
}
```

**With chatId (automated flow — future, via tdlib):**
```json
{
  "command": "project:create",
  "payload": { "projectName": "my-app", "chatId": -1002345678901 }
}
```

**Response (pending — needs group linking):**
```json
{ "ok": true, "data": { "projectId": "uuid", "projectName": "my-app", "status": "pending_group", "deepLink": "https://t.me/bot?startgroup=my-app&admin=..." } }
```

**Response (active — already linked):**
```json
{ "ok": true, "data": { "projectId": "uuid", "projectName": "my-app", "status": "active" } }
```

**Idempotent:** If project is active, returns success. If pending, returns deep link again. Only errors on chatId conflict.

### `project:sync`
```json
{
  "command": "project:sync",
  "payload": { "projectName": "my-app" }
}
```
Syncs all active tasks as forum topics. Response: `{ "ok": true }`

### `project:remove`
```json
{
  "command": "project:remove",
  "payload": { "projectName": "my-app" }
}
```
Response: `{ "ok": true, "data": { "projectId": "uuid" } }`

### `branch:created`
Notifies the bot that a branch was created. Bot looks up the project's chatId from its own store and sends a message to the TG group.

```json
{
  "command": "branch:created",
  "payload": { "projectName": "my-app", "branchName": "auth-refactor" }
}
```
Response: `{ "ok": true }`

### `branch:removed`
Notifies the bot that a branch was removed. Bot looks up the project's chatId from its own store.

```json
{
  "command": "branch:removed",
  "payload": { "projectName": "my-app", "branchName": "auth-refactor" }
}
```
Response: `{ "ok": true }`

## Bot Socket Commands — Planned

These will be added in future phases:

### `branch:sync`
Sync a branch's state to a TG forum topic. Creates the topic if it doesn't exist.

```json
{
  "command": "branch:sync",
  "payload": {
    "projectName": "my-app",
    "branchName": "auth-refactor",
    "status": "active",
    "prompt": "Refactor the auth system to use JWT"
  }
}
```

### `task:sync`
Sync a task's state (Claude progress) to the branch's forum topic as a message.

```json
{
  "command": "task:sync",
  "payload": {
    "projectName": "my-app",
    "branchName": "auth-refactor",
    "taskName": "fix-login",
    "status": "executing",
    "output": "Working on login form validation..."
  }
}
```

### `notify:progress`
Send a progress update to the relevant forum topic.

```json
{
  "command": "notify:progress",
  "payload": {
    "project": "my-app",
    "branch": "auth-refactor",
    "task": "fix-login",
    "message": "Completed 3/5 files"
  }
}
```

### `notify:complete`
Send a completion notification and update task status.

```json
{
  "command": "notify:complete",
  "payload": {
    "project": "my-app",
    "branch": "auth-refactor",
    "task": "fix-login"
  }
}
```

## TG Group Structure

Each project maps to a Telegram **supergroup** with **forum topics** enabled:

```
Supergroup: my-app (chatId: -1002345678901)
├── General (default topic) — project-level commands (/task, /status)
├── Topic: auth-refactor — branch-level commands (/plan, /approve, /commit, etc.)
├── Topic: fix-payments — another branch
└── Topic: ui-redesign — another branch
```

## What Stays the Same

- Bot's own `.env` config
- grammy bot framework
- All existing commands and middleware
- TaskStore / ProjectStore / TaskManager / ProjectManager
- Callback query handling (approval flow)
- Forum topic creation/management

## What Changes Incrementally

- Socket server gets new command handlers
- StubPipelineHandler replaced with OperaPipelineHandler
- Task creation can be triggered from either TG (`/task`) or Opera CLI
- Bot receives status updates from Opera Server during Claude execution
