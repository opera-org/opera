import { existsSync, mkdirSync, unlinkSync } from "node:fs";
import { createServer, type Server, type Socket } from "node:net";
import { dirname } from "node:path";
import type { Api } from "grammy";
import type { ProjectManager } from "../projects/project-manager.ts";
import type { SocketCommand, SocketResponse } from "./types.ts";

export class SocketServer {
	private server: Server | null = null;

	constructor(
		private socketPath: string,
		private projectManager: ProjectManager,
		private api: Api,
	) {}

	start(): void {
		// Ensure parent directory exists
		const parentDir = dirname(this.socketPath);
		mkdirSync(parentDir, { recursive: true });

		// Remove stale socket file from previous runs
		if (existsSync(this.socketPath)) {
			unlinkSync(this.socketPath);
		}

		this.server = createServer((conn) => this.handleConnection(conn));

		this.server.listen(this.socketPath, () => {
			console.log(`Socket server listening on ${this.socketPath}`);
		});

		this.server.on("error", (err) => {
			console.error("Socket server error:", err);
		});
	}

	stop(): void {
		this.server?.close();
		if (existsSync(this.socketPath)) {
			unlinkSync(this.socketPath);
		}
		this.server = null;
	}

	private handleConnection(conn: Socket): void {
		let buffer = "";

		conn.on("data", (chunk) => {
			buffer += chunk.toString();

			// Process complete lines (newline-delimited JSON)
			let newlineIdx = buffer.indexOf("\n");
			while (newlineIdx !== -1) {
				const line = buffer.slice(0, newlineIdx).trim();
				buffer = buffer.slice(newlineIdx + 1);

				if (line.length > 0) {
					this.processMessage(line, conn);
				}

				newlineIdx = buffer.indexOf("\n");
			}
		});

		conn.on("error", (err) => {
			console.error("Socket connection error:", err);
		});
	}

	private async processMessage(raw: string, conn: Socket): Promise<void> {
		let msg: SocketCommand;
		try {
			msg = JSON.parse(raw) as SocketCommand;
		} catch {
			this.send(conn, { ok: false, error: "Invalid JSON" });
			return;
		}

		if (!msg.command || !msg.payload) {
			this.send(conn, { ok: false, error: "Missing command or payload" });
			return;
		}

		try {
			const response = await this.dispatch(msg);
			this.send(conn, response);
		} catch (err) {
			const message = err instanceof Error ? err.message : String(err);
			this.send(conn, { ok: false, error: message });
		}
	}

	private async dispatch(msg: SocketCommand): Promise<SocketResponse> {
		switch (msg.command) {
			case "project:create":
				return this.handleProjectCreate(msg.payload);
			case "project:sync":
				return this.handleProjectSync(msg.payload);
			case "project:remove":
				return this.handleProjectRemove(msg.payload);
			case "branch:created":
				return this.handleBranchCreated(msg.payload);
			case "branch:removed":
				return this.handleBranchRemoved(msg.payload);
			default:
				return {
					ok: false,
					error: `Unknown command: ${(msg as { command: string }).command}`,
				};
		}
	}

	private async handleProjectCreate(payload: {
		projectName: string;
		chatId: number;
	}): Promise<SocketResponse> {
		const existing = this.projectManager.getProjectByName(payload.projectName);
		if (existing) {
			// Idempotent: if same chatId, return success with existing data
			if (existing.chatId === payload.chatId) {
				return {
					ok: true,
					data: {
						projectId: existing.id,
						projectName: existing.projectName,
					},
				};
			}
			return {
				ok: false,
				error: `Project "${payload.projectName}" already exists with a different chatId`,
			};
		}

		const project = await this.projectManager.createProject({
			projectName: payload.projectName,
			chatId: payload.chatId,
		});

		return {
			ok: true,
			data: { projectId: project.id, projectName: project.projectName },
		};
	}

	private async handleProjectSync(payload: {
		projectName: string;
	}): Promise<SocketResponse> {
		const project = this.projectManager.getProjectByName(payload.projectName);
		if (!project) {
			return {
				ok: false,
				error: `Project "${payload.projectName}" not found`,
			};
		}

		if (!project.chatId) {
			return {
				ok: false,
				error: `Project "${payload.projectName}" has no linked group`,
			};
		}

		await this.projectManager.promptSync(project.id, this.api);
		return { ok: true };
	}

	private async handleProjectRemove(payload: {
		projectName: string;
	}): Promise<SocketResponse> {
		const project = this.projectManager.getProjectByName(payload.projectName);
		if (!project) {
			return {
				ok: false,
				error: `Project "${payload.projectName}" not found`,
			};
		}

		project.status = "removed";
		this.projectManager.updateProject(project);

		return {
			ok: true,
			data: { projectId: project.id },
		};
	}

	private async handleBranchCreated(payload: {
		projectName: string;
		branchName: string;
		chatId: number;
	}): Promise<SocketResponse> {
		try {
			await this.api.sendMessage(
				payload.chatId,
				`Branch <code>${payload.branchName}</code> created in project <b>${payload.projectName}</b>`,
				{ parse_mode: "HTML" },
			);
			return { ok: true };
		} catch (err) {
			const message = err instanceof Error ? err.message : String(err);
			return { ok: false, error: message };
		}
	}

	private async handleBranchRemoved(payload: {
		projectName: string;
		branchName: string;
		chatId: number;
	}): Promise<SocketResponse> {
		try {
			await this.api.sendMessage(
				payload.chatId,
				`Branch <code>${payload.branchName}</code> removed from project <b>${payload.projectName}</b>`,
				{ parse_mode: "HTML" },
			);
			return { ok: true };
		} catch (err) {
			const message = err instanceof Error ? err.message : String(err);
			return { ok: false, error: message };
		}
	}

	private send(conn: Socket, response: SocketResponse): void {
		conn.write(`${JSON.stringify(response)}\n`);
	}
}
