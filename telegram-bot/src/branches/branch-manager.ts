import type { TaskManager } from "../tasks/task-manager.ts";
import type { TaskState } from "../tasks/types.ts";
import type { BranchStore } from "./branch-store.ts";
import type { BranchState } from "./types.ts";

export class BranchManager {
	constructor(
		private store: BranchStore,
		private taskManager: TaskManager,
	) {}

	createBranch(params: {
		branchName: string;
		chatId: number;
		topicId: number;
		projectId?: string;
	}): BranchState {
		const branch: BranchState = {
			id: crypto.randomUUID(),
			branchName: params.branchName,
			chatId: params.chatId,
			topicId: params.topicId,
			projectId: params.projectId,
			createdAt: Date.now(),
			updatedAt: Date.now(),
		};
		this.store.set(branch);
		return branch;
	}

	getBranch(id: string): BranchState | undefined {
		return this.store.get(id);
	}

	getBranchByTopicId(topicId: number): BranchState | undefined {
		return this.store.getByTopicId(topicId);
	}

	getBranchByName(name: string): BranchState | undefined {
		return this.store.getByName(name);
	}

	getBranchesByProjectId(projectId: string): BranchState[] {
		return this.store.getByProjectId(projectId);
	}

	getBranchesByChatId(chatId: number): BranchState[] {
		return this.store.getByChatId(chatId);
	}

	/**
	 * Resolve the active task for a forum topic.
	 * topicId → BranchState → activeTaskId → TaskState
	 *
	 * Falls back to taskManager.getTaskByTopicId() for legacy data
	 * (tasks created before branch refactor, with no branchId).
	 */
	getActiveTaskForTopic(topicId: number): TaskState | undefined {
		const branch = this.store.getByTopicId(topicId);
		if (branch?.activeTaskId) {
			return this.taskManager.getTask(branch.activeTaskId);
		}

		// Legacy fallback: topic has no branch → old single-task-per-topic model
		return this.taskManager.getTaskByTopicId(topicId);
	}

	/**
	 * Get all non-terminal tasks for a branch.
	 */
	getTasksForBranch(branchId: string): TaskState[] {
		return this.taskManager.getTasksByBranchId(branchId);
	}

	/**
	 * Set the active task for a branch.
	 */
	setActiveTask(branchId: string, taskId: string): void {
		const branch = this.store.get(branchId);
		if (!branch) return;
		branch.activeTaskId = taskId;
		this.store.set(branch);
	}

	/**
	 * Remove a branch and cancel all its tasks.
	 */
	async removeBranch(branchId: string): Promise<void> {
		const tasks = this.taskManager.getTasksByBranchId(branchId);
		for (const task of tasks) {
			await this.taskManager.cancel(task.id);
		}
		this.store.delete(branchId);
	}

	updateBranch(branch: BranchState): void {
		this.store.set(branch);
	}
}
