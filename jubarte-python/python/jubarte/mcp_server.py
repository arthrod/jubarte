# SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
#
# SPDX-License-Identifier: Apache-2.0

"""``jubarte-mcp``: the Document facade as MCP tools over stdio.

Every path argument must resolve under ``--root`` (default: the current
directory); outputs are files under it, and their paths are returned, never
their bytes. No tool replaces an existing file unless ``overwrite`` is true.
Install with ``pip install 'jubarte-docx[mcp]'`` or run with
``uvx --from 'jubarte-docx[mcp]' jubarte-mcp --root .``.
"""

from __future__ import annotations

import argparse
import contextlib
import json
import os
import re
import stat
import sys
import zipfile
from collections.abc import Generator, Sequence
from dataclasses import asdict
from datetime import datetime, timezone
from importlib import resources
from io import BytesIO
from pathlib import Path
from typing import Any, Literal
from urllib.parse import unquote
from xml.etree import ElementTree

try:
    from mcp.server import MCPServer
    from mcp.server.mcpserver.exceptions import ToolError
    from mcp.types import CallToolResult, TextContent, ToolAnnotations
except ImportError as exc:  # pragma: no cover - exercised only without the extra
    raise ImportError("jubarte-mcp needs the MCP SDK: pip install 'jubarte-docx[mcp]'") from exc

from ._native import JubarteError, __version__
from .document import Document, EditPlanError, capabilities
from .models import CompareOptions

INSTRUCTIONS = (
    "jubarte reads and edits Word .docx files under the server root. "
    "Read first: docx_text gives the agent view: Markdown with a <!-- pN --> "
    "id line before each paragraph, revisions and comments with their ids. "
    "Edit with docx_edit: a JSON plan of exact, anchored operations; it writes "
    "a clean copy and a Word redline under out_dir and refuses the whole plan "
    "if any anchor fails. Check results with docx_render (PNG pages) and "
    "docx_changes. Every path must be under the server root; outputs never "
    "replace existing files unless overwrite is true.\n\n"
    "Other tools: docx_inspect (paragraph ids, styles, limitations), "
    "docx_compare (two files into a tracked-changes redline), docx_accept and "
    "docx_reject (resolve tracked changes by id, author or kind), "
    "docx_capabilities (what this build supports), docx_validate, "
    "docx_comments and docx_audit (available when the engine build has them). "
    "docx_view shows a document, or lists the root's documents, in hosts that "
    "draw MCP Apps."
)

_READ = ToolAnnotations(read_only_hint=True, destructive_hint=False, idempotent_hint=True, open_world_hint=False)
_WRITE = ToolAnnotations(read_only_hint=False, destructive_hint=False, idempotent_hint=False, open_world_hint=False)
_RESOLVE_ACTIONS = frozenset({"accept", "reject"})
_PLAN_LIMIT = 1024 * 1024

# The MCP Apps card (SEP-1865): one self-contained HTML file built by
# jubarte-mcp-ui into this package. Hosts that draw MCP Apps show it for the
# tools whose `_meta.ui.resourceUri` names it; others ignore the metadata and
# read the tools' text as before.
UI_URI = "ui://jubarte/document.html"
UI_MIME = "text/html;profile=mcp-app"
_CARD = {"ui": {"resourceUri": UI_URI}}
# Tools that write: a view never calls them, only the model (#5, R1).
_MODEL_ONLY = {"ui": {"visibility": ["model"]}}
_CARD_MODEL_ONLY = {"ui": {"resourceUri": UI_URI, "visibility": ["model"]}}
# docx_preview is the card's own read; hosts hide it from the model.
_APP_ONLY = {"ui": {"visibility": ["app"]}}
# Antigravity also offers docx_view as a side-panel tab and a full page; a
# manual launch passes `{}`, which lists the root's documents.
_VIEW_META = {
    "ui": {"resourceUri": UI_URI},
    "com.google.antigravity/ui": {"entrypoints": ["aux_pane", "global"], "title": "Jubarte"},
}
# The serialized UTF-8 JSON of one preview; hosts persist tool results of a
# few MiB at most.
_PREVIEW_LIMIT = 2 * 1024 * 1024
# Admission budgets, independent of the serialized response limit: inspect
# ZIP metadata before any engine operation, then rebuild the package in
# memory with every non-XML part replaced by a tiny stand-in of the same
# name (a 1x1 PNG for image-typed parts, empty bytes for other binaries
# over 1 MiB; small non-image binaries are kept). Content is sniffed first
# and the declared type second: a part counts as XML when its bytes look
# like XML (optional BOM or whitespace, then `<`) or its content type
# names XML. Content types and relationships are kept, so the engine still
# sees each picture (as a 1x1 stand-in) and the picture placeholders keep
# working.
# What is still really read is bounded: the compressed size, the entry
# count, the declared size of the XML parts, and the total declared size
# of the binary parts (at a high ceiling: they are only streamed to sniff
# their first bytes, never inflated whole).
# The engine still validates the package itself.
_PREVIEW_COMPRESSED_LIMIT = 64 * 1024 * 1024
_PREVIEW_XML_LIMIT = 32 * 1024 * 1024
_PREVIEW_BINARY_LIMIT = 1024 * 1024 * 1024
_PREVIEW_ENTRIES = 4096
# docx_audit scales with its XML input on ordinary multi-paragraph prose
# (~0.6 s per MiB of XML: 1 MiB audits in 0.6 s, 2 MiB in 1.3 s,
# 4 MiB in 2.6 s; every present corpus document audits in under 0.1 s).
# Its budget admits every present corpus document (largest XML total
# 590,892 bytes) while answering within about 10 s. Single-paragraph
# megabytes are refused by the paragraph guard below, not by this budget.
_AUDIT_XML_LIMIT = 1024 * 1024
# A single paragraph costs super-linear layout time with word-like text
# (measured via the MCP tools: 16 KiB 0.1 s, 32 KiB 0.2 s, 64 KiB 0.7 s,
# 128 KiB 2.4 s, 256 KiB 9.7 s for docx_text, with docx_preview and
# docx_audit the same within noise; 1 MiB exceeds 60 s). Until the engine
# is fixed (issue #189), admission refuses any story part whose largest
# `<w:p>…</w:p>` byte span exceeds this. The scan is bytes only, no DOM.
_PARA_LIMIT = 128 * 1024
# docx_text's page markers come from the full page-layout pass, whose cost
# grows with the XML input. Measured on ordinary multi-paragraph prose
# (500-word paragraphs): 1.0 MiB of XML reads in 1.1 s with markers and
# 0.9 s without; 1.6 MiB in 1.5 s with markers and 1.4 s without. Above
# this XML size docx_text reads with page_markers=False and says so in
# its answer, instead of refusing: text without page markers stays
# readable up to the XML budget. (Single-paragraph megabytes cost
# minutes with or without markers -- 683 KiB in one paragraph took
# 55 s unmarked and 53 s marked -- so the big-text tests use ordinary
# multi-paragraph documents.)
_TEXT_PAGE_MARKER_LIMIT = 8 * 1024 * 1024
# docx_inspect's serialized JSON for a normal picture fixture is 170 KiB;
# bound it well above that but far below a whole-document dump.
_INSPECT_LIMIT = 1024 * 1024
# A picture's reference definition as the engine writes it. The card draws a
# picture as a chip whose tooltip is this address, so it is sent its type and
# size, not its bytes (a document's pictures can pass the limit alone).
_IMAGE_DEFINITION = re.compile(r"^(\[[^\]\n]+\]: )<data:([\w.+-]+/[\w.+-]+);base64,([A-Za-z0-9+/=]*)>", re.M)
_FENCE = re.compile(r"^ {0,3}(`{3,}|~{3,})(.*)$")


