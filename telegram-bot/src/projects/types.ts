export type ProjectStatus = "pending_group" | "active" | "removed";

export interface ProjectState {
	id: string;
	projectName: string;
	chatId?: number;
	status: ProjectStatus;
	createdAt: number;
	updatedAt: number;
}
