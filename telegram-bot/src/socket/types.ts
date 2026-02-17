// ── Incoming commands (opera server → bot) ──

export interface ProjectCreateCommand {
	command: "project:create";
	payload: {
		projectName: string;
		chatId: number;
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
		chatId: number;
	};
}

export interface BranchRemovedCommand {
	command: "branch:removed";
	payload: {
		projectName: string;
		branchName: string;
		chatId: number;
	};
}

export type SocketCommand =
	| ProjectCreateCommand
	| ProjectSyncCommand
	| ProjectRemoveCommand
	| BranchCreatedCommand
	| BranchRemovedCommand;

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
