# Manual Testing — Branch Commands

## Prerequisites

Build the project:

```bash
cargo build
```

Make sure `~/.config/opera/opera.json` has a project configured, e.g.:

```json
{
  "projects": {
    "myproject": {
      "root": "~/dev/myproject",
      "defaultBranch": "main",
      "windows": ["editor", "server"],
      "envFiles": [".env", ".env.local"]
    }
  }
}
```

## Setup

Start the server:

```bash
cargo run --bin opera_server &
```

Start the project (creates tmux socket + default branch session):

```bash
cargo run --bin opera -- myproject start
```

Verify: you should see a success response with `"status": "started"`.

## Branch Commands

### Create a branch

Creates a git worktree, copies env files, and starts a tmux session:

```bash
cargo run --bin opera -- myproject branch feature-x
```

Verify:
- Response includes `worktreePath` and `attach` command
- Worktree directory exists at `<project-root>/../myproject-feature-x/`
- `tmux -L opera-myproject list-sessions` shows `feature-x`
- `.env` files were copied to the worktree (if configured)

### List branches

```bash
cargo run --bin opera -- myproject branch ls
```

Verify: shows `main` and `feature-x` with status `active`.

### Start (attach to) a branch

```bash
cargo run --bin opera -- myproject feature-x start
```

Verify: returns an attach command like `tmux -L opera-myproject attach -t feature-x`. Run that command to attach.

### Remove a branch

```bash
cargo run --bin opera -- myproject feature-x remove
```

Verify:
- Tmux session `feature-x` is gone: `tmux -L opera-myproject list-sessions`
- Worktree directory is deleted
- `branch ls` no longer shows `feature-x`

If the worktree has uncommitted changes, this will fail. Use force:

```bash
# via the socket protocol directly (CLI doesn't expose force flag yet):
# payload: { "project": "myproject", "branch": "feature-x", "force": true }
```

### Remove default branch (should error)

```bash
cargo run --bin opera -- myproject main remove
```

Verify: returns error "Cannot remove default branch".

## Teardown

Kill the tmux server and stop the opera server:

```bash
tmux -L opera-myproject kill-server
kill %1  # or fg then ctrl-c
```
