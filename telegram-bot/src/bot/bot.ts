import { Bot } from "grammy";
import type { BranchManager } from "../branches/branch-manager.ts";
import type { Config } from "../config.ts";
import type { ProjectManager } from "../projects/project-manager.ts";
import type { OperaClient } from "../socket/opera-client.ts";
import type { TaskManager } from "../tasks/task-manager.ts";
import { registerApproveCallbacks } from "./commands/approve.ts";
import { registerBranchCommand } from "./commands/branch.ts";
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
import { registerSwitchCommand } from "./commands/switch.ts";
import { registerTaskCommand } from "./commands/task.ts";
import { registerTasksCommand } from "./commands/tasks.ts";
import { registerChatMemberListener } from "./listeners/chat-member.ts";
import { registerAuthMiddleware } from "./middleware/auth.ts";
import { registerErrorHandler } from "./middleware/error-handler.ts";
import { registerTopicRouter } from "./middleware/topic-router.ts";

export function createBot(
	config: Config,
	taskManager: TaskManager,
	branchManager: BranchManager,
	projectManager: ProjectManager,
	operaClient: OperaClient,
): Bot {
	const bot = new Bot(config.TG_BOT_TOKEN);

	// Error handler (must be first)
	registerErrorHandler(bot);

	// Auth middleware
	if (config.TG_ALLOWED_USERS.length > 0) {
		registerAuthMiddleware(bot, config.TG_ALLOWED_USERS);
	} else {
		console.warn(
			"WARNING: TG_ALLOWED_USERS not set — bot is running without auth. Any Telegram user can send commands.",
		);
	}

	// Commands
	registerHelpCommand(bot, projectManager);
	registerBranchCommand(
		bot,
		branchManager,
		taskManager,
		projectManager,
		operaClient,
	);
	registerTaskCommand(bot, taskManager, branchManager);
	registerTasksCommand(bot, branchManager);
	registerSwitchCommand(bot, branchManager);
	registerStatusCommand(bot, branchManager, taskManager);
	registerCommitCommand(bot, branchManager);
	registerPushCommand(bot, branchManager);
	registerCancelCommand(
		bot,
		taskManager,
		branchManager,
		projectManager,
		operaClient,
	);
	registerStageCommand(bot, branchManager, taskManager);
	registerGdiffCommand(bot, branchManager, taskManager);
	registerPlanCommand(bot, branchManager, taskManager);
	registerOutputCommand(bot, branchManager);
	registerFilesCommand(bot, branchManager, taskManager);

	// Callback queries (inline keyboard buttons)
	registerApproveCallbacks(
		bot,
		taskManager,
		branchManager,
		projectManager,
		operaClient,
	);

	// Listeners
	registerChatMemberListener(bot, projectManager);

	// Topic router (must be after commands so commands take priority)
	registerTopicRouter(bot, branchManager, taskManager);

	return bot;
}
