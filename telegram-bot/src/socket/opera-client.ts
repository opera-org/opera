import { OperaClientError, sendToOperaServer } from "./client.ts";
import type { SocketResponse } from "./types.ts";

export interface OperaClient {
	claudeSpawn(params: {
		project: string;
		branch: string;
		task: string;
	}): Promise<SocketResponse>;

	claudeStop(params: {
		project: string;
		branch: string;
		task: string;
	}): Promise<SocketResponse>;

	claudeSpawnPlan(params: {
		project: string;
		branch: string;
		task: string;
		prompt: string;
		sessionId?: string;
	}): Promise<SocketResponse>;

	claudeSpawnExecute(params: {
		project: string;
		branch: string;
		task: string;
		sessionId: string;
		prompt?: string;
	}): Promise<SocketResponse>;

	branchCreate(params: {
		project: string;
		branch: string;
	}): Promise<SocketResponse>;

	branchRemove(params: {
		project: string;
		branch: string;
		force?: boolean;
	}): Promise<SocketResponse>;

	gitDiff(params: { project: string; branch: string }): Promise<SocketResponse>;
	gitFiles(params: {
		project: string;
		branch: string;
	}): Promise<SocketResponse>;
	gitStage(params: {
		project: string;
		branch: string;
	}): Promise<SocketResponse>;
	gitCommit(params: {
		project: string;
		branch: string;
		message: string;
	}): Promise<SocketResponse>;
	gitPush(params: { project: string; branch: string }): Promise<SocketResponse>;
}

export function createOperaClient(socketPath: string): OperaClient {
	async function send(
		command: string,
		payload: Record<string, unknown>,
	): Promise<SocketResponse> {
		try {
			return await sendToOperaServer(socketPath, { command, payload });
		} catch (err) {
			if (err instanceof OperaClientError && err.code === "CONNECT_FAILED") {
				return { ok: false, error: "Opera server not running" };
			}
			throw err;
		}
	}

	return {
		claudeSpawn: (params) => send("claude:spawn", params),
		claudeStop: (params) => send("claude:stop", params),
		claudeSpawnPlan: (params) => send("claude:spawn-plan", params),
		claudeSpawnExecute: (params) => send("claude:spawn-execute", params),
		branchCreate: (params) => send("branch:create", params),
		branchRemove: (params) => send("branch:remove", params),
		gitDiff: (params) => send("git:diff", params),
		gitFiles: (params) => send("git:files", params),
		gitStage: (params) => send("git:stage", params),
		gitCommit: (params) => send("git:commit", params),
		gitPush: (params) => send("git:push", params),
	};
}
