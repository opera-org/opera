import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname } from "node:path";
import type { ProjectState } from "./types.ts";

export class ProjectStore {
	private projects = new Map<string, ProjectState>();
	private persistPath: string;

	constructor(persistPath: string) {
		this.persistPath = persistPath;
		this.load();
	}

	get(id: string): ProjectState | undefined {
		return this.projects.get(id);
	}

	getByName(projectName: string): ProjectState | undefined {
		for (const project of this.projects.values()) {
			if (project.projectName === projectName && project.status !== "removed")
				return project;
		}
		return undefined;
	}

	getRemovedByName(projectName: string): ProjectState | undefined {
		for (const project of this.projects.values()) {
			if (project.projectName === projectName && project.status === "removed")
				return project;
		}
		return undefined;
	}

	getByChatId(chatId: number): ProjectState | undefined {
		for (const project of this.projects.values()) {
			if (project.chatId === chatId && project.status !== "removed")
				return project;
		}
		return undefined;
	}

	getPending(): ProjectState[] {
		return this.getAll().filter((p) => p.status === "pending_group");
	}

	getActive(): ProjectState[] {
		return this.getAll().filter((p) => p.status === "active");
	}

	getAll(): ProjectState[] {
		return [...this.projects.values()];
	}

	set(project: ProjectState): void {
		project.updatedAt = Date.now();
		this.projects.set(project.id, project);
		this.persist();
	}

	delete(id: string): void {
		this.projects.delete(id);
		this.persist();
	}

	private load(): void {
		if (!existsSync(this.persistPath)) return;
		try {
			const data = readFileSync(this.persistPath, "utf-8");
			const arr: ProjectState[] = JSON.parse(data);
			for (const project of arr) {
				this.projects.set(project.id, project);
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
