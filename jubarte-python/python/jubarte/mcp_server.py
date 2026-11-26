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
import collections
import contextlib
import hashlib
import json
import multiprocessing as _mp
import os
import pickle
import re
import stat
import sys
import threading
import time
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
# 590,892 bytes). Very long paragraphs cost super-linear layout time
# (issue #189); every read tool that runs the engine answers within
# JUBARTE_MCP_DEADLINE_S instead (default 30 s).
_AUDIT_XML_LIMIT = 1024 * 1024
# Bound the time, not the bytes: each read tool runs its engine call in a
# worker process and waits at most this many seconds (JUBARTE_MCP_DEADLINE_S,
# default 30). On expiry the worker is killed, a fresh one starts lazily,
# and the tool answers with an error naming the deadline and issue #189.
_DEADLINE_DEFAULT_S = 30.0
# The stand-in rebuild must be deterministic (finding 8): every replacement
# entry stamps this fixed DOS date instead of the current time, so two calls
# on one unchanged file agree byte for byte.
_FIXED_DATE_TIME = (1980, 1, 1, 0, 0, 0)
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


def _deadline_s() -> float:
    """Seconds a read tool waits for the engine worker (env override)."""
    try:
        return float(os.environ.get("JUBARTE_MCP_DEADLINE_S", str(_DEADLINE_DEFAULT_S)))
    except ValueError:
        return _DEADLINE_DEFAULT_S


def _deadline_message(name: str, deadline: float) -> str:
    secs = int(deadline) if float(deadline).is_integer() else deadline
    return f"{name} took longer than {secs} s; very long paragraphs are slow, see issue #189"


def _reply_cap_bytes() -> int:
    """Max serialized reply bytes a worker sends (env override)."""
    try:
        return max(1, int(os.environ.get("JUBARTE_MCP_MAX_REPLY_BYTES", str(64 * 1024 * 1024))))
    except (TypeError, ValueError):
        return 64 * 1024 * 1024


# Headroom past the cap for the reply tuple framing; the parent reads at
# most cap + margin bytes, so an oversized reply is a tool error, never an
# unbounded allocation.
_REPLY_MARGIN = 1024 * 1024


def _reply_too_large_message(cap: int) -> str:
    mib = cap / (1024 * 1024)
    size = f"{mib:g} MiB" if mib >= 1 else f"{cap} bytes"
    return f"engine worker reply exceeded the {size} reply budget; use a smaller document"


def _engine_plain(value: Any) -> Any:
    """Dataclasses, tuples and lists as JSON-ready plain data (worker side)."""
    if hasattr(value, "__dataclass_fields__"):
        return {k: v for k, v in asdict(value).items() if not k.startswith("_")}
    if isinstance(value, (list, tuple)):
        return [_engine_plain(v) for v in value]
    if isinstance(value, dict):
        return {k: _engine_plain(v) for k, v in value.items()}
    return value


