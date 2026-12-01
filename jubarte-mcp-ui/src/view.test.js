// @vitest-environment jsdom
// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

// The card's state machine against a host whose docx_preview answers late.
import { readFileSync } from "node:fs";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

const host = vi.hoisted(() => ({ app: null, pending: [], mounts: [], displayModes: [] }));
vi.mock("@modelcontextprotocol/ext-apps", () => ({
  App: class {
    constructor() {
      host.app = this;
    }
    async connect() {}
    async requestDisplayMode(params) { host.displayModes.push(params); return { mode: "inline" }; }
    getHostContext() {
      return null;
    }
    getHostCapabilities() {
      return { serverTools: {} };
    }
    callServerTool(request) {
      return new Promise((resolve) => host.pending.push({ request, resolve }));
    }
    openLink() {
      return Promise.resolve();
    }
  },
}));
vi.mock("./fonts.js", () => ({ loadFonts: async () => [] }));
vi.mock("../reader/pagination.js", () => ({
  setPictureLoader: (load) => (host.pictureLoader = load),
  mountPagination: (container, result, options) => (
    host.mounts.push({
      result,
      mode: options?.mode,
      dataMode: container.dataset.mode,
      dataView: container.dataset.view,
      pictureLoader: options.pictureLoader,
    }),
    {
      destroy() {},
      composed: { layout: { pages: [{}] }, geometry: { label: "Letter portrait" }, warnings: [] },
    }
  ),
}));

const $ = (id) => document.getElementById(id);
const settle = () => new Promise((resolve) => setTimeout(resolve, 20));
const old = {
  structuredContent: {
    path: "old.docx",
    name: "old.docx",
    markdown: "---\nview: tracked\n---\n\nOLD\n",
  },
};

beforeAll(async () => {
  globalThis.ResizeObserver = class {
    observe() {}
    disconnect() {}
  };
  const html = readFileSync("src/document.html", "utf8");
  // Scripts go through the DOM, not a regex (code scanning #88-#90, #96-#98):
  // innerHTML never runs them, and each <script> element is then removed.
  document.documentElement.innerHTML = html;
  for (const script of document.querySelectorAll("script")) script.remove();
  await import("./view.js");
});
beforeEach(() => {
  host.pending.length = 0;
});

it("a newer file list retires a preview still on its way (#32)", async () => {
  host.app.ontoolinput({ arguments: { path: "old.docx" } });
  host.app.ontoolresult({ structuredContent: { path: "old.docx" } });
  expect(host.pending.map((p) => p.request.arguments.path)).toEqual(["old.docx"]);
  host.app.ontoolinput({ arguments: {} });
  host.app.ontoolresult({ structuredContent: { files: [{ path: "new.docx" }], truncated: false } });
  host.pending[0].resolve(old);
  await settle();
  expect($("files").hidden).toBe(false);
  expect($("result").hidden).toBe(true);
});

it("a new tool call retires a preview still on its way (#32)", async () => {
  host.app.ontoolinput({ arguments: { path: "old.docx" } });
  host.app.ontoolresult({ structuredContent: { path: "old.docx" } });
  host.app.ontoolinput({ arguments: { path: "next.docx" } });
  host.pending[0].resolve(old);
  await settle();
  expect($("result").hidden).toBe(true);
  expect($("empty-title").textContent).toBe("Working on the document…");
});

it("the preview that is still current is shown", async () => {
  host.app.ontoolinput({ arguments: { path: "old.docx" } });
  host.app.ontoolresult({ structuredContent: { path: "old.docx" } });
  host.pending[0].resolve(old);
  await settle();
  expect($("result").hidden).toBe(false);
  expect($("outname").textContent).toBe("old.docx");
});

it("a failed preview opened from the list keeps a way back to it (#36)", async () => {
  host.app.ontoolinput({ arguments: {} });
  host.app.ontoolresult({
    structuredContent: {
      files: [{ path: "broken.docx" }, { path: "fine.docx" }],
      truncated: false,
    },
  });
  $("files-grid").querySelector("button").click();
  host.pending[0].resolve({ isError: true, content: [{ type: "text", text: "invalid zip" }] });
  await settle();
  expect($("empty-title").textContent).toBe("The document could not be read");
  const back = $("empty-back");
  expect(back?.hidden).toBe(false);
  back.click();
  expect($("files").hidden).toBe(false);
  expect($("files-grid").textContent).toContain("fine.docx");
});

