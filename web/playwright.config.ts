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
  // Mode `e2e` adds the test-only scenarios `tabboz_1997` and `picture_day`
  // (src/scenarios.ts) and the images of the latter (src/images.ts).
  webServer: {
    command: `npm run build -- --mode e2e && npm run preview -- --port ${String(port)} --strictPort`,
    url: `http://localhost:${String(port)}`,
    reuseExistingServer: !ci,
  },
});
