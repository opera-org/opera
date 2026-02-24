import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname } from "node:path";
import type { BranchState } from "./types.ts";

export class BranchStore {
	private branches = new Map<string, BranchState>();
	private persistPath: string;

	constructor(persistPath: string) {
		this.persistPath = persistPath;
		this.load();
	}

	get(id: string): BranchState | undefined {
		return this.branches.get(id);
	}

	getByTopicId(topicId: number): BranchState | undefined {
		for (const branch of this.branches.values()) {
			if (branch.topicId === topicId) return branch;
		}
		return undefined;
	}

	getByName(branchName: string): BranchState | undefined {
		for (const branch of this.branches.values()) {
			if (branch.branchName === branchName) return branch;
		}
		return undefined;
	}

	getByProjectId(projectId: string): BranchState[] {
		return this.getAll().filter((b) => b.projectId === projectId);
	}

	getByChatId(chatId: number): BranchState[] {
		return this.getAll().filter((b) => b.chatId === chatId);
	}

	getAll(): BranchState[] {
		return [...this.branches.values()];
	}

	set(branch: BranchState): void {
		branch.updatedAt = Date.now();
		this.branches.set(branch.id, branch);
		this.persist();
	}

	delete(id: string): void {
		this.branches.delete(id);
		this.persist();
	}

	private load(): void {
		if (!existsSync(this.persistPath)) return;
		try {
			const data = readFileSync(this.persistPath, "utf-8");
			const arr: BranchState[] = JSON.parse(data);
			for (const branch of arr) {
				this.branches.set(branch.id, branch);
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
