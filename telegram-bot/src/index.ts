import { createBot } from "./bot/bot.ts";
import { loadConfig } from "./config.ts";
import { StubPipelineHandler } from "./pipeline/stub.ts";
import { TaskManager } from "./tasks/task-manager.ts";
import { TaskStore } from "./tasks/task-store.ts";

async function main() {
	const config = loadConfig();

	const taskStore = new TaskStore("./data/tasks.json");
	const pipeline = new StubPipelineHandler();
	const taskManager = new TaskManager(taskStore, pipeline);

	const bot = createBot(config, taskManager);

	// Give the pipeline a way to send messages to topics
	pipeline.setSendToTopic(async (chatId, topicId, text, options) => {
		await bot.api.sendMessage(chatId, text, {
			message_thread_id: topicId,
			...options,
		});
	});

	// Graceful shutdown
	const shutdown = () => {
		console.log("Shutting down...");
		bot.stop();
		process.exit(0);
	};
	process.on("SIGINT", shutdown);
	process.on("SIGTERM", shutdown);

	// Log chat IDs for setup convenience
	bot.on("message", (ctx, next) => {
		if (config.LOG_LEVEL === "debug") {
			console.log(
				`[debug] chat_id=${ctx.chat.id} thread=${ctx.message.message_thread_id ?? "general"} from=${ctx.from?.id}`,
			);
		}
		return next();
	});

	console.log("Bot starting...");
	bot.start();
	console.log("Bot started. Listening for updates...");
}

main().catch((err) => {
	console.error("Fatal error:", err);
	process.exit(1);
});
