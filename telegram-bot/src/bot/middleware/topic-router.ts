import type { Bot } from "grammy";
import type { TaskManager } from "../../tasks/task-manager.ts";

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

		// If awaiting changes, capture the message as feedback
		if (task.status === "awaiting_changes") {
			await taskManager.sendFeedback(task.id, text);
			return;
		}

		return next();
	});
}