class _PreviewXmlBuilder(ElementTree.TreeBuilder):
    def doctype(self, name: str, pubid: str | None, system: str | None) -> None:
        raise ValueError("DOCTYPE is not allowed in preview metadata")


# The stand-in for image-typed binary parts: a 1x1 PNG. An empty image part
# makes the engine fall back to a `[dN]: drawing:…` shape instead of the
# `[imageN]: <data:…>` one the placeholders expect; the 1x1 keeps the current
# output shape (byte-compared against HEAD for a real picture fixture).
_STAND_IN_PNG = (
    b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR\x00\x00\x00\x01\x00\x00\x00\x01\x08\x02\x00\x00\x00\x90wS\xde"
    b"\x00\x00\x00\x0cIDATx\x9cc\xf8\xff\xff?\x00\x05\xfe\x02\xfe\xa3\x81\x8b\x00\x00\x00\x00IEND\xaeB`\x82"
)
_IMAGE_CONTENT_TYPES = frozenset(
    {
        "image/png",
        "image/jpeg",
        "image/gif",
        "image/bmp",
        "image/tiff",
        "image/webp",
        "image/x-emf",
        "image/x-wmf",
    }
)
# How many leading bytes of the zip stream are sniffed. Reading only the
# head never inflates a whole part, however large it declares itself.
_SNIFF_BYTES = 512
# Non-image binary parts at or under this size are kept byte for byte, so
# tools that read them (validate, comments) keep their fidelity; larger
# ones become empty. Image-typed parts always become the 1x1 stand-in,
# because the reader embeds them however small they are.
_KEEP_BINARY_BYTES = 1024 * 1024


def _declared_is_xml(content_type: str) -> bool:
    """Whether a declared content type names XML, in any form (`*/xml`, `*+xml`).

    A substring is not enough: every OOXML type contains `openxmlformats`.
    """
    base = content_type.lower().split(";", 1)[0].strip()
    return base.endswith("/xml") or base.endswith("+xml")


def _sniff_is_xml(sample: bytes) -> bool:
    """Whether leading bytes look like XML: optional BOM/whitespace, then `<`.

    UTF-8 (`EF BB BF`) and UTF-16 (`FF FE`, `FE FF`) BOMs are recognized,
    as is `<` encoded as UTF-16LE (`3C 00`) or UTF-16BE (`00 3C`) without
    a BOM. Whatever the declared type, a part whose bytes sniff as XML is
    kept byte-for-byte, never replaced by a stand-in.
    """
    if sample.startswith(b"\xef\xbb\xbf"):
        sample = sample[3:]
        stripped = sample.lstrip(b" \t\r\n")
        if not stripped:
            return True
        return stripped.startswith(b"<")
    if sample.startswith(b"\xff\xfe") or sample.startswith(b"\xfe\xff"):
        little = sample.startswith(b"\xff\xfe")
        rest = sample[2:]
        if little:
            units = (b" \x00", b"\t\x00", b"\r\x00", b"\n\x00")
            while rest[:2] in units:
                rest = rest[2:]
            if not rest:
                return True
            return rest.startswith(b"<\x00")
        units = (b"\x00 ", b"\x00\t", b"\x00\r", b"\x00\n")
        while rest[:2] in units:
            rest = rest[2:]
        if not rest:
            return True
        return rest.startswith(b"\x00<")
    # UTF-16 `<` without a BOM, after optional UTF-16 whitespace.
    rest = sample
    units_le = (b" \x00", b"\t\x00", b"\r\x00", b"\n\x00")
    while rest[:2] in units_le:
        rest = rest[2:]
    if rest.startswith(b"<\x00"):
        return True
    rest = sample
    units_be = (b"\x00 ", b"\x00\t", b"\x00\r", b"\x00\n")
    while rest[:2] in units_be:
        rest = rest[2:]
    if rest.startswith(b"\x00<"):
        return True
    stripped = sample.lstrip(b" \t\r\n")
    if not stripped:
        # All whitespace so far: treat as XML. Binary rarely leads with 512
        # spaces, and guessing XML keeps the part on the bounded side.
        return True
    return stripped.startswith(b"<")


def _is_story_part(name: str) -> bool:
    """Whether `name` holds running text whose paragraphs cost layout time."""
    lowered = name.lower()
    if lowered in ("word/footnotes.xml", "word/endnotes.xml", "word/comments.xml"):
        return True
    if lowered == "word/document.xml":
        return True
    if lowered.startswith("word/header") and lowered.endswith(".xml"):
        return True
    if lowered.startswith("word/footer") and lowered.endswith(".xml"):
        return True
    return False


def _longest_para_span(data: bytes) -> int:
    """The largest byte span of any one `<w:p …>…</w:p>` in `data`.

    A byte scan, no DOM: find `<w:p` (not `<w:pPr`), skip to `>`, then to
    the matching `</w:p>`. An unclosed paragraph spans to the end, so a
    truncated part still refuses instead of slipping through.
    """
    best = 0
    pos = 0
    end = len(data)
    while True:
        start = data.find(b"<w:p", pos)
        if start < 0:
            return best
        after = start + 4
        if after >= end or data[after : after + 1] not in b" \t\r\n>/":
            pos = after
            continue
        open_end = data.find(b">", after)
        if open_end < 0:
            return best
        if data[open_end - 1 : open_end] == b"/":
            # Self-closing: tiny.
            if open_end + 1 - start > best:
                best = open_end + 1 - start
            pos = open_end + 1
            continue
        close = data.find(b"</w:p", open_end)
        if close < 0:
            span = end - start
            return span if span > best else best
        close_end = data.find(b">", close)
        if close_end < 0:
            span = end - start
            return span if span > best else best
        span = close_end + 1 - start
        if span > best:
            best = span
        pos = close_end + 1


