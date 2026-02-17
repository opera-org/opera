import { InlineKeyboard } from "grammy";

export function approvalKeyboard(taskId: string): InlineKeyboard {
	return new InlineKeyboard()
		.text("Approve", `approve:${taskId}`)
		.text("Request Changes", `changes:${taskId}`)
		.row()
		.text("Cancel Task", `cancel:${taskId}`);
}

export function confirmStageKeyboard(taskId: string): InlineKeyboard {
	return new InlineKeyboard()
		.text("Yes, stage all", `stage_yes:${taskId}`)
		.text("No, I'll handle it", `stage_no:${taskId}`);
}

export function confirmCommitKeyboard(taskId: string): InlineKeyboard {
	return new InlineKeyboard()
		.text("Yes, commit", `commit_yes:${taskId}`)
		.text("No, I'll handle it", `commit_no:${taskId}`);
}

export function confirmPushKeyboard(taskId: string): InlineKeyboard {
	return new InlineKeyboard()
		.text("Yes, push", `push_yes:${taskId}`)
		.text("No, I'll handle it", `push_no:${taskId}`);
}

export function postCancelKeyboard(taskId: string): InlineKeyboard {
	return new InlineKeyboard()
		.text("Keep Topic", `cancel_keep:${taskId}`)
		.text("Delete Topic", `cancel_delete:${taskId}`);
}

export function postPushKeyboard(taskId: string): InlineKeyboard {
	return new InlineKeyboard()
		.text("Close Topic", `close:${taskId}`)
		.text("Close & Delete Topic", `closedelete:${taskId}`);
}

export function syncConfirmKeyboard(projectId: string): InlineKeyboard {
	return new InlineKeyboard()
		.text("Yes, sync all", `sync_yes:${projectId}`)
		.text("No, start fresh", `sync_no:${projectId}`);
}
