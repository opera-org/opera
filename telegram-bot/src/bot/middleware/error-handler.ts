import type { Bot } from "grammy";

export function registerErrorHandler(bot: Bot): void {
	bot.catch((err) => {
		const ctx = err.ctx;
		console.error(`Error handling update ${ctx.update.update_id}:`, err.error);
	});
}