def _image_content_types(package: zipfile.ZipFile) -> tuple[dict[str, str], dict[str, str]]:
    """Declared content types (DTD-free parse): overrides, then defaults by extension."""
    try:
        raw = package.read("[Content_Types].xml")
    except KeyError:
        return {}, {}
    types = ElementTree.fromstring(raw, parser=ElementTree.XMLParser(target=_PreviewXmlBuilder()))
    defaults = {item.get("Extension", "").lower(): item.get("ContentType", "") for item in types.findall("{*}Default")}
    overrides = {
        unquote(item.get("PartName", "")).lstrip("/").lower(): item.get("ContentType", "")
        for item in types.findall("{*}Override")
    }
    return overrides, defaults


def _admitted_view(data: bytes, name: str, xml_limit: int | None = None) -> tuple[bytes, int]:
    """The admitted package with its declared XML size.

    The package with every non-XML part replaced by a tiny stand-in (see
    the admission budgets above), and the total declared size of the parts
    that counted as XML. A part counts as XML when its first bytes look
    like XML (optional BOM or whitespace, then `<`) or when its declared
    content type names XML; the engine parses by declaration, so whatever
    it could read as markup stays on the bounded side. XML parts are kept
    byte for byte, image-typed binary parts become a 1x1 PNG (the reader
    embeds pictures however small they are) and other binary parts larger
    than 1 MiB become empty; small non-image binaries are kept, so tools
    that read them keep their fidelity. Names and declared types are kept
    throughout. Refuses before the engine runs when the compressed size,
    entry count, declared XML size or declared binary size exceeds its
    budget.
    """
    if xml_limit is None:
        # Resolved here, not in the signature default, so tests can
        # monkeypatch the budget and callers need not repeat it.
        xml_limit = _PREVIEW_XML_LIMIT
    too_large = f"{name} is too large to preview or read through MCP; use a smaller document"
    if len(data) > _PREVIEW_COMPRESSED_LIMIT:
        raise ToolError(too_large)
    try:
        with zipfile.ZipFile(BytesIO(data)) as package:
            parts = package.infolist()
            if len(parts) > _PREVIEW_ENTRIES:
                raise ToolError(too_large)
            try:
                overrides, defaults = _image_content_types(package)
            except (ElementTree.ParseError, ValueError) as exc:
                raise ToolError(f"{name} is not a valid DOCX package") from exc
            xml_total = 0
            binary_total = 0
            kinds: list[tuple[zipfile.ZipInfo, bool, str]] = []
            for info in parts:
                if info.filename.endswith("/"):
                    kinds.append((info, True, ""))
                    continue
                try:
                    with package.open(info) as stream:
                        sample = stream.read(_SNIFF_BYTES)
                except (zipfile.BadZipFile, RuntimeError) as exc:
                    # An unsupported compression method surfaces from read();
                    # it joins the other open failures below.
                    raise ToolError(f"{name} is not a valid DOCX package") from exc
                lowered = info.filename.lower()
                declared = overrides.get(lowered, defaults.get(lowered.rsplit(".", 1)[-1], ""))
                is_xml = _sniff_is_xml(sample) or _declared_is_xml(declared)
                kinds.append((info, is_xml, declared.lower()))
                if is_xml:
                    xml_total += info.file_size
                else:
                    binary_total += info.file_size
            longest = 0
            for info, _is_xml, _declared in kinds:
                if info.filename.endswith("/") or not _is_story_part(info.filename):
                    continue
                try:
                    longest = max(longest, _longest_para_span(package.read(info)))
                except (zipfile.BadZipFile, RuntimeError) as exc:
                    raise ToolError(f"{name} is not a valid DOCX package") from exc
            if longest > _PARA_LIMIT:
                raise ToolError(
                    f"{name} is too large to preview or read through MCP "
                    f"(single paragraph {longest // 1024} KiB exceeds paragraph budget "
                    f"{_PARA_LIMIT // 1024} KiB; use smaller paragraphs, see issue #189)"
                )
            if xml_total > xml_limit or binary_total > _PREVIEW_BINARY_LIMIT:
                raise ToolError(too_large)
            if binary_total == 0:
                # Nothing to replace: hand the engine the untouched bytes so
                # the view (including its sha256) is byte-identical.
                return data, xml_total
            out = BytesIO()
            with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as dest:
                for info, is_xml, declared in kinds:
                    if info.filename.endswith("/"):
                        dest.writestr(info.filename, b"")
                    elif is_xml:
                        dest.writestr(info.filename, package.read(info))
                    elif declared in _IMAGE_CONTENT_TYPES or declared.startswith("image/"):
                        dest.writestr(info.filename, _STAND_IN_PNG)
                    elif info.file_size <= _KEEP_BINARY_BYTES:
                        dest.writestr(info.filename, package.read(info))
                    else:
                        dest.writestr(info.filename, b"")
            return out.getvalue(), xml_total
    except (zipfile.BadZipFile, RuntimeError, NotImplementedError) as exc:
        raise ToolError(f"{name} is not a valid DOCX package") from exc


def _check_preview_budget(data: bytes, name: str) -> bytes:
    """Refuse oversized packages before the engine runs; return the admitted view."""
    return _admitted_view(data, name)[0]


_SHA_LINE = re.compile(r"(?m)^sha256: [0-9a-fA-F]+")


def _with_original_sha(markdown: str, original_sha: str) -> str:
    """The view's frontmatter with the user's file sha, not the rebuild's.

    Admission rebuilds the package with binary stand-ins, so the engine's
    `read_view` sha is the rebuild's. The frontmatter must name the file
    the user gave.
    """
    return _SHA_LINE.sub(f"sha256: {original_sha}", markdown, count=1)


