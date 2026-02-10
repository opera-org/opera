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

export type SocketCommand =
	| ProjectCreateCommand
	| ProjectSyncCommand
	| ProjectRemoveCommand;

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
