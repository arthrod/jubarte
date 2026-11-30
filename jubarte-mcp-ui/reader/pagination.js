// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

import React from "react";
import { createRoot } from "react-dom/client";
import { flushSync } from "react-dom";
import { defaultPremirrorOptions, createLayoutInputFromOptions } from "@premirror/core";
import { createPremirror } from "@premirror/prosemirror-adapter";
import { PremirrorPageViewport, getPageLayoutGeometry } from "@premirror/react";
import { resolvePageGeometry, resolveSections } from "./page-geometry.mjs";
import { discussions, reviewPlugin, reviewKey } from "./comments.mjs";
import { EditorState } from "prosemirror-state";
import { composeWithTables, paragraphIndents } from "./table-layout.js";
import { faceFor } from "./faces.mjs";
import { resolveSpacing } from "./spacing.mjs";
import { lineBox, fontBox } from "./line-box.mjs";
const h = React.createElement;
const hidden = (marks, mode) =>
  marks.some(
    (m) =>
      m.type.name ===
      (mode === "accepted" ? "criticDeletion" : mode === "original" ? "criticInsertion" : ""),
  );
const nodeHidden = (node, mode) =>
  (node.attrs.data?.structuralChange || node.attrs.data?.referenceChange)?.kind ===
  (mode === "accepted" ? "deletion" : mode === "original" ? "insertion" : "");
/** The card's type size, in px, for a paragraph Word sizes at `fontSizePt`
 * (#102): its own size, else its style's, else Normal's, else 11pt, at 96 dpi
 * (12pt is 16px), in the body and in table cells alike. */
export function typeSize(data, _inTable, normalPt) {
  return (
    ((data.fontSizePt ??
      data.paragraphProperties?.fontSizePt ??
      data.documentStyle?.fontSizePt ??
      normalPt ??
      11) *
      4) /
    3
  );
}
/** A block's line box in px (#102): Word's height for its face, size and line rule. */
function blockLineBox(source, sizePx, spacing) {
  const line = spacing?.line,
    rule = line?.rule || "auto",
    value = rule === "auto" ? (line?.multiple ?? 1) * 240 : (line?.points ?? 0) * 20,
    box = lineBox(source, (sizePx * 3) / 4, { line: value, rule });
  return {
    advance: (box.height * 4) / 3,
    ascent: (box.ascent * 4) / 3,
    descent: (box.descent * 4) / 3,
    baseline: (box.baseline * 4) / 3,
  };
}
/** Word's list label and depth for a list paragraph, as the engine writes them
 * (`num "b."`, `level 1`): the drafter's numbering and nesting, not the
 * markdown list's position, which an interrupted list miscounts (#59). */
function wordList(data, context) {
  if (!context.list) return {};
  const p = data?.paragraphProperties || {},
    out = {};
  if (p.numbering?.kind === "numbered" && p.numbering.label) out.marker = p.numbering.label;
  if (Number.isInteger(p.level) && p.level >= 0) out.depth = p.level + 1;
  return out;
}
// A break-only directive can precede a paragraph's own ID. Keep its change
// metadata until the selected view decides whether that break survives (#134).
function paragraphPageBreaks(data) {
  const properties = (data.directives || [])
    .filter((d) => d.type === "paragraph")
    .map((d) => d.properties)
    .filter((p) => p?.pageBreak);
  return properties.length
    ? properties
    : data.paragraphProperties?.pageBreak
      ? [data.paragraphProperties]
      : [];
}
const breakVisible = (p, mode) =>
  !(mode === "accepted" && p.pageBreakChange?.change === "del") &&
  !(mode === "original" && p.pageBreakChange?.change === "ins");
