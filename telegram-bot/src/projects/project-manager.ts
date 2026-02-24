import type { Api } from "grammy";
import { syncConfirmKeyboard } from "../bot/keyboards.ts";
import type { BranchManager } from "../branches/branch-manager.ts";
import type { TaskManager } from "../tasks/task-manager.ts";
import type { ProjectStore } from "./project-store.ts";
import type { ProjectState } from "./types.ts";

export class ProjectManager {
	private branchManager: BranchManager | null = null;

	constructor(
		private store: ProjectStore,
		private taskManager: TaskManager,
	) {}

	setBranchManager(branchManager: BranchManager): void {
		this.branchManager = branchManager;
	}

	// ── Project Lifecycle ──

	async createProject(params: {
		projectName: string;
		chatId: number;
	}): Promise<ProjectState> {
		const project: ProjectState = {
			id: crypto.randomUUID(),
			projectName: params.projectName,
			status: "active",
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
		const hasPendingBranches = (project.pendingBranches ?? []).length > 0;

		if (activeTasks.length === 0 && !hasPendingBranches) {
			await api.sendMessage(
				project.chatId,
				"No active tasks to sync. Use /branch <name> <prompt> in the General topic to create one.",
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

		// Create topics for any branches that were queued before the project was linked
		const pendingBranches = project.pendingBranches ?? [];
		for (const branchName of pendingBranches) {
			// Skip if a branch with this name already exists
			if (this.branchManager) {
				const existing = this.branchManager.getBranchByName(branchName);
				if (existing && existing.chatId === chatId) continue;
			}

			try {
				const topic = await api.createForumTopic(chatId, branchName);

				if (this.branchManager) {
					this.branchManager.createBranch({
						branchName,
						chatId,
						topicId: topic.message_thread_id,
						projectId,
					});
				}

				await api.sendMessage(
					chatId,
					`Branch <b>${branchName}</b> synced. Send a message here to start planning, or use /task to create a task.`,
					{
						message_thread_id: topic.message_thread_id,
						parse_mode: "HTML",
					},
				);
			} catch (err) {
				console.error(
					`Failed to sync pending branch "${branchName}" for project "${project.projectName}":`,
					err,
				);
			}
		}

		// Clear pending branches after sync
		if (pendingBranches.length > 0) {
			project.pendingBranches = undefined;
			this.store.set(project);
		}

		const totalSynced = activeTasks.length + pendingBranches.length;
		if (totalSynced > 0) {
			await api.sendMessage(
				chatId,
				`Synced ${totalSynced} item(s). Use /branch <name> <prompt> to create new branches.`,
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