def _engine_worker_main(conn: Any, lifeline_fd: Any | None = None) -> None:
    """Long-lived engine worker: run ops, return plain data. Never raises."""
    import pickle as _pickle
    import threading as _threading
    import time as _time

    def _watch_parent() -> None:
        parent = os.getppid()
        while True:
            _time.sleep(0.5)
            try:
                if os.getppid() != parent:
                    break
            except Exception:
                break
        # The server is gone (any signal, however the parent died, even
        # mid-engine-call where the pipe EOF is unreachable): exit at once
        # so no orphan burns CPU after shutdown.
        os._exit(1)

    _threading.Thread(target=_watch_parent, daemon=True).start()

    def _watch_lifeline(fd: Any) -> None:
        # The parent holds the write end of this pipe; when the parent dies
        # (however it dies) every write end closes and this read sees EOF,
        # even when the parent pid is recycled before the getppid poll
        # notices. Any return means the parent is gone.
        try:
            if hasattr(fd, "recv"):
                fd.recv()
            else:
                os.read(fd, 1)
        except Exception:
            pass
        os._exit(1)

    if lifeline_fd is not None:
        _threading.Thread(target=_watch_lifeline, args=(lifeline_fd,), daemon=True).start()

    def _send(seq: Any, ok: bool, payload: Any) -> None:
        cap = _reply_cap_bytes()
        raw = _pickle.dumps((seq, ok, payload))
        if len(raw) > cap:
            raw = _pickle.dumps((seq, False, _reply_too_large_message(cap)))
        conn.send_bytes(raw)

    try:
        from . import _native
        from .document import Document
    except Exception as exc:  # pragma: no cover - import failure surfaces per-call
        while True:
            try:
                seq, _op, _args, _kwargs = conn.recv()
            except EOFError:
                return
            _send(seq, False, f"engine worker failed to start: {exc}")
        return
    while True:
        try:
            seq, op, args, _kwargs = conn.recv()
        except EOFError:
            return
        try:
            if op == "read_view":
                rebuilt, source, page_markers, track = args
                md, warnings = _native.read_view(
                    rebuilt, source=source, page_markers=page_markers, track_changes=track
                )
                _send(seq, True, (md, list(warnings)))
            elif op == "inspect":
                (rebuilt,) = args
                _send(seq, True, json.loads(Document(rebuilt).inspect_json()))
            elif op == "changes":
                (rebuilt, name) = args
                _send(seq, True, _engine_plain(Document(rebuilt, name).changes()))
            elif op == "comments":
                (rebuilt, name) = args
                _send(seq, True, _engine_plain(Document(rebuilt, name).comments()))
            elif op == "audit":
                rebuilt, name, rules = args
                _send(seq, True, _engine_plain(Document(rebuilt, name).audit(rules=rules)))
            elif op == "validate":
                (rebuilt, name) = args
                _send(seq, True, _engine_plain(Document(rebuilt, name).validate()))
            elif op == "audit_tracked":
                rebuilt, name, original_bytes, author = args
                base = Document(original_bytes)
                findings = Document(rebuilt, name).audit_tracked(base, author=author)
                _send(seq, True, _engine_plain(findings))
            elif op == "validate_run":
                rebuilt, rules, original_bytes, author = args
                jsonl, text, failed = _native.validate_run(
                    rebuilt, rules=rules, original=original_bytes, author=author
                )
                _send(seq, True, (jsonl, text, bool(failed)))
            else:
                _send(seq, False, f"unknown engine op {op!r}")
        except Exception as exc:
            try:
                _send(seq, False, f"{type(exc).__name__}: {exc}")
            except Exception:
                return


_CTX = _mp.get_context("spawn")
_WORKER_LOCK = threading.Lock()
_POOL_COND = threading.Condition(_WORKER_LOCK)
# Idle (proc, conn) pairs and the number of live workers (idle + checked
# out). A call takes an idle worker, starts one if the pool has room, or
# waits for one. A deadline kill drops only the worker it killed.
_POOL_IDLE: list[tuple[Any, Any]] = []
_POOL_TOTAL = 0
_POOL_ALL: set[Any] = set()
# Lifeline write ends, one per live worker: the worker holds the read end
# and exits when it sees EOF (parent death, however the parent died).
_POOL_LIFELINES: dict[Any, Any] = {}
_WORKER_SEQ = 0
# A call owns a worker from checkout to release: the owner's call id is
# held under _WORKER_LOCK. The reply-read timer kills the worker only if,
# under that lock, the owner is still the call that armed it and the reader
# has not finished. Release and drop clear the owner first.
_CALL_SEQ = 0
_WORKER_OWNER: dict[Any, int] = {}
# FIFO waiter tickets: later calls cannot overtake a queued one. Each
# waiter appends a unique ticket; only the head ticket may take an idle
# worker or a free spawn slot.
_POOL_WAITERS: collections.deque[Any] = collections.deque()
_SHUTDOWN_INSTALLED = False


def _pool_size() -> int:
    """Worker count from `JUBARTE_MCP_WORKERS` (default 2, minimum 1)."""
    try:
        return max(1, int(os.environ.get("JUBARTE_MCP_WORKERS", "2")))
    except (TypeError, ValueError):
        return 2


def _install_shutdown_hooks() -> None:
    """Kill idle workers on clean shutdown (atexit only; no signal handlers)."""
    global _SHUTDOWN_INSTALLED
    if _SHUTDOWN_INSTALLED:
        return
    _SHUTDOWN_INSTALLED = True
    import atexit

    def _shutdown() -> None:
        with contextlib.suppress(Exception):
            with _WORKER_LOCK:
                _stop_all_locked()

    with contextlib.suppress(Exception):
        atexit.register(_shutdown)


_SIGTERM_INSTALLED = False


