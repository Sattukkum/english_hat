import { devices, defineConfig } from "@playwright/test";

const address = `127.0.0.1:${process.env.ENGLISH_HAT_E2E_PORT ?? 3000}`;
const baseURL = `http://${address}`;

export default defineConfig({
  testDir: "./tests",
  forbidOnly: Boolean(process.env.CI),
  workers: 1,
  use: { baseURL },
  projects: [
    {
      name: "chromium",
      use: {
        ...devices["Desktop Chrome"],
        launchOptions: { executablePath: process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE },
      },
    },
    { name: "firefox", use: devices["Desktop Firefox"] },
    { name: "webkit", use: devices["Desktop Safari"] },
  ],
  webServer: {
    command: "./target/debug/english_hat",
    cwd: "../..",
    url: baseURL,
    env: { LEPTOS_SITE_ADDR: address },
    reuseExistingServer: !process.env.CI,
  },
});
