import type { Api } from "grammy";
import { syncConfirmKeyboard } from "../bot/keyboards.ts";
import type { TaskManager } from "../tasks/task-manager.ts";
import type { ProjectStore } from "./project-store.ts";
import type { ProjectState } from "./types.ts";

export class ProjectManager {
	constructor(
		private store: ProjectStore,
		private taskManager: TaskManager,
	) {}

	// ── Project Lifecycle ──

	async createProject(params: {
		projectName: string;
		chatId: number;
	}): Promise<ProjectState> {
		const project: ProjectState = {
			id: crypto.randomUUID(),
			projectName: params.projectName,
			status: "active",
			createdBy: 0, // Set by opera server, not relevant for socket-created projects
			chatId: params.chatId,
			createdAt: Date.now(),
			updatedAt: Date.now(),
		};
		this.store.set(project);
		return project;
	}

	async createPendingProject(params: {
		projectName: string;
	}): Promise<ProjectState> {
		const project: ProjectState = {
			id: crypto.randomUUID(),
			projectName: params.projectName,
			status: "pending_group",
			createdBy: 0,
			createdAt: Date.now(),
			updatedAt: Date.now(),
		};
		this.store.set(project);
		return project;
	}

	async linkGroup(projectId: string, chatId: number): Promise<void> {
		const project = this.store.get(projectId);
		if (!project) return;
		project.chatId = chatId;
		project.status = "active";
		this.store.set(project);
	}

	async activateProject(projectId: string): Promise<void> {
		const project = this.store.get(projectId);
		if (!project) return;
		project.status = "active";
		this.store.set(project);
	}

	// ── Sync ──

	/**
	 * Check if any active tasks have existing state and prompt the user,
	 * or directly sync if there's nothing to prompt about.
	 */
	async promptSync(projectId: string, api: Api): Promise<void> {
		const project = this.store.get(projectId);
		if (!project?.chatId) return;

		const activeTasks = this.taskManager.getActiveTasksByProjectId(projectId);

		if (activeTasks.length === 0) {
			await api.sendMessage(
				project.chatId,
				"No active tasks to sync. Use /task <name> <prompt> in the General topic to create one.",
			);
			return;
		}

		const tasksWithState = activeTasks.filter(
			(t) => t.planOutput || t.executionOutput,
		);

		if (tasksWithState.length > 0) {
			await api.sendMessage(
				project.chatId,
				`${tasksWithState.length} task(s) have existing state. Sync their plans/output to their topics?`,
				{ reply_markup: syncConfirmKeyboard(projectId) },
			);
		} else {
			await this.syncProjectTopics(projectId, api, false);
		}
	}

	/**
	 * Create forum topics for active tasks and optionally post their state.
	 */
	async syncProjectTopics(
		projectId: string,
		api: Api,
		syncExisting: boolean,
	): Promise<void> {
		const project = this.store.get(projectId);
		if (!project?.chatId) return;

		const chatId = project.chatId;
		const activeTasks = this.taskManager.getActiveTasksByProjectId(projectId);

		for (const task of activeTasks) {
			try {
				const topic = await api.createForumTopic(chatId, task.taskName);
				task.chatId = chatId;
				task.topicId = topic.message_thread_id;
				this.taskManager.updateTask(task);

				await api.sendMessage(
					chatId,
					`Task *${task.taskName}* synced — status: \`${task.status}\``,
					{
						message_thread_id: topic.message_thread_id,
						parse_mode: "Markdown",
					},
				);

				if (syncExisting) {
					if (task.planOutput) {
						await api.sendMessage(chatId, task.planOutput, {
							message_thread_id: topic.message_thread_id,
							parse_mode: "Markdown",
						});
					}
					if (task.executionOutput) {
						await api.sendMessage(chatId, task.executionOutput, {
							message_thread_id: topic.message_thread_id,
							parse_mode: "Markdown",
						});
					}
				}
			} catch (err) {
				console.error(
					`Failed to sync task "${task.taskName}" to project "${project.projectName}":`,
					err,
				);
			}
		}

		const count = activeTasks.length;
		if (count > 0) {
			await api.sendMessage(
				chatId,
				`Synced ${count} task(s). Use /task <name> <prompt> to create new ones.`,
			);
		}
	}

	// ── Convenience Lookups ──

	getProject(id: string) {
		return this.store.get(id);
	}

	getProjectByName(name: string) {
		return this.store.getByName(name);
	}

	getRemovedProjectByName(name: string) {
		return this.store.getRemovedByName(name);
	}

	getProjectByChatId(chatId: number) {
		return this.store.getByChatId(chatId);
	}

	getPendingProjects() {
		return this.store.getPending();
	}

	getActiveProjects() {
		return this.store.getActive();
	}

	updateProject(project: ProjectState) {
		this.store.set(project);
	}
}
