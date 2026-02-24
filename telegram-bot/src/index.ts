import { createBot } from "./bot/bot.ts";
import { BranchManager } from "./branches/branch-manager.ts";
import { BranchStore } from "./branches/branch-store.ts";
import { loadConfig } from "./config.ts";
import { StubPipelineHandler } from "./pipeline/stub.ts";
import { ProjectManager } from "./projects/project-manager.ts";
import { ProjectStore } from "./projects/project-store.ts";
import { createOperaClient } from "./socket/opera-client.ts";
import { SocketServer } from "./socket/server.ts";
import { TaskManager } from "./tasks/task-manager.ts";
import { TaskStore } from "./tasks/task-store.ts";

async function main() {
	const config = loadConfig();

	const taskStore = new TaskStore("./data/tasks.json");
	const branchStore = new BranchStore("./data/branches.json");
	const projectStore = new ProjectStore("./data/projects.json");
	const pipeline = new StubPipelineHandler();
	const taskManager = new TaskManager(taskStore, pipeline);
	const branchManager = new BranchManager(branchStore, taskManager);
	const projectManager = new ProjectManager(projectStore, taskManager);
	projectManager.setBranchManager(branchManager);

	const operaClient = createOperaClient(config.OPERA_SERVER_SOCKET_PATH);
	const bot = createBot(
		config,
		taskManager,
		branchManager,
		projectManager,
		operaClient,
	);

	// Give the pipeline a way to send messages to topics
	pipeline.setSendToTopic(async (chatId, topicId, text, options) => {
		await bot.api.sendMessage(chatId, text, {
			message_thread_id: topicId,
			...options,
		});
	});

	// Fetch bot info (needed for deep link construction)
	const me = await bot.api.getMe();

	// Start unix socket server for opera server communication
	const socketServer = new SocketServer(
		config.OPERA_SOCKET_PATH,
		projectManager,
		taskManager,
		branchManager,
		bot.api,
		me.username,
	);
	socketServer.start();

	// Graceful shutdown
	const shutdown = () => {
		console.log("Shutting down...");
		socketServer.stop();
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
	bot.start({
		allowed_updates: [
			"message",
			"callback_query",
			"my_chat_member",
			"chat_member",
		],
	});
	console.log("Bot started. Listening for updates...");
}

main().catch((err) => {
	console.error("Fatal error:", err);
	process.exit(1);
});