def _install_sigterm_handler() -> None:
    """Kill the workers on SIGTERM; only `main()` installs this (finding 3)."""
    global _SIGTERM_INSTALLED
    if _SIGTERM_INSTALLED:
        return
    import signal as _signal

    try:
        previous = _signal.getsignal(_signal.SIGTERM)
    except Exception:
        return
    if previous not in (None, _signal.SIG_DFL):
        # A host that already handles SIGTERM keeps its handler.
        _SIGTERM_INSTALLED = True
        return

    def _on_sigterm(signum: Any, frame: Any) -> None:
        with contextlib.suppress(Exception):
            with _WORKER_LOCK:
                _stop_all_locked()
        # Re-raise the default behaviour: terminate with SIGTERM.
        with contextlib.suppress(Exception):
            _signal.signal(_signal.SIGTERM, _signal.SIG_DFL)
        with contextlib.suppress(Exception):
            os.kill(os.getpid(), _signal.SIGTERM)
        sys.exit(128 + 15)

    try:
        _signal.signal(_signal.SIGTERM, _on_sigterm)
    except Exception:
        return
    _SIGTERM_INSTALLED = True


def _spawn_worker_locked() -> tuple[Any, Any]:
    """Start one worker and count it (lock held)."""
    global _POOL_TOTAL
    _install_shutdown_hooks()
    parent, child = _CTX.Pipe(duplex=True)
    # A lifeline pipe: the worker blocks on the read end; the parent holds
    # only the write end, so any parent death closes it and the worker sees
    # EOF even if the parent pid is recycled before the getppid poll
    # notices. A multiprocessing pipe (not os.pipe) carries the read end
    # to the spawn child reliably; the child never inherits the write end.
    lifeline_r, lifeline_w = _CTX.Pipe(duplex=False)
    # The child must not inherit the write end (or its own copy would keep
    # the read end open after the parent dies); it receives only the read
    # end through its arguments.
    with contextlib.suppress(Exception):
        os.set_inheritable(lifeline_w.fileno(), False)
    proc = _CTX.Process(target=_engine_worker_main, args=(child, lifeline_r), daemon=True)
    proc.start()
    # The child side stays in the worker; close it here.
    try:
        child.close()
    except Exception:
        pass
    try:
        lifeline_r.close()
    except Exception:
        pass
    _POOL_TOTAL += 1
    _POOL_ALL.add(proc)
    _POOL_LIFELINES[proc] = lifeline_w
    return proc, parent


def _drop_worker_locked(proc: Any, conn: Any) -> None:
    """Kill one worker and stop counting it; only its own call pays (lock held).

    Idempotent: the deadline timer and the reader can both reach it.
    Clears the owner token first so a stale timer never touches a worker
    that is idle or owned by another call.
    """
    global _POOL_TOTAL
    if proc is not None:
        _WORKER_OWNER.pop(proc, None)
    if conn is not None:
        try:
            conn.close()
        except Exception:
            pass
    lifeline = _POOL_LIFELINES.pop(proc, None)
    if lifeline is not None:
        try:
            lifeline.close()
        except Exception:
            pass
    if proc is not None:
        try:
            if proc.is_alive():
                proc.terminate()
                proc.join(timeout=1)
                if proc.is_alive():
                    proc.kill()
                    proc.join(timeout=1)
        except Exception:
            pass
        if proc in _POOL_ALL:
            _POOL_ALL.discard(proc)
            _POOL_TOTAL = max(0, _POOL_TOTAL - 1)
    _POOL_COND.notify_all()


def _release_worker_locked(proc: Any, conn: Any) -> None:
    """Return a healthy worker to the idle pool (lock held)."""
    if proc is not None:
        _WORKER_OWNER.pop(proc, None)
    try:
        alive = proc.is_alive() if proc is not None else False
    except Exception:
        alive = False
    if alive and conn is not None:
        _POOL_IDLE.append((proc, conn))
        _POOL_COND.notify_all()
    else:
        _drop_worker_locked(proc, conn)


def _stop_all_locked() -> None:
    """Kill every idle worker; checked-out ones die with their call (lock held)."""
    while _POOL_IDLE:
        proc, conn = _POOL_IDLE.pop()
        if proc is not None:
            _WORKER_OWNER.pop(proc, None)
        if conn is not None:
            try:
                conn.close()
            except Exception:
                pass
        lifeline = _POOL_LIFELINES.pop(proc, None) if proc is not None else None
        if lifeline is not None:
            try:
                lifeline.close()
            except Exception:
                pass
        if proc is not None:
            try:
                if proc.is_alive():
                    proc.terminate()
            except Exception:
                pass
            try:
                proc.join(timeout=1)
                if proc.is_alive():
                    proc.kill()
                    proc.join(timeout=1)
            except Exception:
                pass
            _POOL_ALL.discard(proc)
    global _POOL_TOTAL
    _POOL_TOTAL = len(_POOL_ALL)