it("a failure outside the list offers no way back", async () => {
  host.app.ontoolinput({ arguments: { path: "x.docx" } });
  host.app.ontoolresult({ structuredContent: { path: "x.docx" } });
  host.pending[0].resolve({ isError: true, content: [{ type: "text", text: "nope" }] });
  await settle();
  expect($("empty-back")?.hidden ?? true).toBe(true);
});

// SonarCloud javascript:S9383 on #327: the bridge calls open() without
// awaiting it, so a throw inside it was an unhandled rejection and the card
// stayed on "Opening the document…".
it("an opening that throws is reported on the card, not left busy", async () => {
  const rejections = [];
  const onRejection = (reason) => rejections.push(reason);
  process.on("unhandledRejection", onRejection);
  vi.spyOn(host.app, "getHostCapabilities").mockImplementationOnce(() => {
    throw new Error("bridge gone");
  });
  try {
    host.app.ontoolinput({ arguments: { path: "gone.docx" } });
    host.app.ontoolresult({ structuredContent: { path: "gone.docx" } });
    await settle();
  } finally {
    process.off("unhandledRejection", onRejection);
  }
  expect(rejections).toEqual([]);
  expect($("empty").classList.contains("busy")).toBe(false);
  expect($("empty").classList.contains("failed")).toBe(true);
  expect($("empty-text").textContent).toContain("bridge gone");
});

const text = (mount) => mount.result.doc.textContent;
const pick = (view) => document.querySelector(`.view[data-mode="${view}"]`);
const tracked = {
  structuredContent: {
    path: "doc.docx",
    name: "doc.docx",
    view: "tracked",
    markdown: "---\nview: tracked\n---\n\nKeep {--gone--}{++new++} end\n",
  },
};

describe("Accepted and Original are the engine's views (#40)", () => {
  it("asks the server for the engine's accepted view and draws it as is", async () => {
    host.app.ontoolinput({ arguments: { path: "doc.docx" } });
    host.app.ontoolresult({ structuredContent: { path: "doc.docx" } });
    host.pending[0].resolve(tracked);
    await settle();
    pick("accepted").click();
    expect(host.pending.at(-1).request.arguments).toEqual({ path: "doc.docx", view: "accepted" });
    host.pending.at(-1).resolve({
      structuredContent: {
        ...tracked.structuredContent,
        view: "accepted",
        markdown: "---\nview: tracked\n---\n\nKeep new end ENGINE\n",
      },
    });
    await settle();
    const last = host.mounts.at(-1);
    expect(text(last)).toContain("ENGINE");
    expect(last.mode).toBe("tracked");
    expect(last.dataView).toBe("accepted");
  });
  it("comes back to a view it has without asking again", async () => {
    const asked = host.pending.length;
    pick("tracked").click();
    await settle();
    pick("accepted").click();
    await settle();
    expect(host.pending.length).toBe(asked);
    expect(text(host.mounts.at(-1))).toContain("ENGINE");
  });
  it("falls back to the card's own projection, styled for its mode, when the view cannot be read", async () => {
    pick("original").click();
    expect(host.pending.at(-1).request.arguments).toEqual({ path: "doc.docx", view: "original" });
    host.pending.at(-1).resolve({ isError: true, content: [{ type: "text", text: "old server" }] });
    await settle();
    const last = host.mounts.at(-1);
    expect(last.mode).toBe("original");
    expect(last.dataMode).toBe("original");
    expect(last.dataView).toBe("original");
    expect(text(last)).toContain("gone");
    expect($("notices").textContent).toMatch(/rebuilt/i);
    pick("tracked").click();
    await settle();
  });
});

