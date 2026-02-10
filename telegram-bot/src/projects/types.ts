export type ProjectStatus = "pending_group" | "active" | "removed";

export interface ProjectState {
	id: string;
	projectName: string;
	chatId?: number;
	status: ProjectStatus;
	createdBy: number; // Telegram user ID who initiated the project
	createdAt: number;
	updatedAt: number;
}