def _stop_worker_locked() -> None:
    """Kill the idle workers; the next call starts a fresh one (lock held)."""
    _stop_all_locked()


def _crash_message(name: str, proc: Any) -> str:
    """A dead worker says so: name the crash and its exit code (finding 4)."""
    code: Any = None
    try:
        code = proc.exitcode if proc is not None else None
    except Exception:
        code = None
    return f"{name} engine worker crashed (exit code {code})"


def _warm_pool_in_background() -> None:
    """Start one pool worker without blocking server startup (finding 5)."""

    def _warm() -> None:
        with contextlib.suppress(Exception):
            with _WORKER_LOCK:
                if _POOL_TOTAL > 0:
                    return
                proc, conn = _spawn_worker_locked()
                _POOL_IDLE.append((proc, conn))
                _POOL_COND.notify_all()

    thread = threading.Thread(target=_warm, daemon=True)
    thread.start()


def _pid_of(proc: Any) -> int | None:
    try:
        if proc.is_alive() and proc.pid:
            return int(proc.pid)
    except Exception:
        return None
    return None


def _worker_pids() -> list[int]:
    """Live worker pids (best effort)."""
    with _WORKER_LOCK:
        procs = list(_POOL_ALL)
    return sorted(p for p in (_pid_of(proc) for proc in procs) if p is not None)


def _pool_busy_message(name: str, deadline: float) -> str:
    """A call that never got to run its document: no worker freed up in time."""
    size = _pool_size()
    secs = int(deadline) if float(deadline).is_integer() else deadline
    noun = "worker was" if size == 1 else "workers were"
    return (
        f"{name} no worker became free within {secs} s "
        f"(JUBARTE_MCP_WORKERS={size} {noun} busy); "
        "very long paragraphs are slow, see issue #189"
    )