describe("tracked page breaks after a failed engine preview (#134 K143)", () => {
  for (const [change, mode] of [
    ["del", "accepted"],
    ["ins", "original"],
  ]) {
    it(`removes page-break-${change} when the ${mode} request fails`, async () => {
      const { composeDocument } = await vi.importActual("../reader/pagination.js");
      HTMLCanvasElement.prototype.getContext = () => null;
      const markdown = `---\nview: tracked\n---\n\n<!-- p0 -->\nFIRST\n\n<!-- p1 page-break-${change} r1 @A -->\n\n<!-- p2 -->\nSECOND\n`;
      host.app.ontoolinput({ arguments: { path: "break.docx" } });
      host.app.ontoolresult({ structuredContent: { path: "break.docx" } });
      host.pending
        .at(-1)
        .resolve({
          structuredContent: { ...tracked.structuredContent, path: "break.docx", markdown },
        });
      await settle();
      const shown = () => {
        const last = host.mounts.at(-1);
        return composeDocument(last.result, { mode: last.mode });
      };
      expect(shown().layout.pages.length).toBe(2);
      pick(mode).click();
      expect(host.pending.at(-1).request.arguments.view).toBe(mode);
      host.pending
        .at(-1)
        .resolve({ isError: true, content: [{ type: "text", text: "preview unavailable" }] });
      await settle();
      expect(host.mounts.at(-1).dataView).toBe(mode);
      expect($("notices").textContent).toMatch(/rebuilt/i);
      expect(shown().layout.pages.length).toBe(1);
      expect(
        shown().snapshot.blocks.find((b) => b.runs?.some((r) => r.text === "SECOND")).attrs
          .manualPageBreakBefore,
      ).toBe(false);
      pick("tracked").click();
      await settle();
      expect(shown().layout.pages.length).toBe(2);
      // A successful engine response owns pagination, even for the same mode.
      pick(mode).click();
      host.pending
        .at(-1)
        .resolve({
          structuredContent: {
            ...tracked.structuredContent,
            path: "break.docx",
            view: mode,
            markdown: markdown.replace(`page-break-${change} r1 @A`, "page-break"),
          },
        });
      await settle();
      expect(host.mounts.at(-1).mode).toBe("tracked");
      expect(shown().layout.pages.length).toBe(2);
    });
  }
});

describe("accessibility state follows what is shown (#43)", () => {
  it("a cached mode drawn while another is on its way clears aria-busy", async () => {
    host.app.ontoolinput({ arguments: { path: "b.docx" } });
    host.app.ontoolresult({ structuredContent: { path: "b.docx" } });
    host.pending
      .at(-1)
      .resolve({ structuredContent: { ...tracked.structuredContent, path: "b.docx" } });
    await settle();
    pick("accepted").click();
    const accepted = host.pending.at(-1);
    expect($("pages-fit").getAttribute("aria-busy")).toBe("true");
    pick("tracked").click();
    await settle();
    accepted.resolve({ structuredContent: { ...tracked.structuredContent, view: "accepted" } });
    await settle();
    expect($("pages-fit").hasAttribute("aria-busy")).toBe(false);
    expect($("pages-mount").dataset.view).toBe("tracked");
  });
  it("a new document closes the discussions and says so", async () => {
    $("show-discussions").click();
    expect($("show-discussions").getAttribute("aria-expanded")).toBe("true");
    host.app.ontoolinput({ arguments: { path: "c.docx" } });
    host.app.ontoolresult({ structuredContent: { path: "c.docx" } });
    host.pending
      .at(-1)
      .resolve({ structuredContent: { ...tracked.structuredContent, path: "c.docx" } });
    await settle();
    expect($("embed-discussions").hidden).toBe(true);
    expect($("show-discussions").getAttribute("aria-expanded")).toBe("false");
  });
  it("a new call, or one with nothing to show, retires the open discussions (#88)", async () => {
    host.app.ontoolinput({ arguments: { path: "d.docx" } });
    host.app.ontoolresult({ structuredContent: { path: "d.docx" } });
    host.pending
      .at(-1)
      .resolve({ structuredContent: { ...tracked.structuredContent, path: "d.docx" } });
    await settle();
    $("show-discussions").click();
    expect($("embed-discussions").hidden).toBe(false);
    host.app.ontoolinput({ arguments: { path: "e.docx" } });
    expect($("embed-discussions").hidden).toBe(true);
    expect($("threads").textContent).toBe("");
    expect($("show-discussions").getAttribute("aria-expanded")).toBe("false");
    host.app.ontoolinput({ arguments: {} });
    host.app.ontoolresult({ structuredContent: {} });
    expect($("embed-discussions").hidden).toBe(true);
    expect($("threads").textContent).toBe("");
  });
});

