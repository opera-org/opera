import { z } from "zod/v4";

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
	OPERA_SOCKET_PATH: z.string().default("./data/opera.sock"),
});

export type Config = z.infer<typeof configSchema>;

export function loadConfig(): Config {
	return configSchema.parse(process.env);
}
