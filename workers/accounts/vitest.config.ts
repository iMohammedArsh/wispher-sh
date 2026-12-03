import { cloudflareTest, readD1Migrations } from "@cloudflare/vitest-plugin";
import { defineConfig } from "vitest/config";

export default defineConfig({
  plugins: [
    cloudflareTest(async () => ({
      wrangler: { configPath: "./wrangler.toml" },
      miniflare: {
        bindings: {
          MIGRATIONS: await readD1Migrations("./migrations"),
          // Pinned: a local .dev.vars (ENV=dev) must not change what the tests exercise.
          ENV: "production",
          // High enough that only the test about it meets the daily email budget.
          EMAIL_DAILY_MAX: "1000",
          CODE_PEPPER: "test-pepper-test-pepper-test-pepper",
          UNSUBSCRIBE_KEY: "test-unsubscribe-test-unsubscribe",
          RESEND_API_KEY: "test-resend-key",
          GOOGLE_CLIENT_SECRET: "test-google-secret",
          GOOGLE_WEB_CLIENT_ID: "web-client",
          GOOGLE_DESKTOP_CLIENT_ID: "desktop-client",
          REVIEW_EMAIL: "reviewer@example.com",
          REVIEW_CODE: "424242",
        },
      },
    })),
  ],
});
