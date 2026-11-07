import { defineConfig, devices } from "@playwright/test";

// Visual, accessibility and performance tests run the production-like e2e
// build against mocked IPC in WebKit, the engine closest to macOS WKWebView
// (spec/13 §2).
export default defineConfig({
  testDir: "e2e",
  snapshotPathTemplate: "e2e/__screenshots__/{testFilePath}/{arg}{ext}",
  fullyParallel: true,
  reporter: [["list"]],
  expect: {
    toHaveScreenshot: { maxDiffPixelRatio: 0.001, animations: "disabled", caret: "hide" },
  },
  use: {
    baseURL: "http://localhost:4317",
    reducedMotion: "reduce",
    deviceScaleFactor: 2,
    colorScheme: "dark",
    timezoneId: "UTC",
    locale: "en-GB",
  },
  projects: [
    {
      name: "webkit",
      testIgnore: /perf\.spec\.ts/,
      use: { ...devices["Desktop Safari"], deviceScaleFactor: 2 },
    },
    {
      name: "performance",
      testMatch: /perf\.spec\.ts/,
      dependencies: ["webkit"],
      workers: 1,
      fullyParallel: false,
      use: { ...devices["Desktop Safari"], deviceScaleFactor: 2 },
    },
  ],
  webServer: {
    command: "pnpm build:e2e && pnpm preview:e2e",
    url: "http://localhost:4317",
    // Always build fresh: a reused server may be serving an older build.
    reuseExistingServer: false,
    timeout: 120_000,
  },
});