def _run_engine_op(op: str, args: tuple[Any, ...], name: str) -> Any:
    """Run one engine op in a pool worker, bounded by the deadline.

    Results cross the process boundary as plain data (bytes, str, dicts,
    lists). A worker crash or timeout is a ToolError, never a hang. A
    deadline kill drops only the worker it killed; other calls keep
    their workers.

    A call owns its worker from checkout to release (an owner token under
    _WORKER_LOCK). The reply-read timer kills only when the owner is still
    the call that armed it and the reader has not finished. FIFO waiter
    tickets keep later calls from overtaking a queued one.
    """
    global _POOL_TOTAL, _CALL_SEQ
    deadline = _deadline_s()
    end = time.monotonic() + deadline
    desired = _pool_size()
    with _WORKER_LOCK:
        _CALL_SEQ += 1
        call_id = _CALL_SEQ
    reader_done = threading.Event()
    waited = False
    ticket: Any = object()
    in_queue = False
    # Take an idle worker, start one if the pool has room, or wait for one.
    # The deadline is checked at the top of the loop, before taking an idle
    # worker: a waiter at or past its deadline never takes, uses or kills
    # a worker — it answers the busy-pool error and leaves the worker alone.
    with _WORKER_LOCK:
        proc: Any = None
        conn: Any = None
        acquire_remaining = deadline
        while True:
            remaining = end - time.monotonic()
            if remaining <= 0:
                if in_queue:
                    try:
                        _POOL_WAITERS.remove(ticket)
                    except ValueError:
                        pass
                raise ToolError(_pool_busy_message(name, deadline))
            if in_queue and _POOL_WAITERS and _POOL_WAITERS[0] is not ticket:
                waited = True
                _POOL_COND.wait(timeout=min(remaining, 0.05))
                continue
            if _POOL_IDLE and (
                (in_queue and _POOL_WAITERS and _POOL_WAITERS[0] is ticket) or (not in_queue and not _POOL_WAITERS)
            ):
                candidate_proc, candidate_conn = _POOL_IDLE.pop()
                try:
                    alive = candidate_proc.is_alive()
                except Exception:
                    alive = False
                if not alive:
                    try:
                        candidate_conn.close()
                    except Exception:
                        pass
                    _WORKER_OWNER.pop(candidate_proc, None)
                    _POOL_ALL.discard(candidate_proc)
                    _POOL_TOTAL = max(0, _POOL_TOTAL - 1)
                    _POOL_LIFELINES.pop(candidate_proc, None)
                    continue
                proc, conn = candidate_proc, candidate_conn
                _WORKER_OWNER[proc] = call_id
                acquire_remaining = end - time.monotonic()
                if in_queue:
                    try:
                        _POOL_WAITERS.remove(ticket)
                    except ValueError:
                        pass
                    in_queue = False
                if acquire_remaining <= 0:
                    # No time left: hand the worker back, do not run or kill.
                    _release_worker_locked(proc, conn)
                    raise ToolError(_pool_busy_message(name, deadline))
                break
            if proc is not None:
                break
            if _POOL_TOTAL < desired and (
                (in_queue and _POOL_WAITERS and _POOL_WAITERS[0] is ticket) or (not in_queue and not _POOL_WAITERS)
            ):
                proc, conn = _spawn_worker_locked()
                _WORKER_OWNER[proc] = call_id
                acquire_remaining = end - time.monotonic()
                if in_queue:
                    try:
                        _POOL_WAITERS.remove(ticket)
                    except ValueError:
                        pass
                    in_queue = False
                if acquire_remaining <= 0:
                    _release_worker_locked(proc, conn)
                    raise ToolError(_pool_busy_message(name, deadline))
                break
            if not in_queue:
                _POOL_WAITERS.append(ticket)
                in_queue = True
            waited = True
            _POOL_COND.wait(timeout=min(remaining, 0.05))
    ran_document = not waited
    if waited and acquire_remaining < 0.25:
        # The worker freed up (or was spawned) with no time left: the
        # document never really ran, so this is a busy-pool error. The
        # worker is healthy — hand it back instead of killing it.
        with _WORKER_LOCK:
            _release_worker_locked(proc, conn)
        raise ToolError(_pool_busy_message(name, deadline))

    def _busy_after_wait() -> bool:
        # A call that spent its budget queueing and then expired while its
        # op ran never got a fair run: report the pool, not the document.
        return waited and acquire_remaining < max(0.5, deadline * 0.2)

    global _WORKER_SEQ
    _WORKER_SEQ += 1
    seq = _WORKER_SEQ
    try:
        conn.send((seq, op, args, {}))
    except Exception as exc:
        with _WORKER_LOCK:
            reader_done.set()
            _drop_worker_locked(proc, conn)
        raise ToolError(f"{name} engine worker failed: {exc}") from exc
    ran_document = True
    # Wait for the matching reply without hanging on a busy worker:
    # poll in small slices so expiry kills the worker promptly.
    while True:
        remaining = end - time.monotonic()
        if remaining <= 0:
            with _WORKER_LOCK:
                reader_done.set()
                _drop_worker_locked(proc, conn)
            if _busy_after_wait():
                raise ToolError(_pool_busy_message(name, deadline))
            raise ToolError(_deadline_message(name, deadline))
        try:
            if conn.poll(min(remaining, 0.05)):
                break
        except Exception:
            with _WORKER_LOCK:
                reader_done.set()
                _drop_worker_locked(proc, conn)
            if _busy_after_wait():
                raise ToolError(_pool_busy_message(name, deadline))
            raise ToolError(_deadline_message(name, deadline))
        # Nudge a dead worker so a crash surfaces as an error, not a hang.
        try:
            alive = proc.is_alive() if proc is not None else False
        except Exception:
            alive = False
        try:
            readable = conn.poll(0)
        except Exception:
            readable = False
        if not alive and not readable:
            # Give a crashing worker a moment to deliver its error.
            time.sleep(0.05)
            try:
                if conn.poll(0):
                    break
            except Exception:
                pass
            with _WORKER_LOCK:
                reader_done.set()
                _drop_worker_locked(proc, conn)
            raise ToolError(_crash_message(name, proc))
    cap = _reply_cap_bytes()
    # The deadline covers the read too: arm a kill for the remaining time
    # before blocking in recv_bytes(). A stalled worker (header sent, body
    # drip-fed) would otherwise block past the deadline. The kill closes
    # the pipe, so the blocked read returns with EOF/OSError, which maps
    # to the deadline error below, not to "crashed".
    remaining = end - time.monotonic()
    if remaining <= 0:
        with _WORKER_LOCK:
            reader_done.set()
            _drop_worker_locked(proc, conn)
        if _busy_after_wait():
            raise ToolError(_pool_busy_message(name, deadline))
        raise ToolError(_deadline_message(name, deadline))
    timed_out = threading.Event()

    def _kill_on_timeout() -> None:
        with contextlib.suppress(Exception):
            with _WORKER_LOCK:
                if reader_done.is_set():
                    return
                if _WORKER_OWNER.get(proc) != call_id:
                    # Stale: the call already returned (its worker is idle
                    # or owned by another call). Touch nothing.
                    return
                timed_out.set()
                # Close first so the blocked read unblocks even if the
                # drop below ever skips bookkeeping; then drop.
                if conn is not None:
                    with contextlib.suppress(Exception):
                        conn.close()
                _drop_worker_locked(proc, conn)

    timer = threading.Timer(remaining, _kill_on_timeout)
    timer.daemon = True
    timer.start()
    try:
        raw = conn.recv_bytes(maxlength=cap + _REPLY_MARGIN)
    except Exception as exc:
        with _WORKER_LOCK:
            reader_done.set()
            if _WORKER_OWNER.get(proc) == call_id and proc in _POOL_ALL:
                _drop_worker_locked(proc, conn)
            elif _WORKER_OWNER.get(proc) == call_id:
                _drop_worker_locked(proc, conn)
        if timed_out.is_set():
            if _busy_after_wait():
                raise ToolError(_pool_busy_message(name, deadline)) from exc
            raise ToolError(_deadline_message(name, deadline)) from exc
        if isinstance(exc, _mp.BufferTooShort):
            raise ToolError(_reply_too_large_message(cap)) from exc
        if isinstance(exc, (EOFError, ConnectionResetError, BrokenPipeError, OSError)):
            raise ToolError(_crash_message(name, proc)) from exc
        raise ToolError(f"{name} engine worker failed: {exc}") from exc
    finally:
        timer.cancel()
        reader_done.set()
    if timed_out.is_set():
        with _WORKER_LOCK:
            if _WORKER_OWNER.get(proc) == call_id:
                _drop_worker_locked(proc, conn)
        if _busy_after_wait():
            raise ToolError(_pool_busy_message(name, deadline))
        raise ToolError(_deadline_message(name, deadline))
    try:
        got_seq, ok, payload = pickle.loads(raw)
    except Exception as exc:
        with _WORKER_LOCK:
            _drop_worker_locked(proc, conn)
        raise ToolError(_crash_message(name, proc)) from exc
    if time.monotonic() > end:
        # The deadline covers the whole call: poll, read, and decode.
        with _WORKER_LOCK:
            _drop_worker_locked(proc, conn)
        if _busy_after_wait() and not ran_document:
            raise ToolError(_pool_busy_message(name, deadline))
        if _busy_after_wait():
            raise ToolError(_pool_busy_message(name, deadline))
        raise ToolError(_deadline_message(name, deadline))
    if got_seq != seq:
        with _WORKER_LOCK:
            _drop_worker_locked(proc, conn)
        raise ToolError(f"{name} engine worker failed: out-of-order reply")
    if not ok:
        # An engine refusal (e.g. invalid package) surfaces as a ToolError;
        # the worker is healthy and returns to the pool.
        with _WORKER_LOCK:
            _release_worker_locked(proc, conn)
        raise ToolError(str(payload))
    with _WORKER_LOCK:
        _release_worker_locked(proc, conn)
    return payload


