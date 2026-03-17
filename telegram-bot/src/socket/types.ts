// ── Incoming commands (opera server → bot) ──

export interface ProjectCreateCommand {
	command: "project:create";
	payload: {
		projectName: string;
		chatId?: number;
	};
}

export interface ProjectSyncCommand {
	command: "project:sync";
	payload: {
		projectName: string;
	};
}

export interface ProjectRemoveCommand {
	command: "project:remove";
	payload: {
		projectName: string;
	};
}

export interface BranchCreatedCommand {
	command: "branch:created";
	payload: {
		projectName: string;
		branchName: string;
	};
}

export interface BranchRemovedCommand {
	command: "branch:removed";
	payload: {
		projectName: string;
		branchName: string;
	};
}

export interface TaskStreamCommand {
	command: "task:stream";
	payload: {
		project: string;
		branch: string;
		task: string;
		text: string;
	};
}

export interface TaskCompletedCommand {
	command: "task:completed";
	payload: {
		project: string;
		branch: string;
		task: string;
		phase: "plan" | "execute";
		output: string;
		sessionId: string;
		error?: string;
	};
}

export type SocketCommand =
	| ProjectCreateCommand
	| ProjectSyncCommand
	| ProjectRemoveCommand
	| BranchCreatedCommand
	| BranchRemovedCommand
	| TaskStreamCommand
	| TaskCompletedCommand;

// ── Outgoing commands (bot → opera server) ──

export interface ClaudeSpawnCommand {
	command: "claude:spawn";
	payload: {
		project: string;
		branch: string;
		task: string;
	};
}

export interface ClaudeStopCommand {
	command: "claude:stop";
	payload: {
		project: string;
		branch: string;
		task: string;
	};
}

export interface BranchCreateCommand {
	command: "branch:create";
	payload: {
		project: string;
		branch: string;
	};
}

export interface BranchRemoveCommand {
	command: "branch:remove";
	payload: {
		project: string;
		branch: string;
		force?: boolean;
	};
}

export interface ClaudeSpawnPlanCommand {
	command: "claude:spawn-plan";
	payload: {
		project: string;
		branch: string;
		task: string;
		prompt: string;
		sessionId?: string;
	};
}

export interface ClaudeSpawnExecuteCommand {
	command: "claude:spawn-execute";
	payload: {
		project: string;
		branch: string;
		task: string;
		sessionId: string;
		prompt?: string;
	};
}

export interface GitDiffCommand {
	command: "git:diff";
	payload: { project: string; branch: string };
}

export interface GitFilesCommand {
	command: "git:files";
	payload: { project: string; branch: string };
}

export interface GitStageCommand {
	command: "git:stage";
	payload: { project: string; branch: string };
}

export interface GitCommitCommand {
	command: "git:commit";
	payload: { project: string; branch: string; message: string };
}

export interface GitPushCommand {
	command: "git:push";
	payload: { project: string; branch: string };
}

export type OutgoingSocketCommand =
	| ClaudeSpawnCommand
	| ClaudeStopCommand
	| ClaudeSpawnPlanCommand
	| ClaudeSpawnExecuteCommand
	| BranchCreateCommand
	| BranchRemoveCommand
	| GitDiffCommand
	| GitFilesCommand
	| GitStageCommand
	| GitCommitCommand
	| GitPushCommand;

// ── Responses (bot → opera server) ──

export interface SocketOk {
	ok: true;
	data?: Record<string, unknown>;
}

export interface SocketError {
	ok: false;
	error: string;
}

export type SocketResponse = SocketOk | SocketError;
