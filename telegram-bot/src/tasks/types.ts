export type TaskStatus =
	| "created"
	| "planning"
	| "plan_ready"
	| "awaiting_changes"
	| "approved"
	| "executing"
	| "executed"
	| "committed"
	| "pushed"
	| "cancelled"
	| "failed";

export interface TaskState {
	id: string;
	taskName: string;
	prompt: string;
	chatId: number;
	topicId: number;
	status: TaskStatus;
	projectId?: string;
	branchId?: string;

	// Pipeline session tracking (populated by real pipeline, undefined for stubs)
	worktreePath?: string;
	branchName?: string;
	tmuxSessionName?: string;
	plannerSessionId?: string;
	executorSessionId?: string;

	// Output
	planOutput?: string;
	executionOutput?: string;

	// Metadata
	createdAt: number;
	updatedAt: number;
	error?: string;
}

export interface SendToTopicOptions {
	parse_mode?: "MarkdownV2" | "HTML" | "Markdown";
	reply_markup?: import("grammy").InlineKeyboard;
}

export type SendToTopicFn = (
	chatId: number,
	topicId: number,
	text: string,
	options?: SendToTopicOptions,
) => Promise<void>;

export interface PipelineHandler {
	onTaskCreated(task: TaskState): Promise<void>;
	onTaskApproved(task: TaskState): Promise<void>;
	onTaskChangesRequested(task: TaskState, feedback: string): Promise<void>;
	onContinueExecution(task: TaskState, prompt: string): Promise<void>;
	onTaskFinalized(task: TaskState, action: "commit" | "push"): Promise<void>;
	onTaskCancelled(task: TaskState): Promise<void>;
	onStage(task: TaskState): Promise<void>;
	onDiff(task: TaskState): Promise<void>;
	onFiles(task: TaskState): Promise<void>;
}
