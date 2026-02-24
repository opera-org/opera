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

export type SocketCommand =
	| ProjectCreateCommand
	| ProjectSyncCommand
	| ProjectRemoveCommand
	| BranchCreatedCommand
	| BranchRemovedCommand;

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

export type OutgoingSocketCommand =
	| ClaudeSpawnCommand
	| ClaudeStopCommand
	| BranchCreateCommand
	| BranchRemoveCommand;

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