def _image_stand_ins(markdown: str) -> str:
    """`[image1]: <data:image/png;base64,…>` as `[image1]: <image/png, 412 KB>`.

    Only a definition outside fenced code: inside one the shape is the
    document's text, and the card draws it as written (#31).
    """

    def stand_in(found: re.Match[str]) -> str:
        payload = found.group(3)
        size = len(payload) * 3 // 4 - payload[-2:].count("=")
        return f"{found.group(1)}<{found.group(2)}, {round(size / 1024)} KB>"

    out: list[str] = []
    fence: str | None = None
    for line in markdown.splitlines(keepends=True):
        opener = _FENCE.match(line.rstrip("\r\n"))
        if fence is None:
            if opener and not (opener.group(1)[0] == "`" and "`" in opener.group(2)):
                fence = opener.group(1)
            else:
                line = _IMAGE_DEFINITION.sub(stand_in, line)
        elif (
            opener
            and opener.group(1)[0] == fence[0]
            and len(opener.group(1)) >= len(fence)
            and not opener.group(2).strip()
        ):
            fence = None
        out.append(line)
    return "".join(out)


# docx_view's listing: files returned, directory entries visited, depth.
_LIST_FILES = 200
_LIST_VISITS = 5000
_LIST_DEPTH = 6
_LIST_SKIP = frozenset({".scratch", "node_modules", "target", "__pycache__"})
# A story's moved runs, as jubarte-app's desk keys them for the reader.
_STORIES = (("body", None), ("footnotes", "word/footnotes.xml"), ("endnotes", "word/endnotes.xml"))
_MOVE = re.compile(r"<(?:[A-Za-z_][\w.-]*:)?(moveTo|moveFrom)(?=[\s/>])([^>]*)>")
_ID = re.compile(r"""(?:^|\s)(?:[A-Za-z_][\w.-]*:)?id\s*=\s*(?:"([^"]*)"|'([^']*)')""")
_XML_REF = re.compile(r"&(?:#x([0-9A-Fa-f]+)|#([0-9]+)|(amp|lt|gt|quot|apos));")
_XML_NAMED = {"amp": "&", "lt": "<", "gt": ">", "quot": '"', "apos": "'"}


def _xml_text(value: str) -> str:
    """An attribute's value as an XML reader sees it: the five named
    entities and numeric character references decoded (#41)."""

    def one(m: re.Match[str]) -> str:
        if m.group(3):
            return _XML_NAMED[m.group(3)]
        code = int(m.group(1), 16) if m.group(1) else int(m.group(2))
        return chr(code) if 0 < code <= 0x10FFFF else m.group(0)

    return _XML_REF.sub(one, value)


_PART_LIMIT = 64 * 1024 * 1024


def resolve_action(action: str) -> str:
    """The only document methods ``docx_accept`` and ``docx_reject`` may call."""
    if action not in _RESOLVE_ACTIONS:
        raise ToolError(f"invalid action {action!r}")
    return action


def _plain(value: Any) -> Any:
    """Dataclasses, tuples and lists as JSON-ready values."""
    if hasattr(value, "__dataclass_fields__"):
        return {k: v for k, v in asdict(value).items() if not k.startswith("_")}
    if isinstance(value, (list, tuple)):
        return [_plain(v) for v in value]
    return value


def _main_part(package: zipfile.ZipFile) -> str:
    """The officeDocument part named by the package relationships."""
    try:
        rels = package.read("_rels/.rels").decode("utf-8", "replace")
    except KeyError:
        return "word/document.xml"
    for rel in re.findall(r"<(?:[\w.-]+:)?Relationship\b[^>]*>", rels):
        if "/officeDocument" in rel:
            target = re.search(r"""Target\s*=\s*["']([^"']+)""", rel)
            if target:
                return target.group(1).lstrip("/")
    return "word/document.xml"


_HIDDEN = {"<!--": "-->", "<![CDATA[": "]]>"}
_HIDDEN_OPEN = re.compile("|".join(re.escape(opener) for opener in _HIDDEN))


def _without_comments(xml: str) -> str:
    """`xml` without its comments and CDATA sections (text that only looks
    like markup), in one pass: an unclosed opener drops the rest, as a
    parser would refuse it."""
    out: list[str] = []
    at = 0
    while True:
        found = _HIDDEN_OPEN.search(xml, at)
        if found is None:
            break
        start, opener = found.start(), found.group()
        out.append(xml[at:start])
        end = xml.find(_HIDDEN[opener], start + len(opener))
        if end < 0:
            return "".join(out)
        at = end + len(_HIDDEN[opener])
    out.append(xml[at:])
    return "".join(out)


def move_kinds(docx: bytes) -> dict[str, str]:
    """`{story}:rev:{w:id}` to `moveins`/`movedel` for every w:moveTo and
    w:moveFrom in the body, footnotes and endnotes: the map jubarte-app's
    desk gives its reader, which renders moves as plain ins/del without it.
    A scan of the raw XML, so no entity is ever expanded; a part larger than
    64 MiB uncompressed is skipped."""
    kinds: dict[str, str] = {}
    try:
        with zipfile.ZipFile(BytesIO(docx)) as package:
            for story, name in _STORIES:
                part = name or _main_part(package)
                try:
                    info = package.getinfo(part)
                except KeyError:
                    continue
                if info.file_size > _PART_LIMIT:
                    continue
                # A commented-out element is no move: drop comments first.
                xml = _without_comments(package.read(info).decode("utf-8", "replace"))
                for m in _MOVE.finditer(xml):
                    ident = _ID.search(m.group(2))
                    if ident:
                        raw = ident.group(1) if ident.group(1) is not None else ident.group(2)
                        value = _xml_text(raw)
                        kinds[f"{story}:rev:{value}"] = "moveins" if m.group(1) == "moveTo" else "movedel"
    except (zipfile.BadZipFile, OSError, ValueError):
        return {}
    return kinds


def _story(ident: str) -> str:
    """The story a change id names: `footnotes.r7` and `header1.r3` by
    their stem, a long id `header.a:rev:4` by what comes before `:rev:`,
    a bare `r7` the body."""
    if ":rev:" in ident:
        return ident.rsplit(":rev:", 1)[0]
    return ident.rsplit(".", 1)[0] if "." in ident else "body"


def change_counts(changes: Sequence[Any]) -> dict[str, int]:
    """The desk's four chips from docx_changes: a replacement is one
    insertion and one deletion; both sides of a move count once."""
    counts = {"inserted": 0, "deleted": 0, "moved": 0, "formatted": 0}
    moves: set[str] = set()
    for change in changes:
        kind = change.kind
        if kind in ("insertion", "replacement"):
            counts["inserted"] += 1
        if kind in ("deletion", "replacement"):
            counts["deleted"] += 1
        if kind == "formatting":
            counts["formatted"] += 1
        if kind == "move":
            # Word names moves per story: a body move1 and a footnote move1
            # are two moves. A change id carries its story (`footnotes.r7`).
            moves.add(f"{_story(change.id)}\0{change.move_name}" if change.move_name else change.id)
    counts["moved"] = len(moves)
    return counts