describe("the discussion panel (#44)", () => {
  it("says a resolved thread is resolved", async () => {
    host.app.ontoolinput({ arguments: { path: "r.docx" } });
    host.app.ontoolresult({ structuredContent: { path: "r.docx" } });
    host.pending.at(-1).resolve({
      structuredContent: {
        path: "r.docx",
        view: "tracked",
        markdown:
          "---\nview: tracked\n---\n\n<!-- p0 -->\nBefore {==word==}{>>c5 @AC resolved: root<<}{>>c6 @AS re c5: reply<<} and {==open==}{>>c7 @AC: still open<<}.\n",
      },
    });
    await settle();
    $("show-discussions").click();
    const [resolved, open] = $("threads").querySelectorAll("article");
    expect(resolved.textContent).toMatch(/resolved/i);
    expect(open.textContent).not.toMatch(/resolved/i);
  });
});

it("an empty listing cut short says the search stopped, not that none exist (#64)", async () => {
  host.app.ontoolinput({ arguments: {} });
  host.app.ontoolresult({ structuredContent: { files: [], truncated: true } });
  await settle();
  expect($("files-grid").textContent).not.toContain("No .docx files");
  expect($("files-grid").textContent).toContain("stopped");
});

it("an empty complete listing says there are none (#64)", async () => {
  host.app.ontoolinput({ arguments: {} });
  host.app.ontoolresult({ structuredContent: { files: [], truncated: false } });
  await settle();
  expect($("files-grid").textContent).toContain("No .docx files under this folder.");
});

it("a theme-only host update keeps the card's fixed height (#73)", () => {
  host.app.onhostcontextchanged({
    theme: "light",
    containerDimensions: { width: 320, height: 400 },
  });
  expect(document.body.classList.contains("fixed")).toBe(true);
  host.app.onhostcontextchanged({ theme: "dark" });
  expect(document.body.classList.contains("fixed")).toBe(true);
  expect(document.documentElement.style.colorScheme).toBe("dark");
  host.app.onhostcontextchanged({ containerDimensions: { width: 320 } });
  expect(document.body.classList.contains("fixed")).toBe(false);
});

it("K65 refuses a reconstructed accepted view with unresolved nested revisions", async () => {
  host.app.ontoolinput({ arguments: { path: "nested.docx" } });
  host.app.ontoolresult({ structuredContent: { path: "nested.docx" } });
  host.pending.at(-1).resolve({
    structuredContent: {
      ...tracked.structuredContent,
      path: "nested.docx",
      markdown: "---\nview: tracked\n---\n\nKeep {--outer--}{r3 @B}{++INNER++}{r4 @A re r3 @B}\n",
    },
  });
  await settle();
  const mounted = host.mounts.length;
  pick("accepted").click();
  host.pending.at(-1).resolve({ isError: true });
  await settle();
  expect(host.mounts.length).toBe(mounted);
  expect($("result").hidden).toBe(true);
  expect($("empty-title").textContent).toMatch(/view.*unavailable/i);
  expect($("empty-tracked")?.hidden).toBe(false);
  $("empty-tracked").click();
  await settle();
  expect($("result").hidden).toBe(false);
  expect(host.mounts.at(-1).dataView).toBe("tracked");
  expect(pick("tracked").getAttribute("aria-pressed")).toBe("true");
  expect(pick("accepted").getAttribute("aria-pressed")).toBe("false");
});