export function buildSnapshot(result, mode = "tracked", geometry = resolvePageGeometry(result)) {
  const sections = resolveSections(result);
  // Section page setups are complete; an omitted setup refers to the first
  // section, not the preceding one. Flat cells have agentId; row-group cells
  // carry paragraphIds. Both name paragraphs in the same body index space.
  const gridPitchFor = (data) => {
    const id = (data.agentId ?? data.paragraphIds?.[0] ?? "").replace(/^[^.]+\./, "");
    const match = /^p(\d+)$/.exec(id);
    const index = match ? Number(match[1]) : null;
    const section =
      index == null
        ? undefined
        : sections.find((s) => index >= s.start && (s.end == null || index <= s.end));
    return (section?.geometry ?? geometry).gridPitchPt;
  };
  const blocks = [],
    footnotes = [],
    endnotes = [],
    runMap = new Map();
  let serial = 0;
  const notices = new Set();
  // A link is one control however many runs and lines draw it: its first drawn run is the
  // focus stop, named by the link's whole text (#57).
  const links = new Map();
  const visibleRefs = new Set(),
    allRefs = new Set();
  result.doc.descendants((node) => {
    if (node.type.name === "footnote_ref") allRefs.add(node.attrs.data.identifier);
  });
  result.doc.descendants((node) => {
    if (node.type.name === "footnote") return false;
    if (nodeHidden(node, mode)) return false;
    if (node.type.name === "footnote_ref") {
      const d = node.attrs.data || {};
      if (
        !(mode === "accepted" && d.criticDeletion) &&
        !(mode === "original" && d.criticInsertion) &&
        !hidden(node.firstChild?.marks || [], mode)
      )
        visibleRefs.add(d.identifier);
    }
  });
  const definitions = [],
    bodyRefs = new Set();
  result.doc.descendants((node) => {
    if (node.type.name === "footnote") {
      definitions.push(node);
      return false;
    }
    if (node.type.name === "footnote_ref") bodyRefs.add(node.attrs.data.identifier);
  });
  const reachable = new Set(bodyRefs),
    queue = [...bodyRefs],
    definitionMap = new Map(definitions.map((n) => [n.attrs.data.identifier, n]));
  while (queue.length) {
    const id = queue.shift();
    definitionMap.get(id)?.descendants((node) => {
      if (node.type.name === "footnote_ref" && !reachable.has(node.attrs.data.identifier)) {
        reachable.add(node.attrs.data.identifier);
        queue.push(node.attrs.data.identifier);
      }
    });
  }
  for (const definition of definitions)
    if (!reachable.has(definition.attrs.data.identifier))
      visibleRefs.add(definition.attrs.data.identifier);
  let expanded = true;
  const scanned = new Set();
  while (expanded) {
    expanded = false;
    for (const definition of definitions) {
      const id = definition.attrs.data.identifier;
      if (scanned.has(id) || (!visibleRefs.has(id) && allRefs.has(id))) continue;
      scanned.add(id);
      definition.descendants((node) => {
        if (nodeHidden(node, mode)) return false;
        if (node.type.name === "footnote_ref") {
          const d = node.attrs.data || {};
          if (
            !(mode === "accepted" && d.criticDeletion) &&
            !(mode === "original" && d.criticInsertion) &&
            !hidden(node.firstChild?.marks || [], mode) &&
            !visibleRefs.has(d.identifier)
          ) {
            visibleRefs.add(d.identifier);
            expanded = true;
          }
        }
      });
    }
  }
  // A break another paragraph carried onto one this view hides still breaks the page:
  // it lands on the next visible paragraph (CodeRabbit on #134).
  let carriedBreak = false;
  const make = (node, pos, context = {}) => {
    if (
      node.type.name === "footnote"
        ? allRefs.has(node.attrs.data.identifier) && !visibleRefs.has(node.attrs.data.identifier)
        : nodeHidden(node, mode)
    ) {
      const hidden = node.attrs.data || {};
      if (
        node.isTextblock &&
        (hidden.directives || []).some(
          (d) =>
            d.type === "paragraph" &&
            d.id !== hidden.agentId &&
            d.properties?.pageBreak &&
            breakVisible(d.properties, mode),
        )
      )
        carriedBreak = true;
      return;
    }
    const type = node.type.name,
      data = node.attrs.data || {};
    if (type === "footnote") {
      const start = blocks.length;
      node.forEach((child, offset) =>
        make(child, pos + 1 + offset, { ...context, note: data.identifier }),
      );
      let endnote = false;
      node.forEach((child) => {
        if (String(child.attrs?.data?.agentId || "").startsWith("endnotes.")) endnote = true;
      });
      if (endnote) {
        endnotes.push({ id: data.identifier, blocks: blocks.splice(start) });
        return;
      }
      footnotes.push({
        id: data.identifier,
        identifier: data.identifier,
        blocks: blocks.splice(start),
        pmRange: { from: pos, to: pos + node.nodeSize },
      });
      return;
    }
    if (node.isTextblock) {
      const level = /^h[1-6]$/.test(type) ? Number(type[1]) : 0;
      const fontSize =
        level && data.documentStyle?.fontSizePt
          ? (data.documentStyle.fontSizePt * 4) / 3
          : level === 1
            ? 26
            : level
              ? 20
              : type === "code_block"
                ? 13
                : typeSize(data, !!context.table, result.metadata?.styles?.Normal?.fontSizePt);
      const source = data.documentStyle?.fontFamily ?? result.metadata?.styles?.Normal?.fontFamily,
        face = faceFor(source);
      if (!face.exact && source)
        notices.add(
          `${source} is not bundled; if it is unavailable locally, the card uses ${face.bundled}, whose letters are not the same width, so lines may break where Word's do not.`,
        );
      // An exact twin is subset to Latin: other letters fall back to the system font.
      else if (source && /(?=\p{L})\P{Script=Latin}/u.test(node.textContent))
        notices.add(
          `${source} is bundled for Latin letters only; its other letters come from the system font, so lines may break where Word's do not.`,
        );
      const family =
        type === "code_block" && !data.documentStyle?.fontFamily
          ? '"JetBrains Mono", monospace'
          : face.stack;
      const spacing = resolveSpacing(
        data.paragraphProperties?.spacing ?? data.cellSpacing,
        data.documentStyle,
        result.metadata?.styles?.Normal,
        data.tableSpacing,
        gridPitchFor(data),
      );
      let line = 0;
      let current = [];
      let anchor = pos + 1;
      const pageBreaks = paragraphPageBreaks(data);
      const carried = carriedBreak;
      carriedBreak = false;
      const markerStyle = data.documentStyle || {},
        markerFont = `${markerStyle.italic ? "italic" : "normal"} ${level || markerStyle.bold ? 700 : 400} ${fontSize}px ${family}`;
      const push = () => {
        const id = `block-${pos}-${line++}`;
        blocks.push({
          id,
          type: level ? "heading" : context.quote ? "blockquote" : "paragraph",
          attrs: {
            manualPageBreakBefore:
              line === 1 &&
              !!(
                carried ||
                pageBreaks.some((p) => breakVisible(p, mode)) ||
                data.pageBreakBefore ||
                data.documentStyle?.pageBreakBefore
              ),
            pageBreakChanges:
              mode === "tracked"
                ? pageBreaks.flatMap((p) =>
                    (p.revisions || []).filter((r) => r.type === "page-break"),
                  )
                : [],
            keepWithNext: !!level || !!data.documentStyle?.keepNext,
            keepLines: !!data.documentStyle?.keepLines,
            spacing,
            markerFont,
            lineBox: blockLineBox(source, fontSize, spacing),
            paragraph: pos,
            sourceType: type,
            sourceData: data,
            context: {
              ...context,
              ...wordList(data, context),
              marker: context.itemState?.marked
                ? undefined
                : (wordList(data, context).marker ?? context.marker),
            },
            level,
            first: line === 1,
          },
          runs: current,
          pmRange: {
            from: current[0]?.pmRange.from ?? anchor,
            to: current.at(-1)?.pmRange.to ?? anchor,
          },
        });
        current = [];
      };
      // The engine prints a named, quote or list style's bold and italic inline; only headings and
      // implicit Normal paragraphs take them from the style clause (#87, #92).
      node.descendants((child, offset, parent) => {
        if (!child.isText) return;
        const marks = [...child.marks];
        if (parent?.type.name === "footnote_ref")
          for (const kind of ["criticInsertion", "criticDeletion", "criticHighlight"])
            if (parent.attrs.data?.[kind] && !marks.some((m) => m.type.name === kind))
              marks.push(
                result.schema.marks[kind].create({
                  records: parent.attrs.data.criticChanges || [],
                }),
              );
        if (
          hidden(marks, mode) ||
          (mode === "accepted" && parent?.attrs.data?.criticDeletion) ||
          (mode === "original" && parent?.attrs.data?.criticInsertion)
        )
          return;
        const start = pos + 1 + offset;
        let from = 0;
        const text = child.text;
        for (let i = 0; i <= text.length; i++) {
          if (i !== text.length && text[i] !== "\n") continue;
          const part = text.slice(from, i);
          if (part) {
            const id = `run-${serial++}`,
              style = data.documentStyle || {},
              inherits =
                !!level ||
                (data.wordStyle === "Normal" && !(data.directives || []).some((d) => d.style)),
              bold =
                !!level || (inherits && !!style.bold) || marks.some((m) => m.type.name === "bold"),
              italic = (inherits && !!style.italic) || marks.some((m) => m.type.name === "italic"),
              code = type === "code_block" || marks.some((m) => m.type.name === "code");
            const reference =
              parent?.type.name === "footnote_ref" ? parent.attrs.data.identifier : null;
            const link =
              parent?.type.name === "a"
                ? links.get(parent) ||
                  (links.set(parent, { start: start + from, name: parent.textContent }),
                  links.get(parent))
                : null;
            const shape = parent?.type.name === "image_alt" ? parent.attrs.data || {} : null,
              extent = shape?.pictureId ? result.pictures?.get(shape.pictureId) : null;
            const run = {
              id,
              text: part,
              ...(shape ? { image: true } : {}),
              ...(extent?.inline
                ? {
                    picture: {
                      id: shape.pictureId,
                      mime: shape.pictureMime,
                      widthPx: extent.widthPx,
                      heightPx: extent.heightPx,
                    },
                  }
                : {}),
              ...(reference ? { footnoteId: reference, refId: `fnref-${start + from}` } : {}),
              font: `${italic ? "italic" : "normal"} ${bold ? 700 : 400} ${code ? 13 : fontSize}px ${code && type !== "code_block" ? '"JetBrains Mono", monospace' : family}`,
              marks: { strong: bold, em: italic, code },
              pmRange: { from: start + from, to: start + i },
            };
            current.push(run);
            runMap.set(id, {
              marks,
              styleMarks: [
                style.underline && "underline",
                style.underline && /^double$/.test(style.underlineKind || "") && "underline-double",
                (style.strike || style.dstrike) && "strikethrough",
                style.dstrike && "strike-double",
              ].filter(Boolean),
              ...(parent?.type.name === "image_alt"
                ? {
                    image: true,
                    imageTitle: /^data:/i.test(parent.attrs.data?.url || "")
                      ? ""
                      : parent.attrs.data?.url || "",
                  }
                : {}),
              revisionKind: marks
                .flatMap((m) => m.attrs.records || [])
                .flatMap((r) => r.referenceIds || [])
                .map((id) => result.revisionKinds?.[id])
                .find(
                  (kind) =>
                    kind ===
                    (marks.some((m) => m.type.name === "criticInsertion") ? "moveins" : "movedel"),
                ),
              ...(reference ? { footnoteId: reference, refId: `fnref-${start + from}` } : {}),
              sourceType: type,
              context,
              sourceData: data,
              ...(link ? { linkStart: link.start, linkName: link.name } : {}),
              href:
                parent?.type.name === "a"
                  ? parent.attrs.data.url
                  : parent?.type.name === "footnote_ref"
                    ? "#fn-" + parent.attrs.data.identifier
                    : null,
            });
          }
          if (i < text.length) {
            push();
            anchor = start + i + 1;
          }
          from = i + 1;
        }
      });
      push();
      if (context.itemState) context.itemState.marked = true;
      if (!context.table && type !== "code_block")
        blocks.push({
          id: `space-${pos}`,
          type: "paragraph",
          attrs: { spacer: true },
          runs: [],
          pmRange: { from: pos + node.nodeSize - 1, to: pos + node.nodeSize - 1 },
        });
      return;
    }
    if (type === "table") {
      const table = {
        id: `table-${pos}`,
        type: "table",
        attrs: {
          sourceData: data,
          repeatHeader: data.headerRowRepeats !== false,
          columnWidths: data.columnWidthsIn,
        },
        pmRange: { from: pos, to: pos + node.nodeSize },
        rows: [],
      };
      node.forEach((row, ro, ri) => {
        if (nodeHidden(row, mode)) return;
        const rowDescriptor = {
          id: `row-${pos + 1 + ro}`,
          header: ri === 0 && data.headerRowRepeats !== false,
          cantSplit: (data.cantSplitRows || []).includes(ri),
          originalIndex: ri,
          cells: [],
        };
        row.forEach((cell, co, ci) => {
          const cellPos = pos + 1 + ro + 1 + co,
            cellData = cell.attrs.data || {},
            start = blocks.length;
          make(cell, cellPos, { ...context, table: true, row: ri, column: ci, tableId: table.id });
          const cellBlocks = blocks.splice(start);
          rowDescriptor.cells.push({
            id: `cell-${cellPos}`,
            pmRange: { from: cellPos, to: cellPos + cell.nodeSize },
            colspan: cellData.colSpan || 1,
            rowspan: cellData.rowSpan || 1,
            header: cell.type.name === "th",
            columnIndex: ci,
            mergedCovered: !!cellData.mergedCovered,
            blocks: cellBlocks,
            sourceData: cellData,
          });
        });
        table.rows.push(rowDescriptor);
      });
      for (const visibleRow of table.rows)
        for (const cell of visibleRow.cells) {
          const end = visibleRow.originalIndex + cell.rowspan;
          cell.rowspan = Math.max(
            1,
            table.rows.filter(
              (r) => r.originalIndex >= visibleRow.originalIndex && r.originalIndex < end,
            ).length,
          );
        }
      blocks.push(table);
      blocks.push({
        id: `space-table-${pos}`,
        type: "paragraph",
        attrs: { spacer: true },
        runs: [],
        pmRange: { from: pos + node.nodeSize, to: pos + node.nodeSize },
      });
      return;
    }
    if (type === "hr") {
      blocks.push({
        id: `rule-${pos}`,
        type: "paragraph",
        attrs: { rule: true, sourceData: data },
        runs: [],
        pmRange: { from: pos, to: pos + 1 },
      });
      return;
    }
    let index = 0;
    node.forEach((child, offset) => {
      const childContext = { ...context };
      if (type === "ul" || type === "ol") {
        childContext.list = true;
        childContext.itemState = { marked: false };
        childContext.marker = type === "ol" ? `${(data.start || 1) + index}.` : "•";
        childContext.depth = (context.depth || 0) + 1;
      }
      if (type === "li" && typeof data.checked === "boolean")
        childContext.marker = data.checked ? "☑" : "☐";
      if (type === "blockquote") childContext.quote = true;
      if (type === "footnote") childContext.note = data.identifier;
      make(child, pos + (type === "doc" ? 0 : 1) + offset, childContext);
      index++;
    });
  };
  make(result.doc, 0);
  // Sections (#47): a section starts at the first block holding its first paragraph.
  const paragraphOf = (b) => {
    if (b.type === "table") {
      let min = null;
      for (const r of b.rows || [])
        for (const c of r.cells || [])
          for (const x of c.blocks || []) {
            const n = paragraphOf(x);
            if (n != null && (min == null || n < min)) min = n;
          }
      return min;
    }
    const m = /^p(\d+)$/.exec(b.attrs?.sourceData?.agentId || "");
    return m ? Number(m[1]) : null;
  };
  let at = 0;
  for (const section of sections) {
    for (const w of section.geometry.warnings) notices.add(`Section ${section.id}: ${w}`);
    while (at < blocks.length && !(paragraphOf(blocks[at]) >= section.start)) at++; // A section with nothing drawn (its section-break paragraph alone) still has its page (#49).
    if (at < blocks.length) {
      const block = blocks[at],
        empty = Number.isInteger(section.end) && paragraphOf(block) > section.end;
      (block.attrs.sectionStarts ??= []).push(empty ? { ...section, empty } : section);
      if (!empty) at++;
    } else
      notices.add(
        `Section ${section.id} starts at p${section.start}, which this view does not show; its page setup is not applied.`,
      );
  }
  // Endnotes (#46): Word prints them after the last paragraph, under a short rule.
  const endnoteIds = new Set(endnotes.map((n) => String(n.id)));
  if (endnotes.length) {
    const first = endnotes[0].blocks.find((b) => b.attrs?.first);
    if (first) first.attrs.endnoteSeparator = true;
    for (const note of endnotes) blocks.push(...note.blocks);
    for (const info of runMap.values())
      if (info.footnoteId != null && endnoteIds.has(String(info.footnoteId))) info.endnote = true;
  }
  return {
    blocks,
    footnotes,
    endnoteIds,
    runMap,
    notices: [...notices],
    geometry,
    defaultFont: defaultTypography(result).defaultFont,
  };
}
export function applyListGeometry(snapshot, runtime) {
  const width =
    snapshot.geometry.page.widthPx -
    snapshot.geometry.margins.leftPx -
    snapshot.geometry.margins.rightPx;
  const all = snapshot.blocks.concat(snapshot.footnotes.flatMap((n) => n.blocks));
  const lanes = new Map();
  const font = `400 ${snapshot.defaultFont ?? defaultTypography().defaultFont}`;
  function measure(text, face = font) {
    const run = {
      id: "marker-measure",
      text,
      font: face,
      marks: {},
      pmRange: { from: 0, to: text.length },
    };
    return (
      runtime.measureSnapshot({
        blocks: [
          { id: "marker-measure", type: "paragraph", attrs: {}, runs: [run], pmRange: run.pmRange },
        ],
      }).measuredRuns[run.id]?.widthPx || text.length * 9
    );
  }
  for (const block of all) {
    const c = block.attrs?.context;
    if (!c?.list) continue;
    const depth = c.depth || 1;
    lanes.set(depth, Math.max(lanes.get(depth) || 18, c.marker ? measure(c.marker) : 18));
  }
  // A list paragraph with direct or style indents sits where Word puts it (#138): the label at left + first-line
  // (or - hanging), in the paragraph's font; the first line's text at the hanging indent when the label ends
  // before it, else at the next default tab stop (0.5in) past the label; the following lines at left.
  const TAB = 48,
    nextTab = (x) => (Math.floor(x / TAB + 1e-6) + 1) * TAB;
  for (const block of all) {
    const c = block.attrs?.context;
    if (!c?.list) continue;
    const own = paragraphIndents(block.attrs?.sourceData);
    if (!["left", "first-line", "hanging"].some((k) => Number.isFinite(own[k]))) continue;
    const px = (v) => (Number.isFinite(v) ? v * 96 : 0),
      left = px(own.left),
      start = left + px(own["first-line"]) - px(own.hanging),
      face = block.attrs.markerFont || font,
      label = c.marker ? measure(c.marker, face) : 0,
      end = start + label;
    const first = px(own.hanging) > 0 && end < left ? left : nextTab(end);
    block.attrs.indentPx = 0;
    block.attrs.listIndent = { first, rest: left, right: px(own.right) };
    block.attrs.markerGeometry = {
      left: start,
      width: label,
      font: face,
      scale: 1,
      textLeft: first,
      word: true,
    };
  }
  for (const block of all) {
    const c = block.attrs?.context;
    if (!c?.list || block.attrs.listIndent) continue;
    const depth = c.depth || 1,
      raw = lanes.get(depth) || 18;
    const left = Math.min((depth - 1) * 24, Math.max(0, width - 64));
    const lane = Math.min(raw, Math.max(12, width - left - 32));
    const indent = Math.min(width - 24, left + lane + 9);
    block.attrs.indentPx = indent;
    block.attrs.markerGeometry = {
      left,
      width: lane,
      font,
      scale: Math.min(1, lane / raw),
      textLeft: indent,
    };
  }
  return snapshot;
}
/** The composer's default font and line, from the document's Normal style:
 * its family and size, or Word's Calibri 11pt where it names none. A run
 * without a font of its own, and a list marker measured without one, take
 * these (gitar on arthrod/jubarte#105: both used to read Source Serif). */
