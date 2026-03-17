import type { TaskStore } from "./task-store.ts";
import type { PipelineHandler, TaskState } from "./types.ts";

export class TaskManager {
	constructor(
		private store: TaskStore,
		private pipeline: PipelineHandler,
	) {}

	/** Swap the pipeline handler (used to switch from stub to real after construction). */
	setPipeline(pipeline: PipelineHandler): void {
		this.pipeline = pipeline;
	}

	async createTask(params: {
		taskName: string;
		prompt: string;
		chatId: number;
		topicId: number;
		projectId?: string;
		branchId?: string;
	}): Promise<TaskState> {
		const task: TaskState = {
			id: crypto.randomUUID(),
			taskName: params.taskName,
			prompt: params.prompt,
			chatId: params.chatId,
			topicId: params.topicId,
			status: "created",
			projectId: params.projectId,
			branchId: params.branchId,
			createdAt: Date.now(),
			updatedAt: Date.now(),
		};
		this.store.set(task);
		return task;
	}

	async startPlanning(taskId: string): Promise<void> {
		const task = this.store.get(taskId);
		if (!task) return;
		task.status = "planning";
		this.store.set(task);
		await this.pipeline.onTaskCreated(task);
	}

	async approve(taskId: string): Promise<void> {
		const task = this.store.get(taskId);
		if (!task || task.status !== "plan_ready") return;
		task.status = "approved";
		this.store.set(task);
		await this.pipeline.onTaskApproved(task);
	}

	async requestChanges(taskId: string): Promise<void> {
		const task = this.store.get(taskId);
		if (!task || task.status !== "plan_ready") return;
		task.status = "awaiting_changes";
		this.store.set(task);
	}

	async sendFeedback(taskId: string, feedback: string): Promise<void> {
		const task = this.store.get(taskId);
		if (!task || task.status !== "awaiting_changes") return;
		task.status = "planning";
		this.store.set(task);
		await this.pipeline.onTaskChangesRequested(task, feedback);
	}

	async continueExecution(taskId: string, prompt: string): Promise<void> {
		const task = this.store.get(taskId);
		if (!task) return;
		task.status = "executing";
		this.store.set(task);
		await this.pipeline.onContinueExecution(task, prompt);
	}

	async replan(taskId: string, feedback: string): Promise<void> {
		const task = this.store.get(taskId);
		if (!task) return;
		task.status = "planning";
		this.store.set(task);
		await this.pipeline.onTaskChangesRequested(task, feedback);
	}

	async commit(taskId: string): Promise<void> {
		const task = this.store.get(taskId);
		if (!task || task.status !== "executed") return;
		task.status = "committed";
		this.store.set(task);
		await this.pipeline.onTaskFinalized(task, "commit");
	}

	async push(taskId: string): Promise<void> {
		const task = this.store.get(taskId);
		if (!task || !["executed", "committed"].includes(task.status)) return;
		task.status = "pushed";
		this.store.set(task);
		await this.pipeline.onTaskFinalized(task, "push");
	}

	async cancel(taskId: string): Promise<void> {
		const task = this.store.get(taskId);
		if (!task) return;
		task.status = "cancelled";
		this.store.set(task);
		await this.pipeline.onTaskCancelled(task);
	}

	async stage(taskId: string): Promise<void> {
		const task = this.store.get(taskId);
		if (!task) return;
		await this.pipeline.onStage(task);
	}

	async diff(taskId: string): Promise<void> {
		const task = this.store.get(taskId);
		if (!task) return;
		await this.pipeline.onDiff(task);
	}

	async files(taskId: string): Promise<void> {
		const task = this.store.get(taskId);
		if (!task) return;
		await this.pipeline.onFiles(task);
	}

	// Convenience lookups delegated to store
	getTask(id: string) {
		return this.store.get(id);
	}

	getTaskByTopicId(topicId: number) {
		return this.store.getByTopicId(topicId);
	}

	getTaskByName(name: string) {
		return this.store.getByName(name);
	}

	getActiveTaskByNameAndProject(taskName: string, projectId: string) {
		return this.store
			.getActiveByProjectId(projectId)
			.find((t) => t.taskName === taskName);
	}

	getActiveTasks() {
		return this.store.getActive();
	}

	getActiveByChatId(chatId: number) {
		return this.store.getActiveByChatId(chatId);
	}

	getTasksByProjectId(projectId: string) {
		return this.store.getByProjectId(projectId);
	}

	getActiveTasksByProjectId(projectId: string) {
		return this.store.getActiveByProjectId(projectId);
	}

	getTasksByBranchId(branchId: string) {
		return this.store.getActiveByBranchId(branchId);
	}

	updateTask(task: TaskState) {
		this.store.set(task);
	}
}
