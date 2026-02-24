import { homedir } from "node:os";
import { join } from "node:path";
import { z } from "zod/v4";

const defaultSocketPath = join(
	homedir(),
	".local",
	"share",
	"opera",
	"bot.sock",
);

const defaultServerSocketPath = join(
	homedir(),
	".local",
	"share",
	"opera",
	"opera.sock",
);

const configSchema = z.object({
	TG_BOT_TOKEN: z.string().min(1, "TG_BOT_TOKEN is required"),
	TG_ALLOWED_USERS: z
		.string()
		.optional()
		.transform((val) =>
			val
				? val
						.split(",")
						.map((id) => Number.parseInt(id.trim(), 10))
						.filter((id) => !Number.isNaN(id))
				: [],
		),
	LOG_LEVEL: z.enum(["debug", "info", "warn", "error"]).default("info"),
	OPERA_SOCKET_PATH: z.string().default(defaultSocketPath),
	OPERA_SERVER_SOCKET_PATH: z.string().default(defaultServerSocketPath),
});

export type Config = z.infer<typeof configSchema>;

export function loadConfig(): Config {
	return configSchema.parse(process.env);
}
