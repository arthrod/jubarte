// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

// Serves the test host by hand, for looking at the card in a real browser:
//   node e2e/serve.mjs ROOT [TOOL [ARGS_JSON]]   then open the printed URL,
//   adding &theme=dark as wanted. A tool the model calls (docx_compare, which
//   writes) runs only with a one-use authorization, so the printed card URL
//   carries one for TOOL and ARGS_JSON; read-only app tools need none.
import { resolve } from "node:path";
import { startHarness } from "./harness.mjs";

const root = resolve(process.argv[2] ?? ".");
const h = await startHarness({ root });
console.log(`host    ${h.hostUrl}`);
const tool = process.argv[3];
if (tool) {
  const args = JSON.parse(process.argv[4] ?? "{}");
  const q = new URLSearchParams({ tool, args: JSON.stringify(args), authorization: h.authorizeCall(tool, args) });
  console.log(`card    ${h.hostUrl}?${q}`);
}
console.log(`sandbox ${h.sandboxUrl}`);
console.log(`csp     ${h.csp}`);
process.on("SIGINT", async () => {
  await h.close();
  process.exit(0);
});
