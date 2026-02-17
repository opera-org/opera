import type { Bot } from "grammy";
import type { TaskManager } from "../../tasks/task-manager.ts";

const BUSY_STATES = new Set(["planning", "approved", "executing"]);

export function registerTopicRouter(bot: Bot, taskManager: TaskManager): void {
	bot.on("message:text", async (ctx, next) => {
		const threadId = ctx.message.message_thread_id;
		if (!threadId) return next(); // General topic, skip

		const text = ctx.message.text;
		if (text.startsWith("/")) return next(); // Let command handlers take it

		const task = taskManager.getTaskByTopicId(threadId);
		if (!task) return next();

		// If task was created from CLI (no prompt yet), use the message as prompt and start planning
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

		// All other states (plan_ready, awaiting_changes, executed, committed, pushed, cancelled, failed) → replan
		await taskManager.replan(task.id, text);
	});
}
