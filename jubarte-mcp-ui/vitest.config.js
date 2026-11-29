// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

import { defineConfig } from "vitest/config";

// The view's own tests. The copied reader's tests stay on node:test
// (`node --test reader/*.test.mjs`), as they run in jubarte-app.
export default defineConfig({
  test: {
    include: ["src/**/*.test.js"],
    css: { include: [/reader\/style\.css/] },
    coverage: {
      provider: "v8",
      include: ["src/**/*.js", "reader/*.{js,mjs}"],
      exclude: ["**/*.test.*"],
      reportOnFailure: true,
      reportsDirectory: process.env.JUBARTE_COVERAGE_DIR || "../.scratch/mcp-ui-coverage",
      reporter: ["text", "json-summary"],
    },
  },
});
