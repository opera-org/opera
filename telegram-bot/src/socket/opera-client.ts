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

	branchCreate(params: {
		project: string;
		branch: string;
	}): Promise<SocketResponse>;

	branchRemove(params: {
		project: string;
		branch: string;
		force?: boolean;
	}): Promise<SocketResponse>;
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
		branchCreate: (params) => send("branch:create", params),
		branchRemove: (params) => send("branch:remove", params),
	};
}