export function defaultTypography(result) {
  const normal = result?.metadata?.styles?.Normal;
  const sizePt = Number.isFinite(normal?.fontSizePt) && normal.fontSizePt > 0 ? normal.fontSizePt : 11;
  const px = (sizePt * 4) / 3;
  return {
    defaultFont: `${px}px ${faceFor(normal?.fontFamily).stack}`,
    defaultLineHeightPx: (lineBox(normal?.fontFamily, sizePt).height * 4) / 3,
  };
}
export function composeDocument(
  result,
  { mode = "tracked", geometry = resolvePageGeometry(result) } = {},
) {
  const snapshot = buildSnapshot(result, mode, geometry);
  const options = defaultPremirrorOptions({
    page: geometry.page,
    margins: geometry.margins,
    typography: defaultTypography(result),
    policies: {
      widowLinesMin: 2,
      orphanLinesMin: 2,
      keepWithNextEnabled: true,
      minSlotWidthPx: 48,
    },
  });
  const runtime = createPremirror(options);
  applyListGeometry(snapshot, runtime);
  const tableResult = composeWithTables(snapshot, runtime, createLayoutInputFromOptions(options));
  const { layout, fallback } = tableResult;
  const warnings = [
    ...geometry.warnings,
    ...snapshot.notices,
    ...(tableResult.diagnostics || []).map((d) => (typeof d === "string" ? d : d.message)),
  ];
  if (fallback)
    warnings.push(
      "Precise font measurement is unavailable; approximate character widths are being used.",
    );
  if (
    Object.keys(result.metadata.headers || {}).length ||
    Object.keys(result.metadata.footers || {}).length
  )
    warnings.push(
      "Source headers and footers are retained as metadata. Page labels here are reader navigation only.",
    );
  return {
    layout,
    snapshot,
    runtime,
    options,
    geometry,
    warnings,
    fallback,
    tableFragments: tableResult.tableFragments,
    tableDiagnostics: tableResult.diagnostics,
    footnoteFragments: tableResult.footnoteFragments || [],
    footnoteBands: tableResult.footnoteBands || [],
  };
}
// Every drawn piece of a focused link shows the focus, not only the one that holds it (#57).
function linkFocus(anchor, on) {
  const key = anchor.getAttribute("data-link");
  for (const a of anchor.closest(".paged-content")?.querySelectorAll(`a[data-link="${key}"]`) || [])
    a.classList.toggle("link-focus", on);
}
/** A list marker's top and line height, so it shares its line's baseline (#102, 4c). */
function markerBox(font, box) {
  const glyphs = fontBox(font);
  if (!glyphs || box?.baseline == null) return { lineHeight: "29px" };
  return { top: box.baseline - glyphs.ascent, lineHeight: `${glyphs.ascent + glyphs.descent}px` };
}
// The card fetches a picture's bytes when its page is drawn (#95); the host sets the
// loader, which returns a data: URL or null. Until then the box holds the alt text.
let pictureLoader = null;
const PictureLoaderContext = React.createContext(null);
export function setPictureLoader(load) {
  pictureLoader = load;
}
function Picture({ picture, alt, props }) {
  const loadPicture = React.useContext(PictureLoaderContext) ?? pictureLoader;
  const [src, setSrc] = React.useState(null);
  React.useEffect(() => {
    if (!picture.mime || !loadPicture) return;
    let live = true;
    Promise.resolve(loadPicture(picture)).then(
      (url) => {
        if (live && url) setSrc(url);
      },
      () => {},
    );
    return () => {
      live = false;
    };
  }, [picture.id, picture.mime, loadPicture]);
  return h(
    "span",
    { ...props, className: props.className + (src ? " loaded" : "") },
    src
      ? h("img", {
          src,
          alt,
          draggable: false,
          style: { display: "block", width: "100%", height: "100%" },
        })
      : h("span", { className: "paged-picture-alt" }, alt),
  );
}
// A run a comment covers opens its discussion, by mouse or keyboard; a picture keeps that too (#122).
function anchorProps(info, onSelect) {
  const ids = [
    ...new Set(
      (info?.marks || []).flatMap((m) =>
        m.type.name === "commentAnchor" ? m.attrs.ids || [] : [],
      ),
    ),
  ];
  if (!ids.length) return {};
  return {
    "data-discussions": ids.join("|"),
    tabIndex: 0,
    role: "button",
    "aria-label": "Open discussion",
    onClick: (e) => {
      if (e.target !== e.currentTarget && e.target.closest?.("a")) return;
      onSelect(ids[0]);
    },
    onKeyDown: (e) => {
      if (e.target !== e.currentTarget) return;
      if (e.key === "Enter" || e.key === " ") {
        e.preventDefault();
        onSelect(ids[0]);
      }
    },
  };
}
function renderRun(run, info, onSelect, repeated = false) {
  if (run.picture?.drawHeight != null) {
    const names = (info?.marks || []).map((m) => m.type.name);
    return h(Picture, {
      key: run.runId + "-" + run.pmRange.from,
      picture: run.picture,
      alt: run.text,
      props: {
        ...anchorProps(info, onSelect),
        className: ["premirror-run", "paged-picture", info?.revisionKind || "", ...names].join(" "),
        "data-pm-from": run.pmRange.from,
        "data-pm-to": run.pmRange.to,
        title: [
          info?.imageTitle,
          (info?.marks || [])
            .flatMap((m) => m.attrs.records || [])
            .map((r) => [r.kind, r.author, r.referenceId].filter(Boolean).join(" · "))
            .join(", "),
        ]
          .filter(Boolean)
          .join(" — "),
        style: {
          position: "absolute",
          left: run.x,
          top: run.top ?? 0,
          width: run.picture.drawWidth,
          height: run.picture.drawHeight,
        },
      },
    });
  }
  const props = {
    className: [
      "premirror-run",
      info?.revisionKind || "",
      info?.image ? "paged-image" : "",
      ...(info?.marks || []).map((m) =>
        m.attrs?.color ? m.type.name + " hl-" + m.attrs.color : m.type.name,
      ),
      ...(info?.styleMarks || []),
    ].join(" "),
    dir: run.dir,
    "data-pm-from": run.pmRange.from,
    "data-pm-to": run.pmRange.to,
    title: [
      info?.imageTitle,
      (info?.marks || [])
        .flatMap((m) => m.attrs.records || [])
        .map((r) => [r.kind, r.author, r.referenceId].filter(Boolean).join(" · "))
        .join(", "),
    ]
      .filter(Boolean)
      .join(" — "),
    style: {
      position: "absolute",
      left: run.x,
      top: run.top ?? 0,
      font: run.font,
      lineHeight: run.boxHeight != null ? `${run.boxHeight}px` : "29px",
      whiteSpace: "pre",
      ...(run.wordSpacing ? { wordSpacing: `${run.wordSpacing}px` } : {}),
    },
  };
  Object.assign(props, anchorProps(info, onSelect));
  const names = info?.marks?.map((m) => m.type.name) || [];
  let content = run.text;
  if (info?.href) {
    const extra =
      info.linkStart == null
        ? {}
        : !repeated && run.pmRange.from === info.linkStart
          ? {
              ...(info.linkName !== run.text ? { "aria-label": info.linkName } : {}),
              onFocus: (e) => linkFocus(e.currentTarget, true),
              onBlur: (e) => linkFocus(e.currentTarget, false),
            }
          : { tabIndex: -1, "aria-hidden": "true" };
    extra["data-link"] = info.linkStart;
    content = h(
      "a",
      {
        ...extra,
        id:
          !repeated && info.refId && run.pmRange.from === Number(info.refId.slice(6))
            ? "paged-" + info.refId
            : undefined,
        href: info.href.startsWith("#") ? "#paged-" + info.href.slice(1) : info.href,
        rel: "noopener noreferrer",
      },
      content,
    );
  }
  if (info?.footnoteId || names.includes("superscript")) content = h("sup", null, content);
  if (names.includes("subscript")) content = h("sub", null, content);
  return h("span", { ...props, key: run.runId + "-" + run.pmRange.from }, content);
}
function renderTables(composed, geometry, snapshot, onSelect, taken = new Set()) {
  const cellAliases = new Map(
    snapshot.blocks
      .filter((b) => b.type === "table")
      .flatMap((t) =>
        t.rows.flatMap((r) =>
          r.cells.map((c) => [
            c.id,
            [
              ...(c.sourceData?.aliases || []),
              ...c.blocks.flatMap((b) => b.attrs?.sourceData?.aliases || []),
            ],
          ]),
        ),
      ),
  );
  const canonicalHeaders = new Map();
  for (const [fi, fragment] of (composed.tableFragments || []).entries()) {
    if (!canonicalHeaders.has(fragment.tableId) && fragment.cells.some((c) => c.header))
      canonicalHeaders.set(
        fragment.tableId,
        fragment.cells
          .filter((c) => c.header)
          .map((cell) => ({ cell, id: `paged-header-${fi}-${cell.cellId}` })),
      );
  }
  return (composed.tableFragments || []).map((fragment, fi) => {
    const headerRefs = fragment.cells.some((c) => c.header)
      ? fragment.cells
          .filter((c) => c.header)
          .map((cell) => ({ cell, id: `paged-header-${fi}-${cell.cellId}` }))
      : canonicalHeaders.get(fragment.tableId) || [];
    const page = geometry.pagePlacements[fragment.pageIndex],
      frame = composed.layout.pages[fragment.pageIndex].frames[fragment.frameIndex || 0];
    const rows = fragment.rows || [];
    const renderRow = (row) =>
      h(
        "tr",
        {
          key: `${row.rowIndex}-${row.y}`,
          style: { height: row.height },
          "data-row-index": row.rowIndex,
          "data-repeated": row.repeated ? "true" : undefined,
        },
        ...fragment.cells
          .filter((cell) => cell.rowIndex === row.rowIndex && !!cell.repeated === !!row.repeated)
          .map((cell) => {
            const tag = cell.header ? "th" : "td";
            return h(
              tag,
              {
                key: cell.cellId + "-" + cell.y,
                colSpan: cell.colspan,
                rowSpan: cell.rowspan,
                scope: cell.header && cell.colspan === 1 ? "col" : undefined,
                id: cell.header ? `paged-header-${fi}-${cell.cellId}` : undefined,
                headers: !cell.header
                  ? headerRefs
                      .filter(
                        (ref) =>
                          ref.cell.columnIndex < cell.columnIndex + cell.colspan &&
                          ref.cell.columnIndex + ref.cell.colspan > cell.columnIndex,
                      )
                      .map((ref) => ref.id)
                      .join(" ")
                  : undefined,
                "data-cell-id": cell.cellId,
                "data-pm-from": cell.pmRange.from,
                "data-pm-to": cell.pmRange.to,
                "data-repeated": cell.repeated ? "true" : undefined,
                "data-continued-before": cell.continuedBefore ? "true" : undefined,
                "data-continued-after": cell.continuedAfter ? "true" : undefined,
                style: {
                  height: cell.height,
                  position: "relative",
                  padding: 0,
                  verticalAlign: "top",
                },
              },
              h(
                "div",
                {
                  className: "paged-grid-cell-content",
                  style: { position: "absolute", left: 0, top: 0, right: 0, height: cell.height },
                },
                ...(cell.repeated || cell.continuedBefore
                  ? []
                  : aliasEls(cellAliases.get(cell.cellId), taken)),
                ...cell.lines.map((line, li) =>
                  h(
                    "div",
                    {
                      key: li,
                      className: "paged-line",
                      style: {
                        position: "absolute",
                        left: 0,
                        top: line.y,
                        height: line.height || 29,
                        width: "100%",
                      },
                    },
                    ...line.runs.map((run) =>
                      renderRun(run, snapshot.runMap.get(run.runId), onSelect, cell.repeated),
                    ),
                  ),
                ),
              ),
            );
          }),
      );
    return h(
      "table",
      {
        key: fragment.tableId + "-" + fi,
        className: "paged-grid-table",
        "data-table-id": fragment.tableId,
        "data-page-index": fragment.pageIndex,
        "data-fragment-index": fi,
        style: {
          position: "absolute",
          left: frame.bounds.x + fragment.x,
          top: page.top + frame.bounds.y + fragment.y,
          width: fragment.width,
          height: fragment.height,
          tableLayout: "fixed",
          borderCollapse: "collapse",
        },
      },
      h(
        "caption",
        { className: "sr-only" },
        `Document table${fi ? " (continued where applicable)" : ""}`,
      ),
      h(
        "colgroup",
        null,
        ...fragment.columnWidths.map((w, i) => h("col", { key: i, style: { width: w } })),
      ),
      rows.some((r) => r.header)
        ? h("thead", null, ...rows.filter((r) => r.header).map(renderRow))
        : null,
      h("tbody", null, ...rows.filter((r) => !r.header).map(renderRow)),
    );
  });
}
// Screen readers, find and copy follow the DOM: a table fragment or a footnote
// is mounted where the page draws it, between the blocks around it (#33, #35). Both carry
// their top in the stacked pages' coordinates; a tie keeps the paragraph first.
// A block's <a id> bookmarks as empty link targets, each id mounted once (#37, #38).
const aliasEls = (aliases, taken) =>
  (aliases || [])
    .filter((a) => !taken.has(a) && taken.add(a))
    .map((a) =>
      h("span", {
        key: "alias-" + a,
        id: "paged-" + a,
        className: "paged-alias",
        "aria-hidden": true,
      }),
    );
