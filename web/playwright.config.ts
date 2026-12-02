import { defineConfig, devices } from "@playwright/test";

const port = 4173;
const ci = Boolean(process.env.CI);

export default defineConfig({
  testDir: "e2e",
  forbidOnly: ci,
  retries: ci ? 1 : 0,
  reporter: ci ? "github" : "list",
  use: {
    baseURL: `http://localhost:${String(port)}`,
  },
  projects: [
    { name: "chromium", use: { ...devices["Desktop Chrome"] } },
    // The golden replay also runs on a phone (issue #169).
    {
      name: "mobile",
      testMatch: "golden.spec.ts",
      use: { ...devices["Pixel 7"] },
    },
  ],
  // Tests the production bundle; building first keeps it from being stale.
  webServer: {
    command: `npm run build && npm run preview -- --port ${String(port)} --strictPort`,
    url: `http://localhost:${String(port)}`,
    reuseExistingServer: !ci,
  },
});
