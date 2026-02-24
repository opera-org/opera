import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname } from "node:path";
import type { TaskState } from "./types.ts";

export class TaskStore {
	private tasks = new Map<string, TaskState>();
	private persistPath: string;

	constructor(persistPath: string) {
		this.persistPath = persistPath;
		this.load();
	}

	get(id: string): TaskState | undefined {
		return this.tasks.get(id);
	}

	getByTopicId(topicId: number): TaskState | undefined {
		for (const task of this.tasks.values()) {
			if (task.topicId === topicId) return task;
		}
		return undefined;
	}

	getByName(taskName: string): TaskState | undefined {
		for (const task of this.tasks.values()) {
			if (task.taskName === taskName && !isTerminal(task.status)) return task;
		}
		return undefined;
	}

	getAll(): TaskState[] {
		return [...this.tasks.values()];
	}

	getActive(): TaskState[] {
		return this.getAll().filter((t) => !isTerminal(t.status));
	}

	getByProjectId(projectId: string): TaskState[] {
		return this.getAll().filter((t) => t.projectId === projectId);
	}

	getActiveByChatId(chatId: number): TaskState[] {
		return this.getActive().filter((t) => t.chatId === chatId);
	}

	getActiveByProjectId(projectId: string): TaskState[] {
		return this.getActive().filter((t) => t.projectId === projectId);
	}

	getByBranchId(branchId: string): TaskState[] {
		return this.getAll().filter((t) => t.branchId === branchId);
	}

	getActiveByBranchId(branchId: string): TaskState[] {
		return this.getActive().filter((t) => t.branchId === branchId);
	}

	set(task: TaskState): void {
		task.updatedAt = Date.now();
		this.tasks.set(task.id, task);
		this.persist();
	}

	delete(id: string): void {
		this.tasks.delete(id);
		this.persist();
	}

	private load(): void {
		if (!existsSync(this.persistPath)) return;
		try {
			const data = readFileSync(this.persistPath, "utf-8");
			const arr: TaskState[] = JSON.parse(data);
			for (const task of arr) {
				this.tasks.set(task.id, task);
			}
		} catch {
			// Ignore corrupt file, start fresh
		}
	}

	private persist(): void {
		const dir = dirname(this.persistPath);
		if (!existsSync(dir)) {
			mkdirSync(dir, { recursive: true });
		}
		writeFileSync(this.persistPath, JSON.stringify(this.getAll(), null, 2));
	}
}

function isTerminal(status: string): boolean {
	return ["pushed", "cancelled", "failed"].includes(status);
}
