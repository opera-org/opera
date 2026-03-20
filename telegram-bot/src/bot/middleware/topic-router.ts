import type { Bot } from "grammy";
import type { BranchManager } from "../../branches/branch-manager.ts";
import type { TaskManager } from "../../tasks/task-manager.ts";

const BUSY_STATES = new Set(["planning", "approved", "executing"]);

/** Statuses where freeform messages continue in execute mode (interactive). */
const INTERACTIVE_STATES = new Set(["executed", "committed", "pushed"]);

export function registerTopicRouter(
	bot: Bot,
	branchManager: BranchManager,
	taskManager: TaskManager,
): void {
	bot.on("message:text", async (ctx, next) => {
		const threadId = ctx.message.message_thread_id;
		if (!threadId) return next(); // General topic, skip

		const text = ctx.message.text;
		if (text.startsWith("/")) return next(); // Let command handlers take it

		const branch = branchManager.getBranchByTopicId(threadId);

		// Legacy fallback: topic has no branch → old single-task-per-topic model
		if (!branch) {
			const legacyTask = taskManager.getTaskByTopicId(threadId);
			if (!legacyTask) return next();

			if (legacyTask.status === "created") {
				legacyTask.prompt = text;
				taskManager.updateTask(legacyTask);
				await taskManager.startPlanning(legacyTask.id);
				return;
			}

			if (BUSY_STATES.has(legacyTask.status)) {
				await ctx.reply(
					"Pipeline is working. Your message will not be processed right now.",
					{ message_thread_id: threadId },
				);
				return;
			}

			// Legacy tasks: post-execution → continue in execute mode
			if (INTERACTIVE_STATES.has(legacyTask.status)) {
				await taskManager.continueExecution(legacyTask.id, text);
				return;
			}

			await taskManager.replan(legacyTask.id, text);
			return;
		}

		// Branch exists — resolve active task
		const task = branchManager.getActiveTaskForTopic(threadId);

		if (!task) {
			// No active task — create one from the message (first message in branch topic)
			const newTask = await taskManager.createTask({
				taskName: branch.branchName,
				prompt: text,
				chatId: branch.chatId,
				topicId: branch.topicId,
				projectId: branch.projectId,
				branchId: branch.id,
			});
			branchManager.setActiveTask(branch.id, newTask.id);
			await taskManager.startPlanning(newTask.id);
			return;
		}

		// If task was created from CLI (no prompt yet), use the message as prompt
		if (task.status === "created") {
			task.prompt = text;
			taskManager.updateTask(task);
			await taskManager.startPlanning(task.id);
			return;
		}

		// Pipeline is actively working — skip
		if (BUSY_STATES.has(task.status)) {
			await ctx.reply(
				"Pipeline is working. Your message will not be processed right now.",
				{ message_thread_id: threadId },
			);
			return;
		}

		// Post-execution: continue in execute mode (interactive, no approval needed)
		if (INTERACTIVE_STATES.has(task.status)) {
			await taskManager.continueExecution(task.id, text);
			return;
		}

		// Replan states (awaiting_changes, plan_ready, failed) → plan mode
		await taskManager.replan(task.id, text);
	});
}