def _declared_is_xml(content_type: str) -> bool:
    """Whether a declared content type names XML, in any form (`*/xml`, `*+xml`).

    A substring is not enough: every OOXML type contains `openxmlformats`.
    """
    base = content_type.lower().split(";", 1)[0].strip()
    return base.endswith("/xml") or base.endswith("+xml")


def _sniff_is_xml(sample: bytes) -> bool:
    """Whether leading bytes look like XML: optional BOM/whitespace, then `<`.

    UTF-32 (`FF FE 00 00`, `00 00 FE FF`) BOMs are checked before UTF-16
    (`FF FE`, `FE FF`), then UTF-8 (`EF BB BF`); `<` encoded without a BOM
    as UTF-16LE (`3C 00`) or UTF-16BE (`00 3C`) is also recognized.
    Whatever the declared type, a part whose bytes sniff as XML is
    kept byte-for-byte, never replaced by a stand-in.
    """
    if sample.startswith(b"\xff\xfe\x00\x00") or sample.startswith(b"\x00\x00\xfe\xff"):
        return True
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
    too_large_xml = (
        f"{name} is too large to preview or read through MCP "
        f"(XML {xml_limit // 1024} KiB budget exceeded); use a smaller document"
    )
    too_large_compressed = (
        f"{name} is too large to preview or read through MCP "
        f"(compressed {_PREVIEW_COMPRESSED_LIMIT // (1024 * 1024)} MiB budget exceeded); "
        f"use a smaller document"
    )
    too_large_entries = (
        f"{name} is too large to preview or read through MCP "
        f"({_PREVIEW_ENTRIES} entry budget exceeded); use a smaller document"
    )
    too_large_binary = (
        f"{name} is too large to preview or read through MCP "
        f"(binary {_PREVIEW_BINARY_LIMIT // (1024 * 1024 * 1024)} GiB budget exceeded); "
        f"use a smaller document"
    )
    if len(data) > _PREVIEW_COMPRESSED_LIMIT:
        raise ToolError(too_large_compressed)
    try:
        with zipfile.ZipFile(BytesIO(data)) as package:
            parts = package.infolist()
            if len(parts) > _PREVIEW_ENTRIES:
                raise ToolError(too_large_entries)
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
            if xml_total > xml_limit:
                raise ToolError(too_large_xml)
            if binary_total > _PREVIEW_BINARY_LIMIT:
                raise ToolError(too_large_binary)
            if binary_total == 0:
                # Nothing to replace: hand the engine the untouched bytes so
                # the view (including its sha256) is byte-identical.
                return data, xml_total
            out = BytesIO()
            with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as dest:
                for info, is_xml, declared in kinds:
                    # Deterministic rebuild: a fixed DOS date on every entry,
                    # so two calls on one unchanged file agree byte for byte.
                    entry = zipfile.ZipInfo(info.filename, date_time=_FIXED_DATE_TIME)
                    entry.compress_type = zipfile.ZIP_DEFLATED
                    if info.filename.endswith("/"):
                        dest.writestr(entry, b"")
                    elif is_xml:
                        dest.writestr(entry, package.read(info))
                    elif declared in _IMAGE_CONTENT_TYPES or declared.startswith("image/"):
                        dest.writestr(entry, _STAND_IN_PNG)
                    elif info.file_size <= _KEEP_BINARY_BYTES:
                        dest.writestr(entry, package.read(info))
                    else:
                        dest.writestr(entry, b"")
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

    def _get(change: Any, key: str) -> Any:
        if isinstance(change, dict):
            return change.get(key)
        return getattr(change, key, None)

    for change in changes:
        kind = _get(change, "kind")
        if kind in ("insertion", "replacement"):
            counts["inserted"] += 1
        if kind in ("deletion", "replacement"):
            counts["deleted"] += 1
        if kind == "formatting":
            counts["formatted"] += 1
        if kind == "move":
            # Word names moves per story: a body move1 and a footnote move1
            # are two moves. A change id carries its story (`footnotes.r7`).
            cid = _get(change, "id")
            mname = _get(change, "move_name")
            moves.add(f"{_story(cid)}\0{mname}" if mname else cid)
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
    _install_shutdown_hooks()
    _warm_pool_in_background()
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
            msg = str(exc)
            if xml_limit == _AUDIT_XML_LIMIT and "XML" in msg and "budget exceeded" in msg:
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
        p, rebuilt, data, xml_total = admitted(path)
        original_sha = hashlib.sha256(data).hexdigest()
        if xml_total > _TEXT_PAGE_MARKER_LIMIT:
            markdown, warnings = _run_engine_op("read_view", (rebuilt, p.name, False, None), f"docx_text {p.name}")
            notice = (
                f"note: page markers omitted "
                f"(XML {xml_total // (1024 * 1024)} MiB exceeds "
                f"page-marker budget {_TEXT_PAGE_MARKER_LIMIT // (1024 * 1024)} MiB); text is complete.\n"
            )
            markdown = _with_original_sha(markdown, original_sha)
            return notice + _image_stand_ins(markdown) + "".join(f"warning: {w}\n" for w in warnings)
        markdown, warnings = _run_engine_op("read_view", (rebuilt, p.name, True, None), f"docx_text {p.name}")
        markdown = _with_original_sha(markdown, original_sha)
        return _image_stand_ins(markdown) + "".join(f"warning: {w}\n" for w in warnings)

    @mcp.tool(annotations=_READ)
    def docx_inspect(path: str) -> dict[str, Any]:
        """The engine snapshot: summary, paragraphs with ids, styles, runs and limitations, stories."""
        p, rebuilt, data, _xml_total = admitted(path)
        snapshot = _run_engine_op("inspect", (rebuilt,), f"docx_inspect {p.name}")
        # Report the user's file sha, not the stand-in rebuild's (finding 8).
        snapshot["source_sha256"] = hashlib.sha256(data).hexdigest()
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
        return _run_engine_op("changes", (rebuilt, p.name), f"docx_changes {p.name}")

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
        base = load(original) if original is not None else None
        if not hasattr(Document, "validate"):
            raise missing("validate")
        if (base is None) != (author is None):
            raise ToolError("original and author go together")
        if not rules:
            findings = list(_run_engine_op("validate", (rebuilt, p.name), f"docx_validate {p.name}"))
            if base is not None and author is not None:
                findings.extend(
                    _run_engine_op(
                        "audit_tracked",
                        (rebuilt, p.name, base.to_bytes(), author),
                        f"docx_validate {p.name}",
                    )
                )
            return findings

        jsonl, _text, _failed = _run_engine_op(
            "validate_run",
            (rebuilt, rules, None if base is None else base.to_bytes(), author),
            f"docx_validate {p.name}",
        )
        return [json.loads(line) for line in jsonl.splitlines()]

    @mcp.tool(annotations=_READ)
    def docx_comments(path: str) -> list[dict[str, Any]]:
        """Comment records in path: id, author, date, anchor and text."""
        p, rebuilt, _data, _xml_total = admitted(path)
        if not hasattr(Document, "comments"):
            raise missing("comments")
        return _run_engine_op("comments", (rebuilt, p.name), f"docx_comments {p.name}")

    @mcp.tool(annotations=_READ)
    def docx_audit(path: str, rules: list[str] | None = None) -> list[dict[str, Any]]:
        """Accessibility, style and structure findings for path, each with its paragraph id; rules names rule sets (a11y, style, structure) or codes (default: every rule)."""
        p, rebuilt, _data, _xml_total = admitted(path, _AUDIT_XML_LIMIT)
        if not hasattr(Document, "audit"):
            raise missing("audit")
        return _run_engine_op("audit", (rebuilt, p.name, rules), f"docx_audit {p.name}")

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
        changes = _run_engine_op("changes", (rebuilt, p.name), f"docx_view {p.name}")
        counts = change_counts(changes)
        summary = ", ".join(f"{n} {k}" for k, n in counts.items() if n) or "no tracked changes"
        return CallToolResult(
            content=[TextContent(type="text", text=f"Showing {relative(p)}: {summary}. Read it with docx_text.")],
            structured_content={"path": relative(p)},
        )

    @mcp.tool(annotations=_READ, meta=_APP_ONLY)
    def docx_preview(path: str, view: Literal["tracked", "accepted", "original"] = "tracked") -> CallToolResult:
        """The document card's own read (hidden from the model in MCP Apps hosts): Markdown for the paginated reader, move kinds and change counts; `view` accepted or original is the engine's own accept or reject of every change. A model should call docx_text instead."""
        p = contained(path)
        _p, rebuilt, data, _xml_total = admitted(relative(p))
        track = {"tracked": None, "accepted": "accept", "original": "reject"}[view]
        markdown, warnings = _run_engine_op("read_view", (rebuilt, None, False, track), f"docx_preview {p.name}")
        original_sha = hashlib.sha256(data).hexdigest()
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
            "counts": change_counts(_run_engine_op("changes", (rebuilt, p.name), f"docx_preview {p.name}")),
        }
        if len(json.dumps(preview, ensure_ascii=False).encode()) > _PREVIEW_LIMIT:
            raise ToolError(f"{p.name} is too large to preview or read through MCP; use a smaller document")
        c = preview["counts"]
        text = f"{p.name}: {c['inserted']} inserted, {c['deleted']} deleted, {c['moved']} moved, {c['formatted']} formatted."
        return CallToolResult(content=[TextContent(type="text", text=text)], structured_content=preview)

    return mcp


def main(argv: list[str] | None = None) -> int:
    """Serve the tools over stdio until the client closes the stream."""
    _install_shutdown_hooks()
    _install_sigterm_handler()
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
