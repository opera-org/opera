# Existing Codebase

Summary of the current `telegram-bot/` TypeScript/Bun codebase — patterns, conventions,
and key files.

## File Structure

```
telegram-bot/
├── .env.example                    # Environment template
├── biome.json                      # Formatter/linter config
├── package.json                    # Dependencies: grammy, zod
├── tsconfig.json                   # ESNext, strict, bundler resolution
├── src/
│   ├── index.ts                    # Entry point, wiring, startup
│   ├── config.ts                   # Zod schema for env vars
│   ├── bot/
│   │   ├── bot.ts                  # Bot factory, command/middleware registration
│   │   ├── formatting.ts           # Message splitting for TG length limits
│   │   ├── keyboards.ts            # Inline keyboard builders
│   │   ├── commands/
│   │   │   ├── approve.ts          # Plan approval + stage/commit/push callbacks
│   │   │   ├── cancel.ts           # Cancel task + delete topic
│   │   │   ├── commit.ts           # Git commit flow
│   │   │   ├── files.ts            # List changed files
│   │   │   ├── gdiff.ts            # Git diff output
│   │   │   ├── help.ts             # Context-aware help text
│   │   │   ├── output.ts           # Execution output
│   │   │   ├── plan.ts             # Show plan text
│   │   │   ├── push.ts             # Git push flow
│   │   │   ├── stage.ts            # Git stage flow
│   │   │   ├── status.ts           # List active tasks
│   │   │   └── task.ts             # Create forum topic + task record
│   │   ├── listeners/
│   │   │   └── chat-member.ts      # Auto-link on bot join to supergroup
│   │   └── middleware/
│   │       ├── auth.ts             # User ID whitelist (optional)
│   │       ├── error-handler.ts    # Catch-all error logging
│   │       └── topic-router.ts     # Captures feedback in "awaiting_changes"
│   ├── socket/
│   │   ├── server.ts               # Unix socket NDJSON server
│   │   └── types.ts                # Socket command/response type contracts
│   ├── projects/
│   │   ├── project-manager.ts      # Business logic
│   │   ├── project-store.ts        # JSON file persistence
│   │   └── types.ts                # ProjectState, ProjectStatus
│   ├── tasks/
│   │   ├── task-manager.ts         # State machine + business logic
│   │   ├── task-store.ts           # JSON file persistence
│   │   └── types.ts                # TaskState, TaskStatus, PipelineHandler
│   └── pipeline/
│       ├── types.ts                # Re-exported PipelineHandler interface
│       └── stub.ts                 # Mock pipeline with simulated delays
```

## Key Patterns

### Manager + Store Separation

Every domain entity follows this pattern:

- **Store**: Persistence layer. `Map<string, Entity>` in memory, backed by JSON file on disk.
  Methods: `get`, `set`, `delete`, `getAll`, various query methods.
  Calls `persist()` on every mutation.
- **Manager**: Business logic layer. Wraps a Store. Enforces state machine transitions,
  coordinates with other systems (pipeline, bot API).

### Socket Server Pattern

`SocketServer` class in `socket/server.ts`:
- Constructor: `(socketPath, projectManager, api)`
- `start()`: Creates `net.createServer()`, removes stale socket file, listens
- Connection handler: line-buffered, splits on `\n`, parses JSON, dispatches
- Dispatch: `switch (msg.command)` → `this.handle*()` methods
- Response: `{ ok: true, data? }` or `{ ok: false, error }`

### Bot Command Registration

Each command is a standalone function:

```typescript
export function registerXxxCommand(bot: Bot, taskManager: TaskManager): void {
    bot.command("xxx", async (ctx) => { ... });
}
```

Registered in `bot.ts` in a specific order (error handler → auth → commands → callbacks → listeners → topic router).

### Callback Query Pattern

Inline keyboards use callback data format `<action>:<entityId>`:

```typescript
bot.callbackQuery(/^approve:(.+)$/, async (ctx) => {
    const taskId = ctx.match[1] as string;
    // handle
});
```

## Code Style

- **Runtime**: Bun
- **Module system**: ESM (`import`/`export`)
- **File extensions**: Always `.ts` in imports (e.g., `import { foo } from "./bar.ts"`)
- **Indentation**: Tabs (biome.json)
- **Formatter/Linter**: Biome (recommended rules)
- **Naming**:
  - Variables/functions: `camelCase`
  - Classes: `PascalCase`
  - Constants: `UPPER_SNAKE_CASE`
  - Files: `kebab-case.ts`
- **Type imports**: `import type { Foo } from "./types.ts"`
- **Error handling**: Try-catch in socket/middleware; null checks in managers (no throwing)
- **Comments**: Section headers use `// ── Section Name ──`

## State Types

### TaskStatus (12 states)

```
created → planning → plan_ready → { approved | awaiting_changes }
approved → executing → executed → committed → pushed
awaiting_changes → planning (feedback cycle)
Any → cancelled | failed
```

Terminal states: `pushed`, `cancelled`, `failed`

### ProjectStatus (3 states)

```
pending_group → active → removed
```

### TaskState Fields

```typescript
interface TaskState {
    id: string;              // UUID
    taskName: string;        // Slug (validation: /^[a-z0-9][a-z0-9-]*[a-z0-9]$|^[a-z0-9]$/)
    prompt: string;          // User's original description
    chatId: number;          // TG supergroup ID
    topicId: number;         // TG forum topic ID
    status: TaskStatus;
    projectId?: string;
    worktreePath?: string;
    branchName?: string;
    tmuxSessionName?: string;
    plannerSessionId?: string;
    executorSessionId?: string;
    planOutput?: string;
    executionOutput?: string;
    createdAt: number;
    updatedAt: number;
    error?: string;
}
```

### PipelineHandler Interface

```typescript
interface PipelineHandler {
    onTaskCreated(task: TaskState): Promise<void>;
    onTaskApproved(task: TaskState): Promise<void>;
    onTaskChangesRequested(task: TaskState, feedback: string): Promise<void>;
    onTaskFinalized(task: TaskState, action: "commit" | "push"): Promise<void>;
    onTaskCancelled(task: TaskState): Promise<void>;
    onStage(task: TaskState): Promise<void>;
    onDiff(task: TaskState): Promise<void>;
    onFiles(task: TaskState): Promise<void>;
}
```

## Dependencies

```json
{
    "dependencies": {
        "grammy": "^1.39.3",
        "zod": "^4.3.6"
    },
    "devDependencies": {
        "@biomejs/biome": "^2.3.14",
        "@types/bun": "latest"
    }
}
```

## Config (Zod from env)

```typescript
const configSchema = z.object({
    TG_BOT_TOKEN: z.string(),
    TG_ALLOWED_USERS: z.string().optional()
        .transform(val => val?.split(",").map(Number) ?? []),
    LOG_LEVEL: z.enum(["debug", "info", "warn", "error"]).default("info"),
    OPERA_SOCKET_PATH: z.string().default("./data/opera.sock"),
});
```