it("a picture is asked of docx_image for the document and view the card shows (#95)", async () => {
  host.app.ontoolinput({ arguments: { path: "old.docx" } });
  host.app.ontoolresult({ structuredContent: { path: "old.docx" } });
  host.pending[0].resolve({
    structuredContent: { ...old.structuredContent, sha256: "abc", view: "tracked" },
  });
  await settle();
  host.pending.length = 0;
  const url = host.pictureLoader({ id: "image1", mime: "image/png" });
  await settle();
  expect(host.pending.map((p) => p.request)).toEqual([
    {
      name: "docx_image",
      arguments: { path: "old.docx", id: "image1", view: "tracked", sha256: "abc" },
    },
  ]);
  host.pending[0].resolve({ content: [{ type: "image", data: "QUJD", mimeType: "image/png" }] });
  expect(await url).toBe("data:image/png;base64,QUJD");
});

describe("three document columns (#273)", () => {
  const paths = ["original.docx", "revised.docx", "redline.docx"];
  const columns = () => [...document.querySelectorAll('[data-document-column]')].filter(el => !el.hidden);
  const answer = async () => {
    for (const pending of host.pending.filter(p => p.request.name === "docx_preview")) {
      const { path, view = "tracked" } = pending.request.arguments;
      pending.resolve({ structuredContent: { path, name: path, view, sha256: path,
        markdown: `---\nview: tracked\n---\n\n${path} ${view}\n` } });
    }
    await settle();
  };
  it("opens all paths independently and keeps the last document when switching layouts", async () => {
    host.app.ontoolinput({ arguments: { paths } });
    host.app.ontoolresult({ structuredContent: { paths } });
    expect(host.pending.map(p => p.request.arguments.path).sort()).toEqual([...paths].sort());
    await answer();
    expect(columns().map(el => el.dataset.path)).toEqual(paths);
    expect(host.displayModes.at(-1)).toEqual({ mode: "fullscreen" });
    $("view-single").click();
    expect(columns().map(el => el.dataset.path)).toEqual(["redline.docx"]);
    $("view-2").click();
    expect(columns().map(el => el.dataset.path)).toEqual(["original.docx", "redline.docx"]);
    $("view-swap").click();
    expect(columns().map(el => el.dataset.path)).toEqual(["revised.docx", "redline.docx"]);
    $("view-3").click();
    expect(columns().map(el => el.dataset.path)).toEqual(["revised.docx", "original.docx", "redline.docx"]);
    host.pending.length = 0;
    columns()[0].querySelector('[data-mode="accepted"]').click();
    expect(host.pending.map(p => p.request.arguments)).toEqual([{ path: "revised.docx", view: "accepted" }]);
    await answer();
    expect(columns()[0].querySelector('[data-view]').dataset.view).toBe("accepted");
    expect(columns()[1].querySelector('[data-view]').dataset.view).toBe("tracked");
    host.app.ontoolinput({ arguments: { path: "next.docx" } });
    host.app.ontoolresult({ structuredContent: { path: "next.docx" } });
    await answer();
    expect(columns().map(el => el.dataset.path)).toEqual(["next.docx"]);
    expect($("view-2").disabled).toBe(true);
    expect($("view-3").disabled).toBe(true);
  });
  // Review of #292 (gitar-bot): only a result's own paths open columns;
  // the call's input is no evidence that the server accepted them.
  it("opens no columns from the input alone", async () => {
    host.app.ontoolinput({ arguments: { paths } });
    host.app.ontoolresult({ content: [{ type: "text", text: "no structured result" }] });
    await settle();
    expect(host.pending.filter(p => p.request.name === "docx_preview")).toEqual([]);
    expect(columns().length).toBe(1);
    expect($("view-2").disabled).toBe(true);
  });
  it("binds each column's picture loader to its own preview and view", async () => {
    host.app.ontoolinput({ arguments: { paths } });
    host.app.ontoolresult({ structuredContent: { paths } });
    await answer();
    const mounts = host.mounts.slice(-3);
    host.pending.length = 0;
    const loading = mounts.map(m => m.pictureLoader({ id: "image1" }));
    await settle();
    expect(host.pending.map(p => p.request.arguments.path).sort()).toEqual([...paths].sort());
    for (const p of host.pending) {
      expect(p.request.arguments.sha256).toBe(p.request.arguments.path);
      expect(p.request.arguments.view).toBe("tracked");
      p.resolve({ content: [{ type: "image", mimeType: "image/png", data: "eA==" }] });
    }
    await Promise.all(loading);
  });
});
