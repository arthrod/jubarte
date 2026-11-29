// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

import { defineConfig } from "vitest/config";

// The view's own tests. The copied reader's tests stay on node:test
// (`node --test reader/*.test.mjs`), as they run in jubarte-app.
export default defineConfig({
  test: {
    maxWorkers: 4,
    include: ["src/**/*.test.js"],
    css: { include: [/reader\/style\.css/] },
    coverage: {
      enabled: true,
      reportOnFailure: true,
      provider: "v8",
      include: [
        "src/**/*.js",
        "reader/**/*.ts",
        "reader/**/*.tsx",
        "reader/*.{js,mjs}",
        "vite.config.js",
      ],
      exclude: ["**/*.test.*", "**/test-support/**", "src/fonts.js"],
      reporter: ["text", "json-summary"],
      reportsDirectory: process.env.JUBARTE_COVERAGE_DIR || "../.scratch/mcp-ui-coverage",
    },
  },
});