# Whether a folder can be opened below another by descriptor, refusing links.
_FD_WALK = os.open in os.supports_dir_fd and os.scandir in os.supports_fd and hasattr(os, "O_NOFOLLOW")


def _open_below(top: int, rel: str) -> int | None:
    """A descriptor for `rel` under the folder `top`, opened one component
    at a time without following a link; None when any step fails."""
    flags = os.O_RDONLY | getattr(os, "O_DIRECTORY", 0) | getattr(os, "O_NOFOLLOW", 0)
    current = os.dup(top)
    for part in rel.split("/") if rel else []:
        try:
            child = os.open(part, flags, dir_fd=current)
        except OSError:
            os.close(current)
            return None
        os.close(current)
        current = child
    return current


@contextlib.contextmanager
def _scan(root: Path, top: int | None, rel: str) -> Generator[Any]:
    """Scan `rel` by descriptor, or by path after a containment check.
    The folder's descriptor stays open while its entries are read (their
    stat goes through it) and is closed on exit: os.scandir works on a
    duplicate and never closes it."""
    if top is None:
        folder = root / rel
        if not folder.resolve(strict=True).is_relative_to(root):
            raise NotADirectoryError(rel)
        before = os.stat(folder, follow_symlinks=False)
        if not stat.S_ISDIR(before.st_mode):
            raise NotADirectoryError(rel)
        with os.scandir(folder) as it:
            yield it
        after = os.stat(folder, follow_symlinks=False)
        if (before.st_dev, before.st_ino) != (after.st_dev, after.st_ino) or not folder.resolve(
            strict=True
        ).is_relative_to(root):
            raise NotADirectoryError(rel)
        return
    fd = _open_below(top, rel)
    if fd is None:
        raise NotADirectoryError(rel)
    try:
        with os.scandir(fd) as it:
            yield it
    finally:
        os.close(fd)


def list_documents(root: Path) -> tuple[list[dict[str, Any]], bool]:
    """The .docx files under root, sorted, within the listing's budgets.

    root is opened once, refusing a link, and every folder below it is
    reopened from that descriptor one component at a time with
    O_NOFOLLOW, so a folder swapped for a link after it was listed stays
    shut and the walk cannot leave root. Entries are counted as they are
    read, so a wide folder is read only up to the budget. File links are
    skipped; unreadable folders make the result incomplete. Without
    descriptor traversal, check folder identity and containment before and
    after scanning, then strictly resolve and match every non-link entry's
    identity before publishing any of that folder's entries. A mismatch
    drops the whole folder and marks the listing incomplete. Content reads
    use the native root capability."""
    files: list[dict[str, Any]] = []
    visits = 0
    truncated = False
    top = None
    if _FD_WALK:
        try:
            top = os.open(root, os.O_RDONLY | getattr(os, "O_DIRECTORY", 0) | os.O_NOFOLLOW)
        except OSError:
            return files, True
    try:
        pending: list[tuple[str, int]] = [("", 0)]
        while pending:
            rel, depth = pending.pop(0)
            entries: list[Any] = []
            spent = False
            try:
                with _scan(root, top, rel) as it:
                    for entry in it:
                        visits += 1
                        if visits > _LIST_VISITS:
                            spent = True
                            break
                        try:
                            # Windows DirEntry.stat may report zero device/inode
                            # fields; os.stat supplies the identity for the fallback.
                            st = (
                                os.stat(root / rel / entry.name, follow_symlinks=False)
                                if top is None
                                else entry.stat(follow_symlinks=False)
                            )
                            entries.append((entry.name, st))
                        except FileNotFoundError:
                            # Gone since enumeration: there is no longer a file to list.
                            continue
                        except OSError:
                            truncated = True
                            continue
                if top is None:
                    # Validate the entire batch before exposing metadata or queuing
                    # children: a swap-back restores the folder, not its entries.
                    validated = []
                    for name, st in entries:
                        if stat.S_ISLNK(st.st_mode):
                            continue
                        path = root / rel / name
                        try:
                            if not path.resolve(strict=True).is_relative_to(root):
                                raise NotADirectoryError(rel)
                            current = os.stat(path, follow_symlinks=False)
                        except FileNotFoundError:
                            if stat.S_ISREG(st.st_mode):
                                # Deleted after enumeration: skip only this file.
                                continue
                            raise
                        if (st.st_dev, st.st_ino, st.st_mode) != (current.st_dev, current.st_ino, current.st_mode):
                            raise NotADirectoryError(rel)
                        validated.append((name, st))
                    entries = validated
            except OSError:
                truncated = True
                continue
            subfolders: list[tuple[str, int]] = []
            for name, st in sorted(entries, key=lambda e: e[0]):
                if name.startswith((".", "~$")) or name in _LIST_SKIP:
                    continue
                path = f"{rel}/{name}" if rel else name
                if stat.S_ISDIR(st.st_mode):
                    if depth + 1 < _LIST_DEPTH:
                        subfolders.append((path, depth + 1))
                    else:
                        truncated = True
                elif stat.S_ISREG(st.st_mode) and name.lower().endswith(".docx"):
                    if len(files) >= _LIST_FILES:
                        files.sort(key=lambda f: f["path"])
                        return files, True
                    files.append(
                        {
                            "path": path,
                            "size": st.st_size,
                            "modified": datetime.fromtimestamp(st.st_mtime, timezone.utc).strftime(
                                "%Y-%m-%dT%H:%M:%SZ"
                            ),
                        }
                    )
            if spent:
                # What the folder gave before the budget ran out is listed; no more.
                truncated = True
                break
            pending[:0] = subfolders
    finally:
        if top is not None:
            os.close(top)
    files.sort(key=lambda f: f["path"])
    return files, truncated


def _card_html() -> str:
    """The built card; a source checkout that never ran the UI build says so."""
    try:
        return resources.files("jubarte").joinpath("ui/document.html").read_text(encoding="utf-8")
    except FileNotFoundError:  # pragma: no cover - the wheel always ships it
        return "<!doctype html><title>Jubarte</title><p>The document card was not built (jubarte-mcp-ui).</p>"


