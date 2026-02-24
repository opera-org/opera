export interface BranchState {
	id: string;
	branchName: string;
	chatId: number;
	topicId: number;
	projectId?: string;
	activeTaskId?: string;
	createdAt: number;
	updatedAt: number;
}