function inReadingOrder(...groups) {
  return groups
    .flat()
    .map((el, i) => ({ el, i }))
    .sort((a, b) => a.el.props.style.top - b.el.props.style.top || a.i - b.i)
    .map((x) => x.el);
}
function renderPageBreakChanges(changes) {
  if (!changes?.length) return null;
  const label = changes
    .map(
      (change) =>
        `Page break ${change.change === "ins" ? "inserted" : "deleted"} · ${change.tags.map((tag) => tag.raw).join("; ")}`,
    )
    .join(" / ");
  return h(
    "span",
    {
      className: "paged-page-break-change",
      title: label,
      style: {
        position: "absolute",
        top: -20,
        maxWidth: "100%",
        whiteSpace: "nowrap",
        overflow: "hidden",
        textOverflow: "ellipsis",
        font: "12px var(--sans, sans-serif)",
        lineHeight: "16px",
        color: "var(--muted)",
      },
    },
    label,
  );
}
function PagedDocument({ result, composed, onSelect }) {
  const { layout, snapshot } = composed;
  const geom = getPageLayoutGeometry(layout),
    blocks = new Map(
      [...snapshot.blocks, ...snapshot.footnotes.flatMap((n) => n.blocks)].map((b) => [b.id, b]),
    );
  const threadList = discussions(result);
  const state = EditorState.create({ doc: result.doc, plugins: [reviewPlugin(result, () => {})] });
  const widgets = reviewKey.getState(state).find();
  const placed = [];
  const fragmentEls = [];
  const firstIds = new Set(),
    anchorIds = new Set();
  layout.pages.forEach((page, pi) => {
    const pp = geom.pagePlacements[pi];
    for (const frame of page.frames)
      for (const fragment of frame.fragments) {
        if (fragment.footnote) continue;
        if (fragment.tableCell) {
          if (!fragment.repeated)
            for (const line of fragment.lines)
              placed.push({
                line,
                page: pi,
                left: frame.bounds.x,
                top: pp.top + frame.bounds.y + line.y,
              });
          continue;
        }
        const b = blocks.get(fragment.blockId),
          data = b?.attrs.sourceData || {},
          context = b?.attrs.context || {};
        const top = pp.top + frame.bounds.y;
        const first = !firstIds.has(fragment.blockId);
        firstIds.add(fragment.blockId);
        let id =
          first && b?.attrs.first
            ? data.anchor || (context.note ? "fn-" + context.note : undefined)
            : undefined;
        if (id) {
          if (anchorIds.has(id)) id = undefined;
          else anchorIds.add(id);
        }
        fragmentEls.push(
          h(
            "div",
            {
              key: fragment.blockId + "-" + fragment.fragmentIndex,
              id: id ? "paged-" + id : undefined,
              className:
                "paged-block " +
                (b?.attrs.spacer ? "paged-spacer" : "") +
                (context.table ? " paged-table-cell" : ""),
              role: b?.attrs.level ? "heading" : undefined,
              "aria-level": b?.attrs.level || undefined,
              "data-source": data.sourceRange?.sourceStart,
              "data-block-id": fragment.blockId,
              style: {
                position: "absolute",
                top: top + (fragment.lines[0]?.y || 0),
                left: frame.bounds.x,
                width: frame.bounds.width,
                height: fragment.lines.reduce((h, l) => h + (l.advance ?? 29), 0),
              },
            },
            ...(first && b?.attrs.first ? aliasEls(data.aliases, anchorIds) : []),
            first && b?.attrs.first ? renderPageBreakChanges(b.attrs.pageBreakChanges) : null,
            first && b?.attrs.first && context.list && context.marker
              ? h(
                  "span",
                  {
                    className: "paged-marker",
                    "data-marker-left": b.attrs.markerGeometry?.left,
                    "data-marker-width": b.attrs.markerGeometry?.width,
                    style: {
                      left: (b.attrs.markerGeometry?.left || 0) + (fragment.offsetX || 0),
                      width: b.attrs.markerGeometry?.width || 18,
                      font: b.attrs.markerGeometry?.font,
                      ...markerBox(b.attrs.markerGeometry?.font, b.attrs.lineBox),
                      textAlign: b.attrs.markerGeometry?.word ? "left" : "right",
                      transform: `scaleX(${b.attrs.markerGeometry?.scale || 1})`,
                      transformOrigin: "right center",
                    },
                  },
                  context.marker,
                )
              : null,

            first && b?.attrs.first && context.note
              ? h("span", { className: "paged-note-label" }, `[${context.note}]`)
              : null,
            first && b?.attrs.endnoteSeparator
              ? h("span", {
                  className: "paged-footnote-separator paged-endnote-separator",
                  "aria-hidden": "true",
                  style: { left: 0, top: -9 },
                })
              : null,
            b?.attrs.rule ? h("hr", { style: { marginTop: 14 } }) : null,
            ...fragment.lines.map((line, li) => {
              placed.push({ line, page: pi, left: frame.bounds.x, top: top + line.y });
              return h(
                "div",
                {
                  key: li,
                  className: "paged-line",
                  style: {
                    position: "absolute",
                    left: 0,
                    top: line.y - (fragment.lines[0]?.y || 0),
                    width: "100%",
                    height: line.advance ?? 29,
                  },
                },
                ...line.runs.map((run) => renderRun(run, snapshot.runMap.get(run.runId), onSelect)),
              );
            }),
          ),
        );
      }
  });
  const noteFirst = new Set(),
    noteLineFirst = new Set();
  const noteEls = (composed.footnoteFragments || []).map((fragment, i) => {
    const pp = geom.pagePlacements[fragment.pageIndex],
      frame = layout.pages[fragment.pageIndex].frames[fragment.frameIndex || 0],
      key = fragment.footnoteId || fragment.identifier,
      first = !noteFirst.has(key);
    noteFirst.add(key);
    const ref = snapshot.blocks
      .flatMap((b) =>
        b.type === "table"
          ? b.rows.flatMap((r) => r.cells.flatMap((c) => c.blocks.flatMap((b) => b.runs)))
          : b.runs || [],
      )
      .find((r) => r.footnoteId === key);
    return h(
      "section",
      {
        key: `note-${i}`,
        id: first ? "paged-fn-" + key : undefined,
        className: "paged-footnote",
        "data-footnote-id": key,
        "data-page-index": fragment.pageIndex,
        "aria-label": `Footnote ${key}${fragment.continuedBefore ? " continued" : ""}`,
        style: {
          position: "absolute",
          left: frame.bounds.x + (fragment.x || 0),
          top: pp.top + frame.bounds.y + fragment.y,
          width: fragment.width,
          height: fragment.height,
        },
      },
      h(
        "span",
        { className: "paged-footnote-label" },
        `${key}${fragment.continuedBefore ? " (continued)" : ""}${fragment.orphan ? " · unreferenced" : ""}`,
      ),
      ref && first
        ? h(
            "a",
            {
              className: "paged-footnote-backlink",
              href: "#paged-" + ref.refId,
              "aria-label": `Back to footnote ${key} reference`,
            },
            "↩",
          )
        : null,
      ...fragment.lines.map((line, li) => {
        const b = blocks.get(line.blockId),
          firstLine = !noteLineFirst.has(line.blockId);
        noteLineFirst.add(line.blockId);
        const mg = b?.attrs.markerGeometry,
          context = b?.attrs.context;
        placed.push({
          line,
          page: fragment.pageIndex,
          left: frame.bounds.x,
          top: pp.top + frame.bounds.y + fragment.y + line.y,
        });
        return h(
          "div",
          {
            key: li,
            className: "paged-line",
            id:
              firstLine && b?.attrs.sourceData?.anchor
                ? "paged-" + b.attrs.sourceData.anchor
                : undefined,
            style: {
              position: "absolute",
              left: 0,
              top: line.y,
              height: line.advance ?? 29,
              width: "100%",
            },
          },
          ...(firstLine ? aliasEls(b?.attrs.sourceData?.aliases, anchorIds) : []),
          firstLine && b?.attrs.first && context?.marker
            ? h(
                "span",
                {
                  className: "paged-marker",
                  style: {
                    left: mg?.left || 0,
                    width: mg?.width || 18,
                    font: mg?.font,
                    ...markerBox(mg?.font, b?.attrs?.lineBox),
                    textAlign: mg?.word ? "left" : "right",
                    transform: `scaleX(${mg?.scale || 1})`,
                    transformOrigin: "right center",
                  },
                },
                context.marker,
              )
            : null,
          ...line.runs.map((run) => renderRun(run, snapshot.runMap.get(run.runId), onSelect)),
        );
      }),
    );
  });
  const noteSeparators = (composed.footnoteBands || []).map((band, i) => {
    const pp = geom.pagePlacements[band.pageIndex],
      frame = layout.pages[band.pageIndex].frames[band.frameIndex || 0];
    return h("div", {
      key: "note-separator-" + i,
      className: "paged-footnote-separator",
      "aria-hidden": true,
      style: { left: frame.bounds.x + (band.x || 0), top: pp.top + frame.bounds.y + band.y },
    });
  });
  const marginGuides = layout.pages.map((page, i) =>
    h("div", {
      key: "margin-" + i,
      className: "page-margin-guide",
      "aria-hidden": true,
      "data-page-index": i,
      style: {
        left: (page.margins || composed.geometry.margins).leftPx,
        top: geom.pagePlacements[i].top + (page.margins || composed.geometry.margins).topPx,
        width:
          page.spec.widthPx -
          (page.margins || composed.geometry.margins).leftPx -
          (page.margins || composed.geometry.margins).rightPx,
        height:
          page.spec.heightPx -
          (page.margins || composed.geometry.margins).topPx -
          (page.margins || composed.geometry.margins).bottomPx,
      },
    }),
  );
  const markerGroups = new Map(),
    drawn = placed.filter((x) => x.line.runs?.length);
  for (const widget of widgets) {
    const d = threadList.find((t) => t.id === widget.spec.key);
    if (!d) continue;
    const found =
      drawn.find((x) => x.line.pmRange.from <= widget.from && widget.from <= x.line.pmRange.to) ||
      drawn.reduce(
        (a, x) =>
          x.line.pmRange.from <= widget.from && (!a || x.line.pmRange.from >= a.line.pmRange.from)
            ? x
            : a,
        null,
      ) ||
      placed.find((x) => x.line.pmRange.from >= widget.from) ||
      placed.at(-1);
    if (!found) continue;
    const key = `${found.page}:${found.top}`;
    if (!markerGroups.has(key)) markerGroups.set(key, { found, threads: [] });
    markerGroups.get(key).threads.push(d);
  }
  const commentEls = [...markerGroups.entries()].map(([key, { found, threads }]) => {
    const style = {
      position: "absolute",
      top: found.top + 5,
      left: ((p) =>
        Math.min(
          p.spec.widthPx - 38,
          p.spec.widthPx - (p.margins || composed.geometry.margins).rightPx + 10,
        ))(composed.layout.pages[found.page] || { spec: composed.geometry.page }),
    };
    const button = (d) =>
      h(
        "button",
        {
          key: d.id,
          className: "comment-point paged-comment" + (d.resolved ? " resolved" : ""),
          "data-discussion": d.id,
          title: d.root.text,
          "aria-label": `Open discussion ${d.index}${d.resolved ? " (resolved)" : ""}: ${d.root.text}`,
          onClick: (e) => {
            e.currentTarget.closest("details")?.removeAttribute("open");
            onSelect(d.id);
          },
        },
        String(d.index),
      );
    if (threads.length === 1) return h("span", { key, style }, button(threads[0]));
    return h(
      "details",
      {
        key,
        className: "paged-comment-group",
        style,
        "data-discussions": threads.map((t) => t.id).join("|"),
      },
      h(
        "summary",
        { "aria-label": `${threads.length} discussions on this line` },
        String(threads.length),
      ),
      h(
        "div",
        { className: "paged-comment-menu" },
        ...threads.map((d) => h("div", { key: d.id }, button(d), h("span", null, d.root.text))),
      ),
    );
  });

  const labels = layout.pages.map((page, i) =>
    h(
      "div",
      {
        key: "page-" + i,
        className: "paged-page-label",
        style: {
          position: "absolute",
          left: (page.margins || composed.geometry.margins).leftPx,
          top: geom.pagePlacements[i].top + page.spec.heightPx - 35,
          width:
            page.spec.widthPx -
            (page.margins || composed.geometry.margins).leftPx -
            (page.margins || composed.geometry.margins).rightPx,
        },
      },
      h("span", null, page.label || composed.geometry.label),
      h("span", null, `${i + 1} / ${layout.pages.length}`),
    ),
  );
  return h(PremirrorPageViewport, {
    layout,
    pageLayoutMode: "single",
    editorLayer: h(
      "div",
      {
        className: "paged-content",
        role: "document",
        "aria-label": "Premirror paginated document",
      },
      ...inReadingOrder(
        fragmentEls,
        renderTables(composed, geom, snapshot, onSelect, anchorIds),
        noteEls,
      ),
      ...noteSeparators,
      ...commentEls,
      ...labels,
      ...marginGuides,
    ),
  });
}
export function mountPagination(
  container,
  result,
  { mode = "tracked", onSelect = () => {}, onLayout = () => {}, pictureLoader: loadPicture = null } = {},
) {
  const composed = composeDocument(result, { mode });
  const root = createRoot(container);
  flushSync(() => root.render(h(PictureLoaderContext.Provider, { value: loadPicture }, h(PagedDocument, { result, composed, onSelect }))));
  onLayout(composed);
  return { composed, destroy: () => root.unmount() };
}
