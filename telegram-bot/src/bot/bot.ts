import { Bot } from "grammy";
import type { Config } from "../config.ts";
import type { ProjectManager } from "../projects/project-manager.ts";
import type { OperaClient } from "../socket/opera-client.ts";
import type { TaskManager } from "../tasks/task-manager.ts";
import { registerApproveCallbacks } from "./commands/approve.ts";
import { registerCancelCommand } from "./commands/cancel.ts";
import { registerCommitCommand } from "./commands/commit.ts";
import { registerFilesCommand } from "./commands/files.ts";
import { registerGdiffCommand } from "./commands/gdiff.ts";
import { registerHelpCommand } from "./commands/help.ts";
import { registerOutputCommand } from "./commands/output.ts";
import { registerPlanCommand } from "./commands/plan.ts";
import { registerPushCommand } from "./commands/push.ts";
import { registerStageCommand } from "./commands/stage.ts";
import { registerStatusCommand } from "./commands/status.ts";
import { registerTaskCommand } from "./commands/task.ts";
import { registerChatMemberListener } from "./listeners/chat-member.ts";
import { registerAuthMiddleware } from "./middleware/auth.ts";
import { registerErrorHandler } from "./middleware/error-handler.ts";
import { registerTopicRouter } from "./middleware/topic-router.ts";

export function createBot(
	config: Config,
	taskManager: TaskManager,
	projectManager: ProjectManager,
	operaClient: OperaClient,
): Bot {
	const bot = new Bot(config.TG_BOT_TOKEN);

	// Error handler (must be first)
	registerErrorHandler(bot);

	// Auth middleware
	if (config.TG_ALLOWED_USERS.length > 0) {
		registerAuthMiddleware(bot, config.TG_ALLOWED_USERS);
	}

	// Commands
	registerHelpCommand(bot, projectManager);
	registerTaskCommand(bot, taskManager, projectManager);
	registerStatusCommand(bot, taskManager);
	registerCommitCommand(bot, taskManager);
	registerPushCommand(bot, taskManager);
	registerCancelCommand(bot, taskManager, projectManager, operaClient);
	registerStageCommand(bot, taskManager);
	registerGdiffCommand(bot, taskManager);
	registerPlanCommand(bot, taskManager);
	registerOutputCommand(bot, taskManager);
	registerFilesCommand(bot, taskManager);

	// Callback queries (inline keyboard buttons)
	registerApproveCallbacks(bot, taskManager, projectManager, operaClient);

	// Listeners
	registerChatMemberListener(bot, projectManager);

	// Topic router (must be after commands so commands take priority)
	registerTopicRouter(bot, taskManager);

	return bot;
}