def build_server(*, root: Path) -> MCPServer:
    """An MCP server whose tools only touch files under ``root``."""
    root = Path(root).expanduser().resolve()
    from . import _native

    authority = _native._OutputRoot(str(root))
    mcp = MCPServer("jubarte", instructions=INSTRUCTIONS, version=__version__)

    def contained(path: str) -> Path:
        # resolve() follows symlinks, so a link pointing out of root is refused.
        p = (root / Path(path).expanduser()).resolve()
        if not p.is_relative_to(root):
            raise ToolError("path is outside root directory")
        # Keep the lexical path for capability-relative operations; resolving
        # is only an early diagnostic, never the authorization for actual I/O.
        # The lexical path must lie under root too: an outside link that
        # resolves inside it has no root-relative name to open.
        lexical = root / Path(path).expanduser()
        if not lexical.is_relative_to(root):
            raise ToolError("path is outside root directory")
        return lexical

    def load(path: str) -> Document:
        p = contained(path)
        try:
            return Document(authority.read(p.relative_to(root).as_posix()), p.name)
        except OSError as e:
            # The OS's own wording (strerror) is not repeated: errors name
            # neither the server's files nor its OS (#2355).
            raise ToolError(f"cannot read file {path}") from e

    def fresh(path: Path, overwrite: bool) -> Path:
        # An output may itself be a symlink (dangling ones report exists() False);
        # resolve it so a write can never follow a link out of root.
        target = path.resolve()
        if not target.is_relative_to(root):
            raise ToolError("path is outside root directory")
        if path.exists() and not overwrite:
            raise ToolError("file exists; pass overwrite=true to replace it")
        return path

    def publish(files: list[tuple[Path, bytes | str]], overwrite: bool) -> None:
        try:
            authority.publish(
                [
                    (path.relative_to(root).as_posix(), data.encode("utf-8") if isinstance(data, str) else data)
                    for path, data in files
                ],
                overwrite,
            )
        except (OSError, ValueError) as e:
            raise ToolError("outside root or unsafe/unwritable output") from e

    def write(path: Path, data: bytes | str, overwrite: bool) -> str:
        publish([(path, data)], overwrite)
        return str(path)

    def engine(call: Any) -> Any:
        """Run an engine call, turning its errors into messages the model sees."""
        try:
            return call()
        except EditPlanError:
            raise  # docx_edit reports it with its code and outcomes
        except (JubarteError, ValueError, TypeError, OSError) as e:
            raise ToolError(str(e)) from e

    def missing(feature: str) -> ToolError:
        return ToolError(f"this engine build lacks {feature}; upgrade jubarte-docx")

    def admitted(path: str, xml_limit: int = _PREVIEW_XML_LIMIT) -> tuple[Path, bytes, bytes, int]:
        """The contained path, the admitted (rebuilt) bytes, the source bytes and the XML size.

        Every read tool passes through here before the engine runs, so
        switching read tools cannot bypass admission.
        """
        doc = load(path)
        p = contained(path)
        data = doc.to_bytes()
        try:
            rebuilt, xml_total = _admitted_view(data, p.name, xml_limit)
        except ToolError as exc:
            if xml_limit == _AUDIT_XML_LIMIT and "too large" in str(exc):
                raise ToolError(
                    f"{p.name} is too large to audit through MCP "
                    f"(audit XML budget {_AUDIT_XML_LIMIT // 1024} KiB); use a smaller document"
                ) from exc
            raise
        return p, rebuilt, data, xml_total

    @mcp.tool(annotations=_READ)
    def docx_capabilities() -> dict[str, Any]:
        """What this engine build can do: operations, edit kinds, limits, runtime."""
        return capabilities()

    @mcp.tool(annotations=_READ, meta=_CARD)
    def docx_text(path: str) -> str:
        """The agent view `jubarte read` prints: a header (sha256, counts, page
        setup), then Markdown with a <!-- pN --> id line before each paragraph
        and every revision (r12) and comment (c5) with its id.

        Those ids are the coordinates an edit plan uses (`p12` as written).
        Read before you edit. Pictures use type/size stand-ins. Warnings
        follow the view, one per line. Above 8 MiB of XML the page
        markers are omitted (a notice says so) but the text is complete.
        """
        from . import _native

        p, rebuilt, data, xml_total = admitted(path)
        original_sha = engine(lambda: _native.source_sha256(data))
        if xml_total > _TEXT_PAGE_MARKER_LIMIT:
            markdown, warnings = engine(lambda: _native.read_view(rebuilt, source=p.name, page_markers=False))
            notice = (
                f"note: page markers omitted "
                f"(XML {xml_total // (1024 * 1024)} MiB exceeds "
                f"page-marker budget {_TEXT_PAGE_MARKER_LIMIT // (1024 * 1024)} MiB); text is complete.\n"
            )
            markdown = _with_original_sha(markdown, original_sha)
            return notice + _image_stand_ins(markdown) + "".join(f"warning: {w}\n" for w in warnings)
        markdown, warnings = engine(lambda: _native.read_view(rebuilt, source=p.name))
        markdown = _with_original_sha(markdown, original_sha)
        return _image_stand_ins(markdown) + "".join(f"warning: {w}\n" for w in warnings)

    @mcp.tool(annotations=_READ)
    def docx_inspect(path: str) -> dict[str, Any]:
        """The engine snapshot: summary, paragraphs with ids, styles, runs and limitations, stories."""
        p, rebuilt, _data, _xml_total = admitted(path)
        snapshot = json.loads(engine(lambda: Document(rebuilt, p.name).inspect_json()))
        if len(json.dumps(snapshot, ensure_ascii=False).encode()) > _INSPECT_LIMIT:
            raise ToolError(
                f"{p.name} is too large to inspect through MCP "
                f"(inspect response budget {_INSPECT_LIMIT // 1024} KiB); use a smaller document"
            )
        return snapshot

    @mcp.tool(annotations=_WRITE, meta=_CARD_MODEL_ONLY)
    def docx_edit(
        path: str,
        plan: dict[str, Any],
        out_dir: str,
        pdf: bool = False,
        png_dpi: float | None = None,
        overwrite: bool = False,
    ) -> dict[str, Any]:
        """Apply an edit plan to path; write clean.docx, redline.docx, patch.diff and report.json under out_dir.

        plan is {"schema_version": 1, "author": ..., "operations": [...]}; each
        operation names a paragraph id from docx_text and exact text. The whole
        plan is refused, with nothing written, if any operation cannot resolve;
        the error carries the engine code and every operation's outcome. With
        pdf or png_dpi the redline is also rendered to redline.pdf and
        redline-page-NN.png. Existing files are kept unless overwrite is true.
        """
        # The plan's real size: escaped JSON would count a CJK character
        # as six bytes and refuse plans far under the limit.
        if len(json.dumps(plan, ensure_ascii=False).encode()) > _PLAN_LIMIT:
            raise ToolError("Edit plan exceeds 1MB limit")
        doc = load(path)
        out = contained(out_dir)
        try:
            result = engine(lambda: doc.edit(plan))
        except EditPlanError as e:
            raise ToolError(
                json.dumps(
                    {
                        "code": e.code,
                        "operation": e.operation,
                        "message": e.message,
                        "outcomes": _plain(e.outcomes),
                    }
                )
            ) from e
        names = ["clean.docx", "redline.docx", "patch.diff", "report.json"]
        rendered = None
        if pdf or png_dpi:
            rendered = engine(lambda: result.redline.render(pdf=pdf, png_dpi=png_dpi))
            if rendered.pdf is not None:
                names.append("redline.pdf")
            names += [f"redline-page-{i:02d}.png" for i in range(1, len(rendered.pngs) + 1)]
        for name in names:  # check every output before writing any
            fresh(out / name, overwrite)
        report = json.loads(result.report._json) if result.report._json else _plain(result.report)
        files: list[tuple[Path, bytes | str]] = [
            (out / "clean.docx", result.clean.to_bytes()),
            (out / "redline.docx", result.redline.to_bytes()),
            (out / "patch.diff", str(result.diff)),
            (out / "report.json", json.dumps(report, indent=2)),
        ]
        written: dict[str, Any] = {
            "clean": str(out / "clean.docx"),
            "redline": str(out / "redline.docx"),
            "patch": str(out / "patch.diff"),
            "report_path": str(out / "report.json"),
            "report": report,
            "pages": [],
        }
        if rendered is not None:
            if rendered.pdf is not None:
                files.append((out / "redline.pdf", rendered.pdf))
                written["pdf"] = str(out / "redline.pdf")
            for i, png in enumerate(rendered.pngs, start=1):
                page = out / f"redline-page-{i:02d}.png"
                files.append((page, png))
                written["pages"].append(str(page))
        publish(files, overwrite)
        return written

    @mcp.tool(annotations=_WRITE, meta=_MODEL_ONLY)
    def docx_render(
        path: str,
        out_dir: str,
        dpi: float = 96,
        pages: list[int] | None = None,
        pdf: bool = False,
        overwrite: bool = False,
    ) -> dict[str, Any]:
        """Render path to page-NN.png files (and render.pdf when pdf is true) under out_dir.

        pages selects 1-based pages to write (default all). Returns the file
        paths, the page count and the text painted on each page.
        """
        doc = load(path)
        out = contained(out_dir)
        rendered = engine(lambda: doc.render(pdf=pdf, png_dpi=dpi))
        wanted = [(i, png) for i, png in enumerate(rendered.pngs, start=1) if pages is None or i in pages]
        targets = [out / f"page-{i:02d}.png" for i, _ in wanted]
        if rendered.pdf is not None:
            targets.append(out / "render.pdf")
        for target in targets:
            fresh(target, overwrite)
        files = [(out / f"page-{i:02d}.png", png) for i, png in wanted]
        result: dict[str, Any] = {
            "page_count": rendered.report.page_count,
            "pages": [str(path) for path, _ in files],
            "text": [p.text for p in rendered.report.pages],
            "fonts": _plain(rendered.report.fonts),
        }
        if rendered.pdf is not None:
            files.append((out / "render.pdf", rendered.pdf))
            result["pdf"] = str(out / "render.pdf")
        publish(files, overwrite)
        return result

    @mcp.tool(annotations=_WRITE, meta=_CARD_MODEL_ONLY)
    def docx_compare(
        original: str,
        modified: str,
        out: str,
        author: str,
        date: str | None = None,
        overwrite: bool = False,
    ) -> dict[str, Any]:
        """Compare original with modified into a tracked-changes redline written to out.

        author signs every change; date is an ISO-8601 timestamp with an offset
        (default: now, UTC, as the CLI). Returns out and the change list.
        """
        a, b = load(original), load(modified)
        target = fresh(contained(out), overwrite)
        when = date if date is not None else datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
        options = engine(lambda: CompareOptions(date=when))
        redline = engine(lambda: a.compare(b, author=author, options=options))
        return {"out": write(target, redline.to_bytes(), overwrite), "changes": _plain(engine(redline.changes))}

    @mcp.tool(annotations=_READ)
    def docx_changes(path: str) -> list[dict[str, Any]]:
        """Every tracked change in path, with the id docx_accept and docx_reject select by."""
        p, rebuilt, _data, _xml_total = admitted(path)
        return _plain(engine(Document(rebuilt, p.name).changes))

    def resolve(
        action: str,
        path: str,
        out: str,
        ids: Sequence[str] | None,
        authors: Sequence[str] | None,
        kinds: Sequence[str] | None,
        overwrite: bool,
    ) -> dict[str, Any]:
        doc = load(path)
        target = fresh(contained(out), overwrite)
        method = getattr(doc, resolve_action(action))
        result = engine(lambda: method(ids=ids, authors=authors, kinds=kinds))
        return {"out": write(target, result.to_bytes(), overwrite), "remaining": len(engine(result.changes))}

    @mcp.tool(annotations=_WRITE, meta=_MODEL_ONLY)
    def docx_accept(
        path: str,
        out: str,
        ids: list[str] | None = None,
        authors: list[str] | None = None,
        kinds: list[str] | None = None,
        overwrite: bool = False,
    ) -> dict[str, Any]:
        """Accept tracked changes in path and write the result to out.

        With no selection every change is accepted. ids (from docx_changes),
        authors and kinds (insertion, deletion, move, formatting) select the
        changes matching every list given; the rest stay tracked.
        """
        return resolve("accept", path, out, ids, authors, kinds, overwrite)

    @mcp.tool(annotations=_WRITE, meta=_MODEL_ONLY)
    def docx_reject(
        path: str,
        out: str,
        ids: list[str] | None = None,
        authors: list[str] | None = None,
        kinds: list[str] | None = None,
        overwrite: bool = False,
    ) -> dict[str, Any]:
        """Reject tracked changes in path and write the result to out (selection as docx_accept)."""
        return resolve("reject", path, out, ids, authors, kinds, overwrite)

    @mcp.tool(annotations=_READ)
    def docx_validate(
        path: str, original: str | None = None, author: str | None = None, rules: list[str] | None = None
    ) -> list[dict[str, Any]]:
        """Findings in one shape (code, set, severity, part, location, ref, message, word_fatal, repairable; ref is the short id the CLI prints for location). By default the Word-validity set: what would make Word refuse or repair path. With original and author, also the edits set: every edit against original must be a tracked change by author. rules picks sets (word, edits, a11y, style, structure) or audit codes."""
        p, rebuilt, _data, _xml_total = admitted(path)
        doc = Document(rebuilt, p.name)
        base = load(original) if original is not None else None
        if not hasattr(Document, "validate"):
            raise missing("validate")
        if (base is None) != (author is None):
            raise ToolError("original and author go together")
        if not rules:
            findings = list(engine(doc.validate))
            if base is not None and author is not None:
                findings.extend(engine(lambda: doc.audit_tracked(base, author=author)))
            return _plain(findings)
        from . import _native

        jsonl, _text, _failed = engine(
            lambda: _native.validate_run(
                rebuilt, rules=rules, original=None if base is None else base.to_bytes(), author=author
            )
        )
        return [json.loads(line) for line in jsonl.splitlines()]

    @mcp.tool(annotations=_READ)
    def docx_comments(path: str) -> list[dict[str, Any]]:
        """Comment records in path: id, author, date, anchor and text."""
        p, rebuilt, _data, _xml_total = admitted(path)
        doc = Document(rebuilt, p.name)
        if not hasattr(Document, "comments"):
            raise missing("comments")
        return _plain(engine(doc.comments))

    @mcp.tool(annotations=_READ)
    def docx_audit(path: str, rules: list[str] | None = None) -> list[dict[str, Any]]:
        """Accessibility, style and structure findings for path, each with its paragraph id; rules names rule sets (a11y, style, structure) or codes (default: every rule)."""
        p, rebuilt, _data, _xml_total = admitted(path, _AUDIT_XML_LIMIT)
        doc = Document(rebuilt, p.name)
        if not hasattr(Document, "audit"):
            raise missing("audit")
        return _plain(engine(lambda: doc.audit(rules=rules)))

    # -- the MCP Apps card ------------------------------------------------

    @mcp.resource(
        UI_URI,
        name="jubarte-document",
        title="Jubarte document",
        description="The document card: paginated pages with tracked changes, the Tracked/Original/Accepted views and discussions.",
        mime_type=UI_MIME,
        meta={"ui": {"csp": {}, "prefersBorder": True}},
    )
    def document_card() -> str:
        return _card_html()

    def relative(p: Path) -> str:
        return p.relative_to(root).as_posix()

    @mcp.tool(annotations=_READ, meta=_VIEW_META)
    def docx_view(path: str | None = None) -> CallToolResult:
        """Show a .docx file as pages, with its tracked changes and comments, in hosts that draw MCP Apps.

        With no path, list the .docx files under the root (at most 200) so the
        user can pick one. Hosts without MCP Apps get the same as text; read
        a document's content with docx_text.
        """
        if path is None or path == "":
            files, truncated = list_documents(root)
            lines = [f["path"] for f in files]
            more = " (listing incomplete; name a file with path)" if truncated else ""
            text = (
                f"{len(files)} .docx files under the root{more}:\n" + "\n".join(lines)
                if files
                else (
                    "Listing incomplete; no .docx files could be listed."
                    if truncated
                    else "No .docx files under the root."
                )
            )
            return CallToolResult(
                content=[TextContent(type="text", text=text)],
                structured_content={"files": files, "truncated": truncated},
            )
        p = contained(path)
        _p, rebuilt, _data, _xml_total = admitted(relative(p))
        changes = engine(Document(rebuilt, p.name).changes)
        counts = change_counts(changes)
        summary = ", ".join(f"{n} {k}" for k, n in counts.items() if n) or "no tracked changes"
        return CallToolResult(
            content=[TextContent(type="text", text=f"Showing {relative(p)}: {summary}. Read it with docx_text.")],
            structured_content={"path": relative(p)},
        )

    @mcp.tool(annotations=_READ, meta=_APP_ONLY)
    def docx_preview(path: str, view: Literal["tracked", "accepted", "original"] = "tracked") -> CallToolResult:
        """The document card's own read (hidden from the model in MCP Apps hosts): Markdown for the paginated reader, move kinds and change counts; `view` accepted or original is the engine's own accept or reject of every change. A model should call docx_text instead."""
        from . import _native

        p = contained(path)
        _p, rebuilt, data, _xml_total = admitted(relative(p))
        track = {"tracked": None, "accepted": "accept", "original": "reject"}[view]
        markdown, warnings = engine(lambda: _native.read_view(rebuilt, track_changes=track, page_markers=False))
        original_sha = engine(lambda: _native.source_sha256(data))
        markdown = _image_stand_ins(_with_original_sha(markdown, original_sha))
        if len(markdown.encode("utf-8")) > _PREVIEW_LIMIT:
            raise ToolError(f"{p.name} is too large to preview or read through MCP; use a smaller document")
        preview = {
            "path": relative(p),
            "name": p.name,
            "sha256": original_sha,
            "view": view,
            "markdown": markdown,
            "warnings": list(warnings),
            "revision_kinds": move_kinds(rebuilt) if view == "tracked" else {},
            "counts": change_counts(engine(Document(rebuilt, p.name).changes)),
        }
        if len(json.dumps(preview, ensure_ascii=False).encode()) > _PREVIEW_LIMIT:
            raise ToolError(f"{p.name} is too large to preview or read through MCP; use a smaller document")
        c = preview["counts"]
        text = f"{p.name}: {c['inserted']} inserted, {c['deleted']} deleted, {c['moved']} moved, {c['formatted']} formatted."
        return CallToolResult(content=[TextContent(type="text", text=text)], structured_content=preview)

    return mcp


def main(argv: list[str] | None = None) -> int:
    """Serve the tools over stdio until the client closes the stream."""
    parser = argparse.ArgumentParser(prog="jubarte-mcp", description=__doc__.splitlines()[0])
    parser.add_argument("--root", type=Path, default=Path.cwd(), help="directory every path must sit under")
    args = parser.parse_args(argv)
    root = args.root.expanduser().resolve()
    if not root.is_dir():
        parser.error(f"--root {args.root} is not a directory")
    build_server(root=root).run(transport="stdio")
    return 0


if __name__ == "__main__":
    sys.exit(main())
