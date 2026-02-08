import type { Bot } from "grammy";

export function registerAuthMiddleware(bot: Bot, allowedUsers: number[]): void {
	bot.use(async (ctx, next) => {
		const userId = ctx.from?.id;
		if (!userId || !allowedUsers.includes(userId)) {
			return; // Silently ignore unauthorized users
		}
		return next();
	});
}
