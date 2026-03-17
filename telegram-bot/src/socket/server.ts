import { existsSync, mkdirSync, unlinkSync } from "node:fs";
import { createServer, type Server, type Socket } from "node:net";
import { dirname } from "node:path";
import type { Api } from "grammy";
import { approvalKeyboard, confirmStageKeyboard } from "../bot/keyboards.ts";
import { StreamingMessage, StreamingRegistry } from "../bot/streaming.ts";
import type { BranchManager } from "../branches/branch-manager.ts";
import type { ProjectManager } from "../projects/project-manager.ts";
import type { TaskManager } from "../tasks/task-manager.ts";
import type { SocketCommand, SocketResponse } from "./types.ts";

export class SocketServer {
	private server: Server | null = null;
	private streamingRegistry = new StreamingRegistry();

	constructor(
		private socketPath: string,
		private projectManager: ProjectManager,
		private taskManager: TaskManager,
		private branchManager: BranchManager,
		private api: Api,
		private botUsername: string,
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
		let processing: Promise<void> = Promise.resolve();

		conn.on("data", (chunk) => {
			buffer += chunk.toString();

			// Process complete lines (newline-delimited JSON)
			const lines: string[] = [];
			let newlineIdx = buffer.indexOf("\n");
			while (newlineIdx !== -1) {
				const line = buffer.slice(0, newlineIdx).trim();
				buffer = buffer.slice(newlineIdx + 1);
				if (line.length > 0) {
					lines.push(line);
				}
				newlineIdx = buffer.indexOf("\n");
			}

			// Chain messages sequentially to prevent interleaved responses
			for (const line of lines) {
				processing = processing.then(() => this.processMessage(line, conn));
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
			case "task:stream":
				return this.handleTaskStream(msg.payload);
			case "task:completed":
				return this.handleTaskCompleted(msg.payload);
			default:
				return {
					ok: false,
					error: `Unknown command: ${(msg as { command: string }).command}`,
				};
		}
	}

	private async handleProjectCreate(payload: {
		projectName: string;
		chatId?: number;
	}): Promise<SocketResponse> {
		const existing = this.projectManager.getProjectByName(payload.projectName);

		if (existing) {
			// Already active with a linked group — return success
			if (existing.status === "active" && existing.chatId) {
				return {
					ok: true,
					data: {
						projectId: existing.id,
						projectName: existing.projectName,
						status: "active",
					},
				};
			}

			// Still pending — return the deep link again
			if (existing.status === "pending_group") {
				return {
					ok: true,
					data: {
						projectId: existing.id,
						projectName: existing.projectName,
						status: "pending_group",
						deepLink: this.buildDeepLink(existing.projectName),
					},
				};
			}

			// chatId provided and matches existing
			if (payload.chatId && existing.chatId === payload.chatId) {
				return {
					ok: true,
					data: {
						projectId: existing.id,
						projectName: existing.projectName,
						status: existing.status,
					},
				};
			}

			// chatId provided but conflicts
			if (
				payload.chatId &&
				existing.chatId &&
				existing.chatId !== payload.chatId
			) {
				return {
					ok: false,
					error: `Project "${payload.projectName}" already exists with a different chatId`,
				};
			}
		}

		// Check for a previously removed project with the same name — reuse it
		const removed = this.projectManager.getRemovedProjectByName(
			payload.projectName,
		);
		if (removed) {
			if (payload.chatId) {
				removed.status = "active";
				removed.chatId = payload.chatId;
			} else {
				removed.status = "pending_group";
				removed.chatId = undefined;
			}
			removed.updatedAt = Date.now();
			this.projectManager.updateProject(removed);
			return {
				ok: true,
				data: {
					projectId: removed.id,
					projectName: removed.projectName,
					status: removed.status,
					...(removed.status === "pending_group"
						? { deepLink: this.buildDeepLink(removed.projectName) }
						: {}),
				},
			};
		}

		// With chatId: create active project directly (future automated path)
		if (payload.chatId) {
			const project = await this.projectManager.createProject({
				projectName: payload.projectName,
				chatId: payload.chatId,
			});
			return {
				ok: true,
				data: {
					projectId: project.id,
					projectName: project.projectName,
					status: "active",
				},
			};
		}

		// Without chatId: create pending project + return deep link
		const project = await this.projectManager.createPendingProject({
			projectName: payload.projectName,
		});
		return {
			ok: true,
			data: {
				projectId: project.id,
				projectName: project.projectName,
				status: "pending_group",
				deepLink: this.buildDeepLink(payload.projectName),
			},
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
	}): Promise<SocketResponse> {
		const project = this.projectManager.getProjectByName(payload.projectName);
		if (!project) {
			return {
				ok: false,
				error: `Project "${payload.projectName}" not found`,
			};
		}

		// Project linked — create forum topic + branch immediately
		if (project.chatId) {
			// Skip if a branch with this name already exists
			const existing = this.branchManager.getBranchByName(payload.branchName);
			if (existing && existing.chatId === project.chatId) {
				return { ok: true };
			}

			try {
				const topic = await this.api.createForumTopic(
					project.chatId,
					payload.branchName,
				);
				this.branchManager.createBranch({
					branchName: payload.branchName,
					chatId: project.chatId,
					topicId: topic.message_thread_id,
					projectId: project.id,
				});
				await this.api.sendMessage(
					project.chatId,
					`Branch <b>${payload.branchName}</b> synced. Send a message here to start planning, or use /task to create a task.`,
					{
						message_thread_id: topic.message_thread_id,
						parse_mode: "HTML",
					},
				);
				return { ok: true };
			} catch (err) {
				const message = err instanceof Error ? err.message : String(err);
				return { ok: false, error: message };
			}
		}

		// Project not linked — store branch for later sync
		const branches = project.pendingBranches ?? [];
		if (!branches.includes(payload.branchName)) {
			branches.push(payload.branchName);
			project.pendingBranches = branches;
			this.projectManager.updateProject(project);
		}
		return { ok: true };
	}

	private async handleBranchRemoved(payload: {
		projectName: string;
		branchName: string;
	}): Promise<SocketResponse> {
		const project = this.projectManager.getProjectByName(payload.projectName);
		if (!project) {
			return {
				ok: false,
				error: `Project "${payload.projectName}" not found`,
			};
		}

		// Project linked — cancel all tasks, remove branch, close forum topic
		if (project.chatId) {
			const branch = this.branchManager.getBranchByName(payload.branchName);

			if (branch) {
				// removeBranch cancels all tasks
				await this.branchManager.removeBranch(branch.id);

				try {
					await this.api.deleteForumTopic(project.chatId, branch.topicId);
				} catch {
					// Topic may already be deleted — ignore
				}
			} else {
				// Legacy fallback: look for task by name
				const task = this.taskManager.getActiveTaskByNameAndProject(
					payload.branchName,
					project.id,
				);
				if (task) {
					await this.taskManager.cancel(task.id);
					if (task.topicId) {
						try {
							await this.api.deleteForumTopic(project.chatId, task.topicId);
						} catch {
							// Topic may already be deleted — ignore
						}
					}
				}
			}

			try {
				await this.api.sendMessage(
					project.chatId,
					`Branch <code>${payload.branchName}</code> removed from project <b>${payload.projectName}</b>`,
					{ parse_mode: "HTML" },
				);
			} catch {
				// Best-effort notification
			}

			return { ok: true };
		}

		// Project not linked — remove from pendingBranches
		const branches = project.pendingBranches ?? [];
		const idx = branches.indexOf(payload.branchName);
		if (idx !== -1) {
			branches.splice(idx, 1);
			project.pendingBranches = branches.length > 0 ? branches : undefined;
			this.projectManager.updateProject(project);
		}

		return { ok: true };
	}

	/**
	 * Resolve a task by project name + branch name + task name.
	 * Looks through branches in the project's chat to find matching task.
	 */
	private resolveTaskByNames(
		projectName: string,
		branchName: string,
		taskName: string,
	) {
		const project = this.projectManager.getProjectByName(projectName);
		if (!project?.chatId) return undefined;

		const branch = this.branchManager.getBranchByName(branchName);
		if (!branch || branch.chatId !== project.chatId) return undefined;

		// Find task in branch by name
		const tasks = this.taskManager.getTasksByBranchId(branch.id);
		return tasks.find((t) => t.taskName === taskName);
	}

	private async handleTaskStream(payload: {
		project: string;
		branch: string;
		task: string;
		text: string;
	}): Promise<SocketResponse> {
		const task = this.resolveTaskByNames(
			payload.project,
			payload.branch,
			payload.task,
		);
		if (!task) {
			return { ok: false, error: "Task not found" };
		}

		// Get or create streaming session for this task
		let streaming = this.streamingRegistry.get(task.id);
		if (!streaming) {
			streaming = new StreamingMessage(this.api, task.chatId, task.topicId);
			this.streamingRegistry.set(task.id, streaming);
		}

		await streaming.update(payload.text);
		return { ok: true };
	}

	private async handleTaskCompleted(payload: {
		project: string;
		branch: string;
		task: string;
		phase: string;
		output: string;
		sessionId: string;
		error?: string;
	}): Promise<SocketResponse> {
		const task = this.resolveTaskByNames(
			payload.project,
			payload.branch,
			payload.task,
		);
		if (!task) {
			return { ok: false, error: "Task not found" };
		}

		const streaming = this.streamingRegistry.get(task.id);
		this.streamingRegistry.delete(task.id);

		if (payload.error) {
			// Pipeline failed
			task.status = "failed";
			task.error = payload.error;
			task.updatedAt = Date.now();
			this.taskManager.updateTask(task);

			const errorText = `Pipeline failed: ${payload.error}`;
			if (streaming) {
				await streaming.finalize(errorText);
			} else {
				await this.api
					.sendMessage(task.chatId, errorText, {
						message_thread_id: task.topicId,
					})
					.catch(() => {});
			}

			return { ok: true };
		}

		if (payload.phase === "plan") {
			task.planOutput = payload.output;
			task.plannerSessionId = payload.sessionId;
			task.status = "plan_ready";
			task.updatedAt = Date.now();
			this.taskManager.updateTask(task);

			if (streaming) {
				await streaming.finalize(payload.output, approvalKeyboard(task.id));
			} else {
				await this.api
					.sendMessage(task.chatId, payload.output, {
						message_thread_id: task.topicId,
						parse_mode: "Markdown",
						reply_markup: approvalKeyboard(task.id),
					})
					.catch(() => {});
			}
		} else if (payload.phase === "execute") {
			task.executionOutput = payload.output;
			task.executorSessionId = payload.sessionId;
			task.status = "executed";
			task.updatedAt = Date.now();
			this.taskManager.updateTask(task);

			if (streaming) {
				await streaming.finalize(payload.output);
			} else {
				await this.api
					.sendMessage(task.chatId, payload.output, {
						message_thread_id: task.topicId,
						parse_mode: "Markdown",
					})
					.catch(() => {});
			}

			// Notify user about interactive mode
			await this.api
				.sendMessage(
					task.chatId,
					"Send a message to continue (executes directly), or use /plan <msg> to re-enter plan mode.",
					{ message_thread_id: task.topicId },
				)
				.catch(() => {});

			// Auto-prompt stage
			await this.api
				.sendMessage(task.chatId, "Stage all changed files?", {
					message_thread_id: task.topicId,
					reply_markup: confirmStageKeyboard(task.id),
				})
				.catch(() => {});
		}

		return { ok: true };
	}

	private buildDeepLink(projectName: string): string {
		return `https://t.me/${this.botUsername}?startgroup=${encodeURIComponent(projectName)}&admin=can_manage_topics+can_pin_messages+can_delete_messages`;
	}

	private send(conn: Socket, response: SocketResponse): void {
		conn.write(`${JSON.stringify(response)}\n`);
	}
}
