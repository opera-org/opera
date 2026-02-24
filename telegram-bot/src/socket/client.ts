import { connect } from "node:net";
import type { SocketResponse } from "./types.ts";

export type OperaClientErrorCode =
	| "CONNECT_FAILED"
	| "TIMEOUT"
	| "PARSE_FAILED"
	| "READ_FAILED";

export class OperaClientError extends Error {
	constructor(
		message: string,
		public readonly code: OperaClientErrorCode,
	) {
		super(message);
		this.name = "OperaClientError";
	}
}

const DEFAULT_TIMEOUT_MS = 10_000;

export function sendToOperaServer(
	socketPath: string,
	message: { command: string; payload: Record<string, unknown> },
	timeoutMs = DEFAULT_TIMEOUT_MS,
): Promise<SocketResponse> {
	return new Promise((resolve, reject) => {
		let buffer = "";
		let settled = false;

		const timer = setTimeout(() => {
			if (!settled) {
				settled = true;
				socket.destroy();
				reject(new OperaClientError("Request timed out", "TIMEOUT"));
			}
		}, timeoutMs);

		const socket = connect(socketPath);

		socket.on("connect", () => {
			socket.write(`${JSON.stringify(message)}\n`);
		});

		socket.on("data", (chunk) => {
			buffer += chunk.toString();
			const newlineIdx = buffer.indexOf("\n");
			if (newlineIdx !== -1) {
				const line = buffer.slice(0, newlineIdx).trim();
				settled = true;
				clearTimeout(timer);
				socket.destroy();

				try {
					resolve(JSON.parse(line) as SocketResponse);
				} catch {
					reject(
						new OperaClientError(
							"Failed to parse server response",
							"PARSE_FAILED",
						),
					);
				}
			}
		});

		socket.on("error", (err) => {
			if (!settled) {
				settled = true;
				clearTimeout(timer);
				reject(
					new OperaClientError(
						`Connection failed: ${err.message}`,
						"CONNECT_FAILED",
					),
				);
			}
		});

		socket.on("close", () => {
			if (!settled) {
				settled = true;
				clearTimeout(timer);
				reject(
					new OperaClientError(
						"Connection closed before response",
						"READ_FAILED",
					),
				);
			}
		});
	});
}
