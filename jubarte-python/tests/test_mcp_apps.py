# SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
#
# SPDX-License-Identifier: Apache-2.0

"""jubarte-mcp as an MCP App: the document card resource, docx_view and
the app-only docx_preview it reads documents through."""

from __future__ import annotations

import contextlib
import os
import signal
import time
from importlib import resources
from io import BytesIO
from pathlib import Path
from typing import Any
from zipfile import ZipFile, ZipInfo

import pytest

pytest.importorskip("mcp")
import anyio
from jubarte import _native
from jubarte import mcp_server as server
from jubarte.mcp_server import UI_MIME, UI_URI, build_server
from mcp import Client
from test_document import W, make_document

MODEL_ONLY = {"docx_edit", "docx_render", "docx_compare", "docx_accept", "docx_reject"}
CARDS = {"docx_text", "docx_compare", "docx_edit", "docx_view"}


def session(root: Path, go: Any) -> Any:
    async def run() -> Any:
        async with Client(build_server(root=root)) as client:
            return await go(client)

    return anyio.run(run)


def call(root: Path, *calls: tuple[str, dict[str, Any]]) -> list[Any]:
    return session(root, lambda c: _all(c, calls))


async def _all(client: Any, calls: Any) -> list[Any]:
    return [await client.call_tool(name, args) for name, args in calls]


@contextlib.contextmanager
def _within(seconds: int = 60) -> Any:
    """Fail instead of hanging: a ~60 s SIGALRM around big-text engine calls.

    `docx_text` asks for page markers by default, which runs the full page
    layout pass; on megabytes of text that takes minutes, so a regression
    would stall the suite instead of failing. No pytest-timeout plugin is
    installed, so the tests carry their own alarm (POSIX only; elsewhere
    the block runs unguarded).
    """
    if not hasattr(signal, "SIGALRM"):
        yield
        return

    def _expired(_signum: int, _frame: Any) -> None:
        raise TimeoutError(f"big-text read exceeded {seconds} s")

    previous = signal.signal(signal.SIGALRM, _expired)
    signal.alarm(seconds)
    try:
        yield
    finally:
        signal.alarm(0)
        signal.signal(signal.SIGALRM, previous)


def tools(root: Path) -> dict[str, Any]:
    async def go(client: Any) -> Any:
        return {t.name: t for t in (await client.list_tools()).tools}

    return session(root, go)


def ui_meta(tool: Any) -> dict[str, Any]:
    return (tool.meta or {}).get("ui", {})


def package(body: str, notes: dict[str, str | bytes] | None = None) -> bytes:
    """A minimal package whose body is `body` (inner XML of w:body)."""
    overrides = '<Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>'
    parts: dict[str, str | bytes] = {
        "[Content_Types].xml": (
            '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">'
            '<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>'
            '<Default Extension="xml" ContentType="application/xml"/>'
            '<Default Extension="png" ContentType="image/png"/>'
            f"{overrides}</Types>"
        ),
        "_rels/.rels": (
            '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
            '<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>'
            "</Relationships>"
        ),
        "word/document.xml": f'<w:document xmlns:w="{W}"><w:body>{body}<w:sectPr/></w:body></w:document>',
    }
    parts.update(notes or {})
    data = BytesIO()
    with ZipFile(data, "w") as zf:
        for path, content in parts.items():
            zf.writestr(ZipInfo(path), content)
    return data.getvalue()


# A move as Word writes it: named range marks around each side.
MOVE = (
    '<w:p><w:moveFromRangeStart w:id="1" w:author="A" w:date="2026-01-01T00:00:00Z" w:name="move1"/>'
    '<w:moveFrom w:id="7" w:author="A" w:date="2026-01-01T00:00:00Z"><w:r><w:t>Moved clause.</w:t></w:r></w:moveFrom>'
    '<w:moveFromRangeEnd w:id="1"/></w:p>'
    "<w:p><w:r><w:t>Middle.</w:t></w:r></w:p>"
    '<w:p><w:moveToRangeStart w:id="2" w:author="A" w:date="2026-01-01T00:00:00Z" w:name="move1"/>'
    '<w:moveTo w:id="8" w:author="A" w:date="2026-01-01T00:00:00Z"><w:r><w:t>Moved clause.</w:t></w:r></w:moveTo>'
    '<w:moveToRangeEnd w:id="2"/></w:p>'
)


def write_pair(root: Path) -> None:
    (root / "a.docx").write_bytes(make_document("The fee is ten."))
    (root / "b.docx").write_bytes(make_document("The fee is twelve."))


# -- the resource ---------------------------------------------------------


def test_the_card_is_a_resource_read_as_an_mcp_app(tmp_path: Path) -> None:
    async def go(client: Any) -> Any:
        listed = (await client.list_resources()).resources
        read = await client.read_resource(UI_URI)
        return listed, read

    listed, read = session(tmp_path, go)
    assert UI_URI == "ui://jubarte/document.html"
    assert any(str(r.uri) == UI_URI and r.mime_type == UI_MIME for r in listed)
    (item,) = read.contents
    assert str(item.uri) == UI_URI
    assert item.mime_type == UI_MIME == "text/html;profile=mcp-app"
    assert item.text.startswith("<!doctype html>"), item.text[:80]
    assert "Apache-2.0" in item.text[:2048]
    # The host builds the iframe's CSP from the content item, not the listing.
    meta = (item.meta or {}).get("ui", {})
    assert meta.get("prefersBorder") is True
    assert meta.get("csp") == {}


def test_the_card_ships_inside_the_package() -> None:
    html = resources.files("jubarte").joinpath("ui/document.html").read_text(encoding="utf-8")
    assert html.startswith("<!doctype html>")
    assert len(html.encode()) < 3 * 1024 * 1024
    # Nothing in it is fetched: no absolute or protocol-relative asset URLs.
    for needle in (
        'src="http',
        "src='http",
        'href="http',
        "url(http",
        "url(//",
        'src="//',
        "url('/fonts",
        "url(/fonts",
    ):
        assert needle not in html, needle


# -- tool metadata --------------------------------------------------------


def test_the_document_tools_open_the_card(tmp_path: Path) -> None:
    listed = tools(tmp_path)
    for name in CARDS:
        assert ui_meta(listed[name]).get("resourceUri") == UI_URI, name


def test_a_view_cannot_call_the_tools_that_write(tmp_path: Path) -> None:
    listed = tools(tmp_path)
    for name in MODEL_ONLY:
        assert ui_meta(listed[name]).get("visibility") == ["model"], name
    assert ui_meta(listed["docx_preview"]).get("visibility") == ["app"]


def test_docx_view_is_an_antigravity_side_panel_and_page(tmp_path: Path) -> None:
    view = tools(tmp_path)["docx_view"]
    assert view.annotations and view.annotations.read_only_hint
    entry = (view.meta or {}).get("com.google.antigravity/ui", {})
    assert set(entry.get("entrypoints", [])) == {"aux_pane", "global"}
    assert entry.get("title") == "Jubarte"
    preview = tools(tmp_path)["docx_preview"]
    assert preview.annotations and preview.annotations.read_only_hint
    assert "docx_text" in (preview.description or ""), "a model that sees it is sent to docx_text"


# -- docx_preview ---------------------------------------------------------


def test_preview_carries_the_readers_markdown_and_the_change_counts(tmp_path: Path) -> None:
    write_pair(tmp_path)
    compared, changes, preview = call(
        tmp_path,
        (
            "docx_compare",
            {
                "original": "a.docx",
                "modified": "b.docx",
                "out": "r.docx",
                "author": "T",
                "date": "2026-01-01T00:00:00Z",
            },
        ),
        ("docx_changes", {"path": "r.docx"}),
        ("docx_preview", {"path": "r.docx"}),
    )
    assert not compared.is_error and not preview.is_error, preview
    s = preview.structured_content
    data = (tmp_path / "r.docx").read_bytes()
    # Exactly what jubarte-app hands its reader.
    assert s["markdown"] == _native.read_view(data, page_markers=False)[0]
    assert "{++" in s["markdown"] and "{--" in s["markdown"]
    assert s["name"] == "r.docx" and s["path"] == "r.docx"
    assert s["sha256"] == _native.source_sha256(data)
    kinds = [c["kind"] for c in changes.structured_content["result"]]
    want_ins = sum(k in ("insertion", "replacement") for k in kinds)
    want_del = sum(k in ("deletion", "replacement") for k in kinds)
    assert s["counts"]["inserted"] == want_ins > 0
    assert s["counts"]["deleted"] == want_del > 0
    # A model or a host without the card still gets words.
    assert preview.content[0].type == "text" and "r.docx" in preview.content[0].text


def test_preview_maps_moves_by_story_as_the_desk_does(tmp_path: Path) -> None:
    (tmp_path / "m.docx").write_bytes(package(MOVE))
    (preview,) = call(tmp_path, ("docx_preview", {"path": "m.docx"}))
    assert not preview.is_error, preview
    s = preview.structured_content
    assert s["revision_kinds"] == {"body:rev:7": "movedel", "body:rev:8": "moveins"}
    assert s["counts"]["moved"] == 1


def test_move_kinds_read_every_story_and_ignore_range_marks() -> None:
    notes = {
        "word/footnotes.xml": f'<w:footnotes xmlns:w="{W}"><w:footnote w:id="1"><w:p><w:moveTo w:id="3"><w:r><w:t>x</w:t></w:r></w:moveTo></w:p></w:footnote></w:footnotes>',
        "word/endnotes.xml": f"<w:endnotes xmlns:w=\"{W}\"><w:endnote w:id='1'><w:p><w:moveFrom w:id='4'/></w:p></w:endnote></w:endnotes>",
    }
    body = MOVE + '<w:p><w:moveToRangeStart w:id="99" w:name="m"/><w:moveFromRangeEnd w:id="98"/></w:p>'
    kinds = server.move_kinds(package(body, notes))
    assert kinds == {
        "body:rev:7": "movedel",
        "body:rev:8": "moveins",
        "footnotes:rev:3": "moveins",
        "endnotes:rev:4": "movedel",
    }


def test_move_kinds_decode_character_references_in_the_id() -> None:
    # #41: w:id="&#55;" is id 7 to every XML reader, the engine included.
    body = MOVE.replace('w:id="7"', 'w:id="&#55;"').replace('w:id="8"', 'w:id="&#x38;"')
    assert body != MOVE
    kinds = server.move_kinds(package(body))
    assert kinds == {"body:rev:7": "movedel", "body:rev:8": "moveins"}
    assert server.move_kinds(package(MOVE.replace('w:id="7"', 'w:id="&amp;7"'))).get("body:rev:&7") == "movedel"


def test_preview_refuses_a_path_outside_root_and_a_preview_too_big(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = tmp_path / "root"
    root.mkdir()
    (tmp_path / "out.docx").write_bytes(make_document("x"))
    (root / "in.docx").write_bytes(make_document("long " * 200))
    (outside,) = call(root, ("docx_preview", {"path": "../out.docx"}))
    assert outside.is_error and "outside root" in outside.content[0].text
    monkeypatch.setattr(server, "_PREVIEW_LIMIT", 256)
    (big,) = call(root, ("docx_preview", {"path": "in.docx"}))
    assert big.is_error and "too large" in big.content[0].text


def test_preview_limit_counts_the_serialized_utf8_payload(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    (tmp_path / "cjk.docx").write_bytes(make_document("契約" * 100))
    (ok,) = call(tmp_path, ("docx_preview", {"path": "cjk.docx"}))
    size = len(server.json.dumps(ok.structured_content, ensure_ascii=False).encode())
    monkeypatch.setattr(server, "_PREVIEW_LIMIT", size - 1)
    (refused,) = call(tmp_path, ("docx_preview", {"path": "cjk.docx"}))
    assert refused.is_error


@pytest.mark.integration
@pytest.mark.parametrize("view", ["tracked", "accepted", "original"])
@pytest.mark.parametrize(
    "main_part", ["word/document.xml", "word/document.XML", "word/main.part", "word/media/main.png"]
)
def test_preview_rejects_expanded_text_before_engine_work(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, view: str, main_part: str
) -> None:
    """K51: a tiny compressed DOCX can expand past the preview budget."""
    from zipfile import ZIP_DEFLATED

    raw = make_document("ordinary text " * 2_600_000)
    compressed = BytesIO()
    with ZipFile(BytesIO(raw)) as source, ZipFile(compressed, "w", compression=ZIP_DEFLATED) as dest:
        for info in source.infolist():
            name = main_part if info.filename == "word/document.xml" else info.filename
            content = source.read(info)
            if info.filename == "word/document.xml" and main_part == "word/media/main.png":
                content = b"\x89PNG\r\n\x1a\n" + content
            if info.filename in ("[Content_Types].xml", "_rels/.rels"):
                content = content.replace(b"word/document.xml", main_part.encode())
            dest.writestr(name, content)
    data = compressed.getvalue()
    assert len(data) < 128 * 1024
    (tmp_path / "large.docx").write_bytes(data)
    calls: list[str] = []

    def read_view(*args: Any, **kwargs: Any) -> tuple[str, list[str]]:
        calls.append("read_view")
        return "ordinary text " * 2_600_000, []

    def changes(doc: Any) -> list[Any]:
        calls.append("changes")
        return []

    def moves(data: bytes) -> dict[str, str]:
        calls.append("moves")
        return {}

    monkeypatch.setattr(_native, "read_view", read_view)
    monkeypatch.setattr(server.Document, "changes", changes)
    monkeypatch.setattr(server, "move_kinds", moves)
    for _ in range(2):
        (preview,) = call(tmp_path, ("docx_preview", {"path": "large.docx", "view": view}))
        assert preview.is_error and "too large" in preview.content[0].text
    assert calls == [], "oversized input reached rendering or revision enumeration"


@pytest.mark.parametrize("budget", ["compressed", "xml", "entries"])
def test_preview_package_budget_counts_xml_and_relationships(budget: str, monkeypatch: pytest.MonkeyPatch) -> None:
    """Binary pictures are exempt from expansion; all XML members count."""
    data = package(
        "<w:p/>",
        {
            "word/media/image.png": b"\x89PNG\r\n\x1a\n" + b"x" * 4096,
            "word/extra.xml": "<extra/>",
            "word/_rels/extra.rels": "<Relationships/>",
        },
    )
    with ZipFile(BytesIO(data)) as archive:
        sizes = {
            "compressed": ("_PREVIEW_COMPRESSED_LIMIT", len(data)),
            "xml": (
                "_PREVIEW_XML_LIMIT",
                sum(p.file_size for p in archive.infolist() if p.filename.endswith((".xml", ".rels"))),
            ),
            "entries": ("_PREVIEW_ENTRIES", len(archive.infolist())),
        }
    attr, size = sizes[budget]
    monkeypatch.setattr(server, attr, size)
    server._check_preview_budget(data, "a.docx")
    monkeypatch.setattr(server, attr, size - 1)
    with pytest.raises(server.ToolError, match="too large to preview"):
        server._check_preview_budget(data, "a.docx")


@pytest.mark.parametrize(
    "part", ["word/document.XML", "word/_rels/document.RELS", "custom/data.part", "word/media/data.png"]
)
def test_preview_budget_counts_xml_by_content_not_name(part: str, monkeypatch: pytest.MonkeyPatch) -> None:
    """Admission sniffs content: XML bytes count wherever they hide, binary bytes never do."""
    xml = BytesIO()
    with ZipFile(xml, "w") as archive:
        archive.writestr(part, "<xml>ordinary text</xml>")
    monkeypatch.setattr(server, "_PREVIEW_XML_LIMIT", 22)
    with pytest.raises(server.ToolError, match="too large to preview"):
        server._check_preview_budget(xml.getvalue(), "a.docx")
    binary = BytesIO()
    with ZipFile(binary, "w") as archive:
        archive.writestr(part, b"\x89PNG\r\n\x1a\n" + b"x" * 64)
    monkeypatch.setattr(server, "_PREVIEW_XML_LIMIT", 22)
    server._check_preview_budget(binary.getvalue(), "a.docx")


def test_preview_budget_exempts_sniffed_binary_media(monkeypatch: pytest.MonkeyPatch) -> None:
    """Binary bytes stay exempt whatever the declared type claims."""
    data = package(
        "<w:p/>",
        {
            "[Content_Types].xml": '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="bin" ContentType="image/png"/></Types>',
            "word/media/picture.bin": b"payload" * 1024,
        },
    )
    monkeypatch.setattr(server, "_PREVIEW_XML_LIMIT", 1024)
    server._check_preview_budget(data, "a.docx")


@pytest.mark.parametrize(
    ("part", "prefix", "counts"),
    [
        ("word/media/picture.XML", b"\x89PNG\r\n\x1a\n", False),
        ("word/media/picture.RELS", b"\x89PNG\r\n\x1a\n", False),
        ("word/picture.png", b"\x89PNG\r\n\x1a\n", False),
        ("word/media/picture.bin", b"RIFFxxxxWAVE", False),
        ("word/media/picture.bin", b"RIFF", False),
        ("word/media/picture.svg", b"<svg/>", True),
    ],
)
def test_preview_budget_sniffs_each_part(part: str, prefix: bytes, counts: bool) -> None:
    """Binary bytes are exempt even under XML names; XML bytes count even under media names."""
    data = BytesIO()
    with ZipFile(data, "w") as archive:
        archive.writestr(part, prefix)
    if counts:
        with pytest.raises(server.ToolError, match="too large to preview"):
            with pytest.MonkeyPatch().context() as m:
                m.setattr(server, "_PREVIEW_XML_LIMIT", len(prefix) - 1)
                server._check_preview_budget(data.getvalue(), "a.docx")
    else:
        with pytest.MonkeyPatch().context() as m:
            m.setattr(server, "_PREVIEW_XML_LIMIT", 0)
            server._check_preview_budget(data.getvalue(), "a.docx")


def test_preview_budget_counts_media_bytes_used_as_xml() -> None:
    """XML bytes under a media name count however the part is declared or related."""
    data = package(
        "<w:p/>",
        {
            "[Content_Types].xml": '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="png" ContentType="image/png"/></Types>',
            "word/_rels/document.xml.rels": '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="media/data.png"/></Relationships>',
            "word/media/data.png": b"<xml>" + b"text" * 1024 + b"</xml>",
        },
    )
    with pytest.MonkeyPatch().context() as m:
        m.setattr(server, "_PREVIEW_XML_LIMIT", 2048)
        with pytest.raises(server.ToolError, match="too large to preview"):
            server._check_preview_budget(data, "a.docx")


@pytest.mark.parametrize("xml", ["<broken>", '<!DOCTYPE x [<!ENTITY e "expanded">]><x>&e;</x>'])
def test_preview_budget_refuses_invalid_or_entity_content_types(xml: str) -> None:
    """Relationships are never parsed, so only the content types can refuse metadata."""
    data = package(
        "<w:p/>",
        {"[Content_Types].xml": xml, "word/_rels/document.xml.rels": "<broken>", "word/media/picture.png": b"picture"},
    )
    with pytest.raises(server.ToolError, match="not a valid DOCX package"):
        server._check_preview_budget(data, "a.docx")


@pytest.mark.integration
@pytest.mark.parametrize("main_part", ["word/document.XML", "word/main.part", "word/media/main.png"])
def test_preview_accepts_small_xml_with_nonstandard_main_part(tmp_path: Path, main_part: str) -> None:
    """These names are real engine inputs, not just synthetic budget cases."""
    data = BytesIO()
    with (
        ZipFile(BytesIO(package("<w:p><w:r><w:t>Nonstandard main part</w:t></w:r></w:p>"))) as source,
        ZipFile(data, "w") as dest,
    ):
        for info in source.infolist():
            content = source.read(info)
            if info.filename == "word/document.xml" and main_part == "word/media/main.png":
                content = b"\x89PNG\r\n\x1a\n" + content
            if info.filename in ("[Content_Types].xml", "_rels/.rels"):
                content = content.replace(b"word/document.xml", main_part.encode())
            dest.writestr(main_part if info.filename == "word/document.xml" else info.filename, content)
    (tmp_path / "a.docx").write_bytes(data.getvalue())
    (preview,) = call(tmp_path, ("docx_preview", {"path": "a.docx"}))
    assert not preview.is_error, preview.content[0].text
    assert "Nonstandard main part" in preview.structured_content["markdown"]


def test_preview_package_budget_reports_invalid_zip() -> None:
    with pytest.raises(server.ToolError, match="not a valid DOCX package"):
        server._check_preview_budget(b"not a ZIP", "a.docx")


@pytest.mark.integration
def test_preview_stops_before_revision_work_when_markdown_exceeds_budget(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """Rendering can expand a package that fits the admission budget."""
    (tmp_path / "small.docx").write_bytes(make_document("small"))
    calls: list[str] = []

    def fake_run(op: str, args: tuple[Any, ...], name: str) -> Any:
        if op == "read_view":
            return ("契約" * 100, [])
        calls.append(op)
        return []

    def moves(data: bytes) -> dict[str, str]:
        calls.append("moves")
        return {}

    monkeypatch.setattr("jubarte.mcp_server._run_engine_op", fake_run)
    monkeypatch.setattr(server, "_PREVIEW_LIMIT", 256)
    monkeypatch.setattr(server, "move_kinds", moves)
    (preview,) = call(tmp_path, ("docx_preview", {"path": "small.docx"}))
    assert preview.is_error and "too large" in preview.content[0].text
    assert calls == []


# -- docx_view ------------------------------------------------------------


def test_view_with_a_path_names_the_document_for_the_card(tmp_path: Path) -> None:
    (tmp_path / "a.docx").write_bytes(make_document("The fee is ten."))
    shown, outside = call(tmp_path, ("docx_view", {"path": "a.docx"}), ("docx_view", {"path": "../a.docx"}))
    assert not shown.is_error
    assert shown.structured_content == {"path": "a.docx"}
    assert "a.docx" in shown.content[0].text
    assert outside.is_error and "outside root" in outside.content[0].text


@pytest.mark.integration
@pytest.mark.parametrize("fd_walk", [True, False])
def test_view_without_a_path_lists_the_roots_documents(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, fd_walk: bool
) -> None:
    if fd_walk and not server._FD_WALK:
        pytest.skip("descriptor walk unavailable")
    monkeypatch.setattr(server, "_FD_WALK", fd_walk)
    for rel in [
        "b.docx",
        "a.docx",
        "deep/c.docx",
        "deep/notes.txt",
        ".hidden/x.docx",
        ".scratch/y.docx",
        "node_modules/z.docx",
        "target/t.docx",
        "~$lock.docx",
    ]:
        (tmp_path / rel).parent.mkdir(parents=True, exist_ok=True)
        (tmp_path / rel).write_bytes(make_document("x"))
    outside = tmp_path.parent / f"{tmp_path.name}-outside"
    outside.mkdir()
    (outside / "o.docx").write_bytes(make_document("x"))
    os.symlink(outside, tmp_path / "linked", target_is_directory=True)
    os.symlink(outside / "o.docx", tmp_path / "file-link.docx")

    (listed,) = call(tmp_path, ("docx_view", {}))
    assert not listed.is_error
    s = listed.structured_content
    assert [f["path"] for f in s["files"]] == ["a.docx", "b.docx", "deep/c.docx"]
    assert s["truncated"] is False
    assert all(f["size"] > 0 for f in s["files"])
    assert "a.docx" in listed.content[0].text


def test_view_listing_is_bounded(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    for i in range(5):
        (tmp_path / f"d{i}.docx").write_bytes(make_document("x"))
    monkeypatch.setattr(server, "_LIST_FILES", 3)
    (listed,) = call(tmp_path, ("docx_view", {}))
    s = listed.structured_content
    assert len(s["files"]) == 3 and s["truncated"] is True
    monkeypatch.setattr(server, "_LIST_FILES", 200)
    monkeypatch.setattr(server, "_LIST_VISITS", 2)
    (listed,) = call(tmp_path, ("docx_view", {}))
    assert listed.structured_content["truncated"] is True


def test_view_listing_does_not_follow_a_folder_swapped_for_a_link(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """#12: a folder replaced by a link between its lstat and its scan stays shut."""
    root = tmp_path / "root"
    (root / "sub").mkdir(parents=True)
    (root / "sub" / "inside.docx").write_bytes(make_document("x"))
    outside = tmp_path / "outside"
    outside.mkdir()
    (outside / "private.docx").write_bytes(make_document("x"))

    def swap(target: Any) -> None:
        if str(target).endswith("sub") and not (root / "sub").is_symlink():
            (root / "sub" / "inside.docx").unlink()
            (root / "sub").rmdir()
            os.symlink(outside, root / "sub", target_is_directory=True)

    real_scandir, real_open = os.scandir, os.open

    def scandir(target: Any = ".") -> Any:
        swap(target)
        return real_scandir(target)

    def opener(target: Any, *args: Any, **kwargs: Any) -> int:
        swap(target)
        return real_open(target, *args, **kwargs)

    monkeypatch.setattr(os, "scandir", scandir)
    monkeypatch.setattr(os, "open", opener)
    files, _ = server.list_documents(root.resolve())
    assert [f["path"] for f in files] == []


def test_view_listing_does_not_read_past_its_entry_budget(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    """#13: a wide folder is read only as far as the budget, not read whole and sorted."""
    for i in range(50):
        (tmp_path / f"f{i:02}.txt").write_text("x")
    seen = 0
    real_scandir = os.scandir

    class Counting:
        def __init__(self, it: Any) -> None:
            self.it = it

        def __enter__(self) -> Any:
            return self

        def __exit__(self, *exc: Any) -> None:
            self.it.close()

        def __iter__(self) -> Any:
            nonlocal seen
            for entry in self.it:
                seen += 1
                yield entry

    monkeypatch.setattr(os, "scandir", lambda target=".": Counting(real_scandir(target)))
    monkeypatch.setattr(server, "_LIST_VISITS", 5)
    _, truncated = server.list_documents(tmp_path.resolve())
    assert truncated is True
    assert seen <= 6


@pytest.mark.integration
def test_listing_fallback_refuses_a_swap_after_containment_check(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """K53: path resolution cannot authorize a later path-based scan."""
    root, outside = tmp_path / "root", tmp_path / "outside"
    (root / "sub").mkdir(parents=True)
    outside.mkdir()
    (outside / "private.docx").write_bytes(b"private")
    real_scandir = os.scandir
    scanned: list[str] = []

    def swap_before_scan(target: Any) -> Any:
        scanned.append(str(target))
        if target == root / "sub":
            (root / "sub").rmdir()
            (root / "sub").symlink_to(outside, target_is_directory=True)
        return real_scandir(target)

    monkeypatch.setattr(server, "_FD_WALK", False)
    monkeypatch.setattr(os, "scandir", swap_before_scan)
    files, truncated = server.list_documents(root)
    assert files == [], "fallback exposed an outside filename after the directory swap"
    assert truncated is True
    assert str(root / "sub") in scanned


def _listing_swap_back(tmp_path: Path, monkeypatch: pytest.MonkeyPatch, entry_kind: str) -> Path:
    """K53: restored paths must not authorize cached outside entry metadata."""
    root, outside = tmp_path / "root", tmp_path / "outside"
    (root / "sub").mkdir(parents=True)
    outside.mkdir()
    # An earlier valid entry must also be discarded when the folder fails.
    (root / "sub" / "a.docx").write_bytes(b"inside")
    (outside / "a.docx").hardlink_to(root / "sub" / "a.docx")
    if entry_kind == "directory":
        (outside / "private.docx").mkdir()
        (root / "sub" / "private.docx").mkdir()
        (root / "sub" / "private.docx" / "child.docx").write_bytes(b"inside")
    else:
        (outside / "private.docx").write_bytes(b"outside")
        if entry_kind == "file":
            (root / "sub" / "private.docx").write_bytes(b"inside")
    real_scandir = os.scandir

    class SwapBackScan:
        def __enter__(self) -> Any:
            (root / "sub").rename(root / "saved")
            (root / "sub").symlink_to(outside, target_is_directory=True)
            self.it = real_scandir(root / "sub")
            return self.it

        def __exit__(self, *exc: Any) -> None:
            self.it.close()
            (root / "sub").unlink()
            (root / "saved").rename(root / "sub")

    monkeypatch.setattr(server, "_FD_WALK", False)
    monkeypatch.setattr(
        os, "scandir", lambda target: SwapBackScan() if target == root / "sub" else real_scandir(target)
    )
    return root


@pytest.mark.integration
@pytest.mark.parametrize("entry_kind", ["missing", "file", "directory"])
def test_listing_fallback_refuses_swap_back(tmp_path: Path, monkeypatch: pytest.MonkeyPatch, entry_kind: str) -> None:
    root = _listing_swap_back(tmp_path, monkeypatch, entry_kind)
    files, truncated = server.list_documents(root)
    if entry_kind == "missing":
        # A vanished outside entry is never published. The verified inside
        # hardlink remains safe to list, just as for a concurrent deletion.
        assert [f["path"] for f in files] == ["sub/a.docx"]
        assert truncated is False
    else:
        assert (files, truncated) == ([], True)


@pytest.mark.integration
def test_listing_fallback_swap_back_reports_incomplete(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    root = _listing_swap_back(tmp_path, monkeypatch, "file")
    (result,) = call(root, ("docx_view", {}))
    assert result.structured_content == {"files": [], "truncated": True}
    assert "incomplete" in result.content[0].text.lower()
    assert "No .docx files under the root." not in result.content[0].text


@pytest.mark.integration
def test_listing_fallback_refuses_replaced_empty_folder(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    """Even an empty scan is incomplete when the directory identity changes."""
    (tmp_path / "sub").mkdir()
    real_scandir = os.scandir

    class ReplaceOnExit:
        def __enter__(self) -> Any:
            self.it = real_scandir(tmp_path / "sub")
            return self.it

        def __exit__(self, *exc: Any) -> None:
            self.it.close()
            (tmp_path / "sub").rename(tmp_path / "saved")
            (tmp_path / "sub").mkdir()

    monkeypatch.setattr(server, "_FD_WALK", False)
    monkeypatch.setattr(
        os, "scandir", lambda target: ReplaceOnExit() if target == tmp_path / "sub" else real_scandir(target)
    )
    assert server.list_documents(tmp_path) == ([], True)


@pytest.mark.integration
@pytest.mark.parametrize("location", ["inside", "outside"])
def test_listing_fallback_scan_refuses_directory_links(tmp_path: Path, location: str) -> None:
    root = tmp_path / "root"
    root.mkdir()
    target = root / "target" if location == "inside" else tmp_path / "outside"
    target.mkdir()
    (root / "sub").symlink_to(target, target_is_directory=True)
    with pytest.raises(NotADirectoryError), server._scan(root, None, "sub"):
        pytest.fail("directory link reached enumeration")


@pytest.mark.integration
@pytest.mark.parametrize("descriptor_walk", [False, True])
def test_listing_marks_depth_limit_incomplete(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, descriptor_walk: bool
) -> None:
    (tmp_path / "sub").mkdir()
    (tmp_path / "a.docx").write_bytes(b"inside")
    monkeypatch.setattr(server, "_FD_WALK", descriptor_walk)
    monkeypatch.setattr(server, "_LIST_DEPTH", 1)
    files, truncated = server.list_documents(tmp_path)
    assert [f["path"] for f in files] == ["a.docx"]
    assert truncated is True


@pytest.mark.integration
def test_listing_marks_an_unreadable_child_incomplete(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    """K56: a readable result does not make a skipped directory complete."""
    import contextlib
    from types import SimpleNamespace

    @contextlib.contextmanager
    def scan(root: Path, top: int, rel: str) -> Any:
        if rel == "private":
            raise PermissionError(rel)
        entries = [
            SimpleNamespace(name="a.docx", stat=lambda **_: SimpleNamespace(st_mode=0o100600, st_size=1, st_mtime=0)),
            SimpleNamespace(name="private", stat=lambda **_: SimpleNamespace(st_mode=0o040700)),
        ]
        yield iter(entries)

    monkeypatch.setattr(server, "_scan", scan)
    files, truncated = server.list_documents(tmp_path)
    assert [f["path"] for f in files] == ["a.docx"]
    assert truncated is True, "unreadable child silently reported as a complete listing"


@pytest.mark.integration
def test_listing_fallback_allows_discovery_and_explicit_document_paths(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    (tmp_path / "a.docx").write_bytes(make_document("Readable"))
    monkeypatch.setattr(server, "_FD_WALK", False)
    listed, shown, preview = call(
        tmp_path,
        ("docx_view", {}),
        ("docx_view", {"path": "a.docx"}),
        ("docx_preview", {"path": "a.docx"}),
    )
    assert not listed.is_error, listed.content[0].text
    assert [f["path"] for f in listed.structured_content["files"]] == ["a.docx"]
    assert not shown.is_error and shown.structured_content["path"] == "a.docx"
    assert not preview.is_error and "Readable" in preview.structured_content["markdown"]


def test_listing_marks_an_unreadable_root_incomplete(monkeypatch: pytest.MonkeyPatch) -> None:
    def denied(*args: Any, **kwargs: Any) -> int:
        raise PermissionError("root")

    monkeypatch.setattr(server, "_FD_WALK", True)
    monkeypatch.setattr(os, "open", denied)
    assert server.list_documents(Path("root")) == ([], True)


@pytest.mark.integration
def test_listing_marks_an_unreadable_entry_incomplete(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    import contextlib
    from types import SimpleNamespace

    def denied(**kwargs: Any) -> Any:
        raise PermissionError("private.docx")

    @contextlib.contextmanager
    def scan(root: Path, top: int, rel: str) -> Any:
        yield iter([SimpleNamespace(name="private.docx", stat=denied)])

    monkeypatch.setattr(server, "_scan", scan)
    assert server.list_documents(tmp_path) == ([], True)


def test_moves_in_two_stories_with_one_name_count_twice() -> None:
    """#14: Word names moves per story; a body move1 and a footnote move1 are two moves."""

    class Change:
        def __init__(self, ident: str, name: str) -> None:
            self.kind, self.id, self.move_name = "move", ident, name
            self.story = ident.split(".")[0] if "." in ident else "body"

    changes = [
        Change("r7", "move1"),
        Change("r8", "move1"),
        Change("footnotes.r7", "move1"),
        Change("footnotes.r8", "move1"),
    ]
    assert server.change_counts(changes)["moved"] == 2


def test_move_kinds_ignore_moves_inside_xml_comments() -> None:
    """#15: a commented-out w:moveTo does not reclassify a real move."""
    body = MOVE + '<!-- <w:moveTo w:id="7"/> -->'
    kinds = server.move_kinds(package(body))
    assert kinds == {"body:rev:7": "movedel", "body:rev:8": "moveins"}
    # One pass: many unclosed openers cost a linear scan, not a quadratic one.
    assert server._without_comments("a<!--b" + "<!--" * 200_000) == "a"
    assert server._without_comments("x<!--c-->y<!--d-->z") == "xyz"


def _open_fds() -> int:
    return len(os.listdir("/dev/fd"))


@pytest.mark.skipif(not server._FD_WALK or not os.path.isdir("/dev/fd"), reason="descriptor walk only")
def test_view_listing_closes_every_folder_it_opens(tmp_path: Path) -> None:
    """#23: os.scandir(fd) duplicates fd; the walk must close its own."""
    (tmp_path / "a" / "b").mkdir(parents=True)
    (tmp_path / "a" / "x.docx").write_bytes(b"")
    (tmp_path / "a" / "b" / "y.docx").write_bytes(b"")
    server.list_documents(tmp_path.resolve())
    before = _open_fds()
    for _ in range(20):
        files, _ = server.list_documents(tmp_path.resolve())
    assert [f["path"] for f in files] == ["a/b/y.docx", "a/x.docx"]
    assert _open_fds() == before


def test_view_listing_survives_an_entry_that_vanishes(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    """#23: one entry deleted mid-walk does not drop its folder."""
    for name in ("a.docx", "gone.docx", "z.docx"):
        (tmp_path / name).write_bytes(b"")
    real_scandir = os.scandir

    class Vanishing:
        def __init__(self, entry: Any) -> None:
            self.entry, self.name = entry, entry.name

        def stat(self, *, follow_symlinks: bool = True) -> Any:
            if self.name == "gone.docx":
                raise FileNotFoundError(self.name)
            return self.entry.stat(follow_symlinks=follow_symlinks)

    class Listing:
        def __init__(self, it: Any) -> None:
            self.it = it

        def __enter__(self) -> Any:
            return self

        def __exit__(self, *exc: Any) -> None:
            self.it.close()

        def __iter__(self) -> Any:
            return (Vanishing(e) for e in self.it)

    monkeypatch.setattr(os, "scandir", lambda target=".": Listing(real_scandir(target)))
    files, truncated = server.list_documents(tmp_path.resolve())
    assert [f["path"] for f in files] == ["a.docx", "z.docx"]
    assert truncated is False


def test_view_listing_keeps_what_it_read_before_the_budget(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    """#23: the entries read before the visit budget ran out are listed."""
    for i in range(5):
        (tmp_path / f"d{i}.docx").write_bytes(b"")
    monkeypatch.setattr(server, "_LIST_VISITS", 3)
    files, truncated = server.list_documents(tmp_path.resolve())
    assert truncated is True
    assert len(files) == 3
    assert [f["path"] for f in files] == sorted(f["path"] for f in files)


def test_a_long_change_id_names_its_story() -> None:
    """#23: `footnotes:rev:007` is a footnote change, not a body one."""

    class Change:
        def __init__(self, ident: str, name: str) -> None:
            self.kind, self.id, self.move_name = "move", ident, name

    changes = [
        Change("r7", "move1"),
        Change("footnotes:rev:007", "move1"),
        Change("header.a:rev:4", "move1"),
        Change("header.a:rev:5", "move1"),
    ]
    assert server.change_counts(changes)["moved"] == 3


def test_move_kinds_ignore_moves_inside_cdata() -> None:
    """#23: a w:moveTo written inside a CDATA section is text, not a move."""
    body = MOVE + '<w:r><w:t><![CDATA[<w:moveTo w:id="7"/>]]></w:t></w:r>'
    assert server.move_kinds(package(body)) == {"body:rev:7": "movedel", "body:rev:8": "moveins"}


# -- what does not change -------------------------------------------------


def test_docx_text_still_returns_the_agent_view_alone(tmp_path: Path) -> None:
    data = make_document("The fee is ten.")
    (tmp_path / "a.docx").write_bytes(data)
    (text,) = call(tmp_path, ("docx_text", {"path": "a.docx"}))
    markdown, warnings = _native.read_view(data, source="a.docx")
    assert [c.text for c in text.content] == [markdown + "".join(f"warning: {w}\n" for w in warnings)]


def test_a_stdio_client_reads_the_card_and_its_metadata(tmp_path: Path) -> None:
    """The console entry point, as a host spawns it: resources/read over stdio."""
    import json
    import subprocess
    import sys
    import threading

    messages = [
        {
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2025-06-18",
                "capabilities": {"extensions": {"io.modelcontextprotocol/ui": {"mimeTypes": [UI_MIME]}}},
                "clientInfo": {"name": "t", "version": "0"},
            },
        },
        {"jsonrpc": "2.0", "method": "notifications/initialized"},
        {"jsonrpc": "2.0", "id": 2, "method": "resources/read", "params": {"uri": UI_URI}},
        {"jsonrpc": "2.0", "id": 3, "method": "tools/list"},
    ]
    proc = subprocess.Popen(
        [sys.executable, "-m", "jubarte.mcp_server", "--root", str(tmp_path)],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        env={**os.environ, "PYTHONUNBUFFERED": "1"},
    )
    assert proc.stdin is not None and proc.stdout is not None and proc.stderr is not None
    watchdog = threading.Timer(60, proc.kill)
    watchdog.start()
    replies: dict[int, Any] = {}
    try:
        proc.stdin.write("".join(json.dumps(m) + "\n" for m in messages))
        proc.stdin.flush()
        for line in proc.stdout:
            reply = json.loads(line) if line.strip() else {}
            if "id" in reply:
                replies[reply["id"]] = reply
            # The server answers concurrently: tools/list can overtake the read.
            if {2, 3} <= replies.keys():
                break
        proc.stdin.close()
        stderr = proc.stderr.read()
        proc.wait(timeout=60)
    finally:
        watchdog.cancel()
        if proc.poll() is None:
            proc.kill()
    assert 2 in replies and 3 in replies, stderr
    (item,) = replies[2]["result"]["contents"]
    assert item["uri"] == UI_URI and item["mimeType"] == UI_MIME
    assert item["text"].startswith("<!doctype html>")
    assert item["_meta"]["ui"] == {"csp": {}, "prefersBorder": True}
    listed = {t["name"]: t for t in replies[3]["result"]["tools"]}
    assert listed["docx_compare"]["_meta"]["ui"] == {"resourceUri": UI_URI, "visibility": ["model"]}
    assert listed["docx_preview"]["_meta"]["ui"] == {"visibility": ["app"]}
    assert "Traceback" not in stderr


def test_hidden_sections_are_stripped_in_linear_time() -> None:
    """#25: 200,000 CDATA sections (2.6 MB) took minutes when each pass
    searched the rest of the part again for both openers."""
    xml = "<w:t>" + "<![CDATA[x]]>" * 200_000 + "<!-- c -->y</w:t>"
    started = time.perf_counter()
    assert server._without_comments(xml) == "<w:t>y</w:t>"
    assert time.perf_counter() - started < 2.0
    assert server._without_comments("a<!-- <![CDATA[ -->b<![CDATA[ <!-- ]]>c") == "abc"
    assert server._without_comments("a<![CDATA[open") == "a"


def _png(side: int) -> bytes:
    """A solid `side`-pixel square PNG, its pixels incompressible enough to weigh."""
    import os
    import struct
    import zlib

    raw = b"".join(b"\x00" + os.urandom(3 * side) for _ in range(side))

    def chunk(kind: bytes, data: bytes) -> bytes:
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF)

    head = struct.pack(">IIBBBBB", side, side, 8, 2, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", head) + chunk(b"IDAT", zlib.compress(raw)) + chunk(b"IEND", b"")


def test_preview_sends_an_images_type_and_size_not_its_bytes(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    # The card draws a picture as a chip whose tooltip is its address; the
    # bytes the engine inlines (5 MB of b106's 5.3) only made a document with
    # pictures too large to preview.
    import base64

    picture = _png(300)
    uri = "data:image/png;base64," + base64.b64encode(picture).decode()
    docx = _native.markdown_to_docx(f"Before ![logo]({uri}) after\n")
    (tmp_path / "p.docx").write_bytes(bytes(docx[0] if isinstance(docx, tuple) else docx))
    monkeypatch.setattr(server, "_PREVIEW_LIMIT", 64 * 1024)
    (preview,) = call(tmp_path, ("docx_preview", {"path": "p.docx"}))
    assert not preview.is_error, preview.content[0].text
    markdown = preview.structured_content["markdown"]
    assert "base64" not in markdown
    # R4 admission hands the engine a 1x1 stand-in for the picture, so the
    # chip reports the stand-in's size; the type and reference are unchanged.
    assert "[image1]: <image/png, 0 KB>" in markdown, markdown
    assert "Before ![logo][image1] after" in markdown


def test_image_stand_ins_leave_code_blocks_as_written(tmp_path: Path) -> None:
    # codex #31: a code block holding a picture definition's shape is text.
    literal = "[image1]: <data:image/png;base64,AAAA>"
    docx = _native.markdown_to_docx(f"```\n{literal}\n```\n\n~~~~\n{literal}\n~~~~\n")
    (tmp_path / "c.docx").write_bytes(bytes(docx[0] if isinstance(docx, tuple) else docx))
    (preview,) = call(tmp_path, ("docx_preview", {"path": "c.docx"}))
    data = (tmp_path / "c.docx").read_bytes()
    view = _native.read_view(data, page_markers=False)[0]
    assert view.count(literal) == 2, view
    assert preview.structured_content["markdown"] == view


def test_preview_serves_the_engines_accepted_and_original_views(tmp_path: Path) -> None:
    # #40: the card's Accepted and Original are the engine's accept and
    # reject, not a client rebuild: a joined break, renumbered items.
    source = "1. First\n2. {--Deleted--}\n3. Third\n\nOne{--\n\n--}Two\n"
    docx = _native.markdown_to_docx(source)
    data = bytes(docx[0] if isinstance(docx, tuple) else docx)
    (tmp_path / "v.docx").write_bytes(data)
    tracked, accepted, original, bad = call(
        tmp_path,
        ("docx_preview", {"path": "v.docx"}),
        ("docx_preview", {"path": "v.docx", "view": "accepted"}),
        ("docx_preview", {"path": "v.docx", "view": "original"}),
        ("docx_preview", {"path": "v.docx", "view": "sideways"}),
    )
    assert tracked.structured_content["view"] == "tracked"
    assert tracked.structured_content["markdown"] == _native.read_view(data, page_markers=False)[0]
    for result, view, mode in ((accepted, "accepted", "accept"), (original, "original", "reject")):
        s = result.structured_content
        assert s["view"] == view
        assert s["markdown"] == _native.read_view(data, track_changes=mode, page_markers=False)[0]
        assert s["counts"] == tracked.structured_content["counts"]
    assert "2. Third" in accepted.structured_content["markdown"]
    assert "OneTwo" in accepted.structured_content["markdown"]
    assert "{--" not in original.structured_content["markdown"]
    assert bad.is_error


@pytest.mark.integration
def test_preview_accepts_three_mib_stored_picture(tmp_path: Path) -> None:
    """K51: picture bytes do not consume the XML preview budget."""
    import base64
    import struct
    import zlib
    from zipfile import ZIP_STORED

    def chunk(kind: bytes, payload: bytes) -> bytes:
        return struct.pack(">I", len(payload)) + kind + payload + struct.pack(">I", zlib.crc32(kind + payload))

    # A valid one-pixel PNG padded to exactly 3 MiB with a private ancillary chunk.
    picture = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", 1, 1, 8, 2, 0, 0, 0))
    picture += chunk(b"IDAT", zlib.compress(b"\x00\xff\xff\xff"))
    picture += chunk(b"juBa", b"x" * (3 * 1024 * 1024 - len(picture) - 24)) + chunk(b"IEND", b"")
    uri = "data:image/png;base64," + base64.b64encode(picture).decode()
    docx = _native.markdown_to_docx(f"Before ![photo]({uri}) after\n")
    raw = bytes(docx[0] if isinstance(docx, tuple) else docx)
    stored = BytesIO()
    with ZipFile(BytesIO(raw)) as source, ZipFile(stored, "w", compression=ZIP_STORED) as dest:
        for info in source.infolist():
            dest.writestr(info.filename, source.read(info))
    data = stored.getvalue()
    with ZipFile(BytesIO(data)) as archive:
        info = archive.getinfo("word/media/image1.png")
        assert info.file_size == 3 * 1024 * 1024
        assert info.compress_type == ZIP_STORED
    (tmp_path / "photo.docx").write_bytes(data)
    (preview,) = call(tmp_path, ("docx_preview", {"path": "photo.docx"}))
    assert not preview.is_error, preview.content[0].text
    markdown = preview.structured_content["markdown"]
    assert "Before ![photo][image1] after" in markdown
    # R4 admission replaces the 3 MiB of picture bytes with a 1x1 stand-in
    # before the engine runs, so the chip reports the stand-in's size.
    assert "[image1]: <image/png, 0 KB>" in markdown
    assert "base64" not in markdown


@pytest.mark.integration
def test_listing_fallback_drops_folder_swapped_after_scan(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    """K53: discard the whole folder if it leaves root before the recheck."""
    root, outside = tmp_path / "root", tmp_path / "outside"
    (root / "sub").mkdir(parents=True)
    outside.mkdir()
    (root / "sub" / "inside.docx").write_bytes(b"inside")
    real_scandir = os.scandir

    class SwapOnExit:
        def __enter__(self) -> Any:
            self.it = real_scandir(root / "sub")
            return self.it

        def __exit__(self, *exc: Any) -> None:
            self.it.close()
            (root / "sub").rename(root / "saved")
            (root / "sub").symlink_to(outside, target_is_directory=True)
            # The file resolves back inside root: only the folder recheck
            # can reject the cached regular entry from this swapped folder.
            (outside / "inside.docx").symlink_to(root / "saved" / "inside.docx")

    monkeypatch.setattr(server, "_FD_WALK", False)
    monkeypatch.setattr(os, "scandir", lambda target: SwapOnExit() if target == root / "sub" else real_scandir(target))
    assert server.list_documents(root) == ([], True)


@pytest.mark.integration
@pytest.mark.parametrize("failure", ["outside", "permission"])
def test_listing_fallback_rechecks_each_files_real_path(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, failure: str
) -> None:
    """A cached regular-file stat must not authorize a later outside link."""
    root = tmp_path / "root"
    root.mkdir()
    file = root / "a.docx"
    file.write_bytes(b"inside")
    outside = tmp_path / "outside.docx"
    outside.write_bytes(b"outside")
    real_resolve = Path.resolve

    def resolve(path: Path, *args: Any, **kwargs: Any) -> Path:
        if path == file:
            if failure == "permission":
                raise PermissionError(path)
            file.unlink()
            file.symlink_to(outside)
        return real_resolve(path, *args, **kwargs)

    monkeypatch.setattr(server, "_FD_WALK", False)
    monkeypatch.setattr(Path, "resolve", resolve)
    assert server.list_documents(root) == ([], True)


@pytest.mark.integration
def test_listing_fallback_checks_folder_before_scanning(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    """A queued folder swapped outside must be refused before enumeration."""
    root, outside = tmp_path / "root", tmp_path / "outside"
    (root / "sub").mkdir(parents=True)
    outside.mkdir()
    (outside / "private.docx").write_bytes(b"private")
    real_resolve, real_scandir = Path.resolve, os.scandir
    scanned: list[Path] = []

    def resolve(path: Path, *args: Any, **kwargs: Any) -> Path:
        if path == root / "sub":
            path.rmdir()
            path.symlink_to(outside, target_is_directory=True)
        return real_resolve(path, *args, **kwargs)

    def scan(path: Path) -> Any:
        scanned.append(path)
        return real_scandir(path)

    monkeypatch.setattr(server, "_FD_WALK", False)
    monkeypatch.setattr(Path, "resolve", resolve)
    monkeypatch.setattr(os, "scandir", scan)
    assert server.list_documents(root) == ([], True)
    assert scanned == [root]


def package_with_bulk(reason: str) -> bytes:
    from zipfile import ZIP_DEFLATED

    raw = make_document("The price is ten dollars.")
    out = BytesIO()
    with ZipFile(BytesIO(raw)) as source, ZipFile(out, "w", ZIP_DEFLATED) as dest:
        for info in source.infolist():
            body = source.read(info)
            if info.filename == "[Content_Types].xml":
                text = body.decode()
                if reason == "fonts":
                    text = text.replace(
                        "</Types>",
                        '<Default Extension="odttf" ContentType="application/vnd.openxmlformats-officedocument.obfuscatedFont"/></Types>',
                    )
                elif reason == "thumbnail":
                    text = text.replace(
                        "</Types>",
                        '<Default Extension="jpeg" ContentType="image/jpeg"/></Types>',
                    )
                elif reason == "ole":
                    text = text.replace(
                        "</Types>",
                        '<Default Extension="bin" ContentType="application/vnd.openxmlformats-officedocument.oleObject"/></Types>',
                    )
                body = text.encode()
            dest.writestr(info.filename, body)
        if reason == "fonts":
            dest.writestr("word/fonts/font1.odttf", b"\x00" * 40 * 1024 * 1024)
        elif reason == "thumbnail":
            dest.writestr("docProps/thumbnail.jpeg", b"\xff\xd8\xff" + b"\x00" * 40 * 1024 * 1024)
        elif reason == "ole":
            dest.writestr("word/embeddings/oleObject1.bin", b"\xd0\xcf\x11\xe0" + b"\x00" * 40 * 1024 * 1024)
    return out.getvalue()


@pytest.mark.integration
@pytest.mark.parametrize("reason", ["fonts", "thumbnail", "ole"])
def test_preview_accepts_large_binary_non_media(tmp_path: Path, reason: str) -> None:
    """R2-1: reuse bulk_part_probe.py's 40 MiB binary-part packages."""
    (tmp_path / "bulk.docx").write_bytes(package_with_bulk(reason))
    (preview,) = call(tmp_path, ("docx_preview", {"path": "bulk.docx"}))
    assert not preview.is_error, preview.content[0].text
    assert "The price is ten dollars." in preview.structured_content["markdown"]


def test_preview_binary_budget_has_a_high_separate_ceiling(monkeypatch: pytest.MonkeyPatch) -> None:
    data = package_with_bulk("fonts")
    monkeypatch.setattr(server, "_PREVIEW_BINARY_LIMIT", 40 * 1024 * 1024, raising=False)
    server._check_preview_budget(data, "font.docx")
    monkeypatch.setattr(server, "_PREVIEW_BINARY_LIMIT", 40 * 1024 * 1024 - 1)
    with pytest.raises(server.ToolError, match="too large"):
        server._check_preview_budget(data, "font.docx")


@pytest.mark.integration
def test_preview_accepts_largest_available_media_fixture(tmp_path: Path) -> None:
    fixture = (
        Path(__file__).resolve().parents[2]
        / "tests/corpus/fresh_docx_fixtures_and_redlines/docx_lots_of_comments_addition_removal.docx"
    )
    data = fixture.read_bytes()
    with ZipFile(BytesIO(data)) as z:
        assert sum(i.file_size for i in z.infolist() if i.filename.startswith("word/media/")) == 136608
    (tmp_path / "pictures.docx").write_bytes(data)
    (result,) = call(tmp_path, ("docx_preview", {"path": "pictures.docx"}))
    assert not result.is_error, result.content[0].text
    assert "image/" in result.structured_content["markdown"]
    assert "base64" not in result.structured_content["markdown"]


@pytest.mark.integration
@pytest.mark.parametrize("tool", ["docx_text", "docx_view", "docx_preview"])
def test_every_read_tool_refuses_expanded_text_quickly(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, tool: str
) -> None:
    """R2-3: text_escape_probe.py's 36 MB ordinary-text package."""
    from zipfile import ZIP_DEFLATED

    raw = make_document("ordinary text " * 2_600_000)
    data = BytesIO()
    with ZipFile(BytesIO(raw)) as source, ZipFile(data, "w", ZIP_DEFLATED) as dest:
        for info in source.infolist():
            dest.writestr(info.filename, source.read(info))
    (tmp_path / "large.docx").write_bytes(data.getvalue())
    calls = []

    def read_view(*args: Any, **kwargs: Any) -> tuple[str, list[str]]:
        calls.append("read_view")
        return "small", []

    def changes(doc: Any) -> list[Any]:
        calls.append("changes")
        return []

    monkeypatch.setattr(_native, "read_view", read_view)
    monkeypatch.setattr(server.Document, "changes", changes)
    start = time.monotonic()
    (result,) = call(tmp_path, (tool, {"path": "large.docx"}))
    assert time.monotonic() - start < 5
    assert result.is_error and "too large" in result.content[0].text
    assert "read it with docx_text" not in result.content[0].text
    assert calls == []


@pytest.mark.integration
def test_text_uses_picture_stand_ins(tmp_path: Path) -> None:
    import base64

    # The reader embeds picture data even for text; the MCP response need not.
    uri = base64.b64encode(_png(1)).decode()
    raw = _native.markdown_to_docx(f"Before ![photo](data:image/png;base64,{uri}) after")
    (tmp_path / "image.docx").write_bytes(bytes(raw[0] if isinstance(raw, tuple) else raw))
    (result,) = call(tmp_path, ("docx_text", {"path": "image.docx"}))
    assert not result.is_error, result.content[0].text
    assert "Before ![photo][image1] after" in result.content[0].text
    assert "[image1]: <image/png, 0 KB>" in result.content[0].text
    assert "base64" not in result.content[0].text


@pytest.mark.integration
def test_text_bounds_its_response_by_input_admission(tmp_path: Path) -> None:
    """Finding 3's guard: ordinary text inside the XML budget is never response-capped."""
    raw = _r4_text_docx(2)
    (tmp_path / "text.docx").write_bytes(raw)
    with _within():
        (result,) = call(tmp_path, ("docx_text", {"path": "text.docx"}))
        expect, _ = _native.read_view(raw, source="text.docx")
    assert not result.is_error, result.content[0].text
    assert result.content[0].text == server._image_stand_ins(expect)


@pytest.mark.integration
@pytest.mark.parametrize("phase", ["resolve", "stat"])
@pytest.mark.parametrize("kind", ["file", "directory"])
def test_listing_fallback_skips_only_deleted_file(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, phase: str, kind: str
) -> None:
    """R2-5: deletion during final validation must not hide siblings."""
    root = tmp_path / "root"
    folder = root / "sub"
    folder.mkdir(parents=True)
    deleted = folder / "deleted.docx"
    if kind == "file":
        deleted.write_bytes(b"deleted")
    else:
        deleted.mkdir()
    (folder / "kept.docx").write_bytes(b"kept")
    real_resolve = Path.resolve

    def resolve(path: Path, *args: Any, **kwargs: Any) -> Path:
        if path == deleted and kwargs.get("strict"):
            if kind == "file":
                deleted.unlink()
            else:
                deleted.rmdir()
            if phase == "resolve":
                raise FileNotFoundError(path)
            return path  # Disappears after resolution but before the final stat.
        return real_resolve(path, *args, **kwargs)

    monkeypatch.setattr(server, "_FD_WALK", False)
    monkeypatch.setattr(Path, "resolve", resolve)
    files, truncated = server.list_documents(root)
    if kind == "file":
        assert [f["path"] for f in files] == ["sub/kept.docx"]
        assert truncated is False
    else:
        # A vanished directory can hide an entire subtree; stay incomplete.
        assert (files, truncated) == ([], True)


# -- round 4: binary stand-in admission -------------------------------------

import base64 as _b64
import re as _re
import struct as _struct
import zlib as _zlib


def _r4_chunk(kind: bytes, payload: bytes) -> bytes:
    return (
        _struct.pack(">I", len(payload))
        + kind
        + payload
        + _struct.pack(">I", _zlib.crc32(kind + payload) & 0xFFFFFFFF)
    )


def _r4_png(padding: int, seed: int) -> bytes:
    out = b"\x89PNG\r\n\x1a\n" + _r4_chunk(b"IHDR", _struct.pack(">IIBBBBB", 1, 1, 8, 2, 0, 0, 0))
    out += _r4_chunk(b"IDAT", _zlib.compress(b"\x00\xff\xff\xff"))
    out += _r4_chunk(b"juBa", bytes([seed % 256]) * padding) + _r4_chunk(b"IEND", b"")
    return out


def _r4_photo_docx(count: int, per_part: int, folder: str = "word/media") -> bytes:
    from zipfile import ZIP_DEFLATED

    uris = [_b64.b64encode(_r4_png(10, i)).decode() for i in range(count)]
    raw = _native.markdown_to_docx(
        "".join(f"Page {i}\n![scan{i}](data:image/png;base64,{u})\n" for i, u in enumerate(uris))
    )
    raw = bytes(raw[0] if isinstance(raw, tuple) else raw)
    out = BytesIO()
    seen = 0
    with ZipFile(BytesIO(raw)) as source, ZipFile(out, "w", ZIP_DEFLATED, compresslevel=9) as dest:
        for info in source.infolist():
            body = source.read(info)
            if info.filename.startswith("word/media/"):
                body = _r4_png(per_part, seen)
                seen += 1
                if folder != "word/media":
                    info = ZipInfo(f"{folder}/{info.filename.rsplit('/', 1)[1]}")
                    info.compress_type = ZIP_DEFLATED
            elif info.filename == "word/_rels/document.xml.rels" and folder != "word/media":
                # Same folder move the reviewer's evasion probe uses: the
                # target stays relative to word/, so the engine still finds
                # (and embeds) each picture.
                body = _re.sub(rb"media/(image\d+\.png)", rb"pictures/\1", body)
            dest.writestr(info, body)
    return out.getvalue()


def _r4_retype(data: bytes, old: bytes, new: bytes) -> bytes:
    out = BytesIO()
    with ZipFile(BytesIO(data)) as source, ZipFile(out, "w") as dest:
        for info in source.infolist():
            body = source.read(info)
            if info.filename == "[Content_Types].xml":
                body = body.replace(old, new)
            dest.writestr(info.filename, body)
    return out.getvalue()


def _r4_add_parts(data: bytes, parts: dict[str, bytes]) -> bytes:
    out = BytesIO()
    with ZipFile(BytesIO(data)) as source, ZipFile(out, "w") as dest:
        for info in source.infolist():
            dest.writestr(info.filename, source.read(info))
        for name, body in parts.items():
            dest.writestr(name, body)
    return out.getvalue()


def _r4_text_docx(mib: int, words_per_para: int = 500) -> bytes:
    """~mib MiB of ordinary prose in paragraphs of `words_per_para` words.

    Multi-paragraph like real documents: a single megabytes-long paragraph
    costs minutes in the reader with or without page markers (683 KiB in
    one paragraph: 55 s unmarked, 53 s marked; in 500-word paragraphs:
    0.8 s either way), so the big-text tests use this shape.
    """
    from xml.sax.saxutils import escape as _escape

    words = ["ordinary", "text"] * (mib * 1024 * 1024 // 14)
    paras = "".join(
        "<w:p><w:r><w:t>" + _escape(" ".join(words[i : i + words_per_para])) + "</w:t></w:r></w:p>"
        for i in range(0, len(words), words_per_para)
    )
    return package(paras)


@pytest.mark.integration
@pytest.mark.parametrize(
    "shape",
    ["relocated-media", "ole-typed-media", "vba-project", "mp4-clip", "bundle-300", "bundle-40x6mib"],
)
def test_r4_binary_parts_preview_and_read_without_payload(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, shape: str
) -> None:
    """R4 design: binary parts become stand-ins; preview/text see no payload bytes."""
    if shape == "relocated-media":
        data = _r4_photo_docx(6, 8 * 1024 * 1024, folder="word/pictures")
    elif shape == "ole-typed-media":
        data = _r4_retype(
            _r4_photo_docx(6, 8 * 1024 * 1024),
            b"image/png",
            b"application/vnd.openxmlformats-officedocument.oleObject",
        )
    elif shape == "vba-project":
        data = _r4_add_parts(make_document("macro template"), {"word/vbaProject.bin": b"V" * (40 * 1024 * 1024)})
    elif shape == "mp4-clip":
        data = _r4_add_parts(make_document("clip"), {"word/media/clip.mp4": b"M" * (40 * 1024 * 1024)})
    elif shape == "bundle-300":
        data = _r4_photo_docx(300, 100 * 1024)
    else:
        data = _r4_photo_docx(40, 6 * 1024 * 1024, folder="word/pictures")
    (tmp_path / "s.docx").write_bytes(data)

    def declared(blob: bytes) -> int:
        """Declared uncompressed bytes of the package the engine was handed.

        Read from the zip central directory alone: no part is inflated.
        The payload bytes are deflated in a real file, so a literal
        substring search of the input proves nothing; the declared size
        is what the engine would inflate and embed.
        """
        with ZipFile(BytesIO(blob)) as admitted_zip:
            return sum(info.file_size for info in admitted_zip.infolist())

    # Admission (parent process) decides what the engine is handed; the
    # engine itself runs in a worker process, so spying on _native.read_view
    # here would never fire. Assert on the admitted bytes directly.
    rebuilt, _xml_total = server._admitted_view(data, "s.docx")
    assert declared(rebuilt) < 8 * 1024 * 1024, "payload bytes would reach the engine"
    with _within():
        preview, text = call(tmp_path, ("docx_preview", {"path": "s.docx"}), ("docx_text", {"path": "s.docx"}))
    assert not preview.is_error, preview.content[0].text
    assert not text.is_error, text.content[0].text
    assert "base64" not in preview.structured_content["markdown"]
    assert "base64" not in text.content[0].text


@pytest.mark.integration
def test_r4_real_picture_output_keeps_placeholders(tmp_path: Path) -> None:
    """A real picture fixture keeps its placeholders; only sizes change."""
    fixture = (
        Path(__file__).resolve().parents[2]
        / "tests/corpus/fresh_docx_fixtures_and_redlines/docx_lots_of_comments_addition_removal.docx"
    )
    data = fixture.read_bytes()
    (tmp_path / "pictures.docx").write_bytes(data)
    (preview,) = call(tmp_path, ("docx_preview", {"path": "pictures.docx"}))
    assert not preview.is_error, preview.content[0].text
    markdown = preview.structured_content["markdown"]
    assert "base64" not in markdown
    # Placeholders survive the rebuild: image references, not drawing fallbacks.
    assert _re.search(r"\[image\d+\]: <image/", markdown), markdown[-500:]
    assert "[d1]:" not in markdown
    current, _ = _native.read_view(data, page_markers=False)
    current = server._image_stand_ins(current)

    def norm(text: str) -> str:
        return _re.sub(r"<image/[\w.+-]+, \d+ KB>", "<image>", text)

    def body(text: str) -> str:
        return text.split("---\n", 2)[2] if text.count("---\n") >= 2 else text

    # Same text and image references; only the sizes (real vs 1x1) may differ.
    assert norm(body(markdown)) == norm(body(current))


@pytest.mark.integration
def test_r4_xml_under_odd_name_still_refused(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    """K51: XML content under a binary-looking name still hits the XML budget."""
    from zipfile import ZIP_DEFLATED

    raw = make_document("ordinary text " * 2_600_000)
    compressed = BytesIO()
    with ZipFile(BytesIO(raw)) as source, ZipFile(compressed, "w", compression=ZIP_DEFLATED) as dest:
        for info in source.infolist():
            name = "word/media/main.png" if info.filename == "word/document.xml" else info.filename
            content = source.read(info)
            if info.filename == "word/document.xml":
                content = b"\x89PNG\r\n\x1a\n" + content
            if info.filename in ("[Content_Types].xml", "_rels/.rels"):
                content = content.replace(b"word/document.xml", b"word/media/main.png")
            dest.writestr(name, content)
    data = compressed.getvalue()
    assert len(data) < 128 * 1024
    (tmp_path / "large.docx").write_bytes(data)
    calls: list[str] = []

    def read_view(*args: object, **kwargs: object) -> tuple[str, list[str]]:
        calls.append("read_view")
        return "small", []

    monkeypatch.setattr(_native, "read_view", read_view)
    with _within():
        (preview,) = call(tmp_path, ("docx_preview", {"path": "large.docx"}))
    assert preview.is_error and "too large" in preview.content[0].text
    assert calls == []


@pytest.mark.integration
@pytest.mark.parametrize("mib", [2, 3])
def test_r4_text_reads_multimegabyte_prose_in_full(tmp_path: Path, mib: int) -> None:
    """Finding 3: 2 MiB and 3 MiB of ordinary text read as before."""
    raw = _r4_text_docx(mib)
    (tmp_path / "t.docx").write_bytes(raw)
    with _within():
        (result,) = call(tmp_path, ("docx_text", {"path": "t.docx"}))
        expect, _ = _native.read_view(raw, source="t.docx")
    assert not result.is_error, result.content[0].text[:200]
    assert result.content[0].text == server._image_stand_ins(expect)


@pytest.mark.integration
def test_r4_text_drops_page_markers_above_threshold(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    """Addendum: above the measured threshold docx_text omits page markers with a notice, not a refusal."""
    monkeypatch.setattr(server, "_TEXT_PAGE_MARKER_LIMIT", 64 * 1024, raising=False)
    raw = _r4_text_docx(1)
    (tmp_path / "t.docx").write_bytes(raw)
    with _within():
        (result,) = call(tmp_path, ("docx_text", {"path": "t.docx"}))
        expect, _ = _native.read_view(raw, source="t.docx", page_markers=False)
    assert not result.is_error, result.content[0].text[:200]
    text = result.content[0].text
    assert "page markers omitted" in text
    assert "<!-- page " not in text
    assert server._image_stand_ins(expect) in text
    assert text.count("ordinary text") == expect.count("ordinary text")


@pytest.mark.integration
def test_r4_every_read_tool_refuses_huge_package_quickly(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    """Finding 4: the 36 MB text package is refused in under 5 s by every read tool."""
    from zipfile import ZIP_DEFLATED

    raw = make_document("ordinary text " * 2_600_000)
    data = BytesIO()
    with ZipFile(BytesIO(raw)) as source, ZipFile(data, "w", ZIP_DEFLATED) as dest:
        for info in source.infolist():
            dest.writestr(info.filename, source.read(info))
    (tmp_path / "large.docx").write_bytes(data.getvalue())
    calls: list[str] = []

    def read_view(*args: object, **kwargs: object) -> tuple[str, list[str]]:
        calls.append("read_view")
        return "small", []

    monkeypatch.setattr(_native, "read_view", read_view)
    import time as _time

    tools = [
        "docx_text",
        "docx_view",
        "docx_preview",
        "docx_changes",
        "docx_comments",
        "docx_validate",
        "docx_audit",
        "docx_inspect",
    ]
    start = _time.monotonic()
    with _within():
        results = call(tmp_path, *[(t, {"path": "large.docx"}) for t in tools])
    elapsed = _time.monotonic() - start
    assert elapsed < 5, elapsed
    for tool, result in zip(tools, results):
        assert result.is_error, (tool, result.content[0].text[:200] if result.content else result)
        assert "too large" in result.content[0].text, (tool, result.content[0].text[:200])
    assert calls == []


@pytest.mark.integration
def test_r4_audit_budget_names_the_limit(tmp_path: Path) -> None:
    """Finding 4: the audit refusal names its smaller budget."""
    raw = _r4_text_docx(2)
    (tmp_path / "a.docx").write_bytes(raw)
    (result,) = call(tmp_path, ("docx_audit", {"path": "a.docx"}))
    assert result.is_error and "too large" in result.content[0].text
    assert "audit" in result.content[0].text.lower()


@pytest.mark.integration
def test_r4_inspect_response_is_bounded(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    """Finding 4: docx_inspect answers are bounded with clear wording."""
    (tmp_path / "s.docx").write_bytes(make_document("small"))
    (ok,) = call(tmp_path, ("docx_inspect", {"path": "s.docx"}))
    assert not ok.is_error
    fixture_size = len(server.json.dumps(ok.structured_content).encode())
    assert fixture_size < server._INSPECT_LIMIT
    monkeypatch.setattr(server, "_INSPECT_LIMIT", fixture_size - 1, raising=False)
    (refused,) = call(tmp_path, ("docx_inspect", {"path": "s.docx"}))
    assert refused.is_error and "too large" in refused.content[0].text


# -- round 5: single-paragraph guard, sha fix, UTF-16 sniff -------------------


def _r5_single_para_docx(kib_text: int) -> bytes:
    """One paragraph of `kib_text` KiB of word-like text (the slow shape)."""
    from xml.sax.saxutils import escape as _escape

    text = "word " * (kib_text * 1024 // 5)
    return package(f"<w:p><w:r><w:t>{_escape(text)}</w:t></w:r></w:p>")


@pytest.mark.integration
def test_r6_single_paragraph_hits_deadline(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    """R5-1/4: a 1 MiB single paragraph answers with the deadline, not a hang."""
    import time as _time

    monkeypatch.setenv("JUBARTE_MCP_DEADLINE_S", "2")
    raw = _r5_single_para_docx(1024)
    (tmp_path / "one.docx").write_bytes(raw)
    (tmp_path / "warm.docx").write_bytes(make_document("warm"))
    with _within():
        (warmed,) = call(tmp_path, ("docx_text", {"path": "warm.docx"}))
        assert not warmed.is_error, warmed.content[0].text[:200]
    start = _time.monotonic()
    with _within():
        (result,) = call(tmp_path, ("docx_text", {"path": "one.docx"}))
    elapsed = _time.monotonic() - start
    assert elapsed < 5, elapsed
    assert result.is_error, result.content[0].text[:200] if result.content else result
    assert "2 s" in result.content[0].text
    assert "#189" in result.content[0].text or "issue #189" in result.content[0].text
    # Admission no longer refuses it: the budget scan sees only XML bytes.
    server._admitted_view(raw, "one.docx")


@pytest.mark.integration
def test_r5_corpus_all_read_tools_pass(tmp_path: Path) -> None:
    """F2/R5-7: every present corpus doc passes all 8 read tools (audit raised).

    Resolved from __file__, so it passes from jubarte-python/ the way CI
    runs it; fetched fixtures under tests/corpus/broken_ones_two and
    tests/corpus/batch_to_fix are included when present.
    """
    import shutil as _shutil

    tools = [
        "docx_text",
        "docx_view",
        "docx_preview",
        "docx_changes",
        "docx_comments",
        "docx_validate",
        "docx_audit",
        "docx_inspect",
    ]
    repo = Path(__file__).resolve().parents[2]
    dirs = [repo / "tests/corpus"]
    dirs.extend(
        repo / extra
        for extra in ("tests/corpus/broken_ones_two", "tests/corpus/batch_to_fix")
        if (repo / extra).is_dir()
    )
    docs: list[Path] = []
    for d in dirs:
        docs.extend(sorted(d.rglob("*.docx")))
    assert docs, "no corpus docs present"
    for doc in docs:
        dest = tmp_path / doc.name
        _shutil.copyfile(doc, dest)
        with _within():
            results = call(tmp_path, *[(t, {"path": doc.name}) for t in tools])
        for tool, result in zip(tools, results):
            assert not result.is_error, (str(doc), tool, result.content[0].text[:200])


@pytest.mark.integration
def test_r5_text_frontmatter_sha_is_original(tmp_path: Path) -> None:
    """F3: docx_text frontmatter sha256 is the user's file, not the rebuild."""
    import re as _re

    fixture = (
        Path(__file__).resolve().parents[2]
        / "tests/corpus/fresh_docx_fixtures_and_redlines/docx_lots_of_comments_addition_removal.docx"
    )
    data = fixture.read_bytes()
    (tmp_path / "pictures.docx").write_bytes(data)
    with _within():
        (result,) = call(tmp_path, ("docx_text", {"path": "pictures.docx"}))
        (preview,) = call(tmp_path, ("docx_preview", {"path": "pictures.docx"}))
    assert not result.is_error, result.content[0].text[:200]
    assert not preview.is_error, preview.content[0].text[:200]
    expect = _native.source_sha256(data)
    found = _re.search(r"(?m)^sha256: ([0-9a-fA-F]+)", result.content[0].text)
    assert found, result.content[0].text[:500]
    assert found.group(1) == expect
    pfound = _re.search(r"(?m)^sha256: ([0-9a-fA-F]+)", preview.structured_content["markdown"])
    assert pfound, preview.structured_content["markdown"][:500]
    assert pfound.group(1) == expect
    assert preview.structured_content["sha256"] == expect


@pytest.mark.integration
def test_r5_gif_picture_keeps_mime(tmp_path: Path) -> None:
    """F3: a non-PNG picture keeps its MIME type; only the size changes."""
    import base64 as _b64

    gif = (
        b"GIF89a\x01\x00\x01\x00\x80\x00\x00\x00\x00\x00\xff\xff\xff"
        b"!\xf9\x04\x01\x00\x00\x00\x00,\x00\x00\x00\x00\x01\x00\x01\x00\x00\x02\x02D\x01\x00;"
    )
    uri = _b64.b64encode(gif).decode()
    raw = _native.markdown_to_docx(f"hi ![p](data:image/gif;base64,{uri})")
    raw = bytes(raw[0] if isinstance(raw, tuple) else raw)
    (tmp_path / "g.docx").write_bytes(raw)
    with _within():
        (text,) = call(tmp_path, ("docx_text", {"path": "g.docx"}))
        (preview,) = call(tmp_path, ("docx_preview", {"path": "g.docx"}))
    assert not text.is_error, text.content[0].text[:200]
    assert not preview.is_error, preview.content[0].text[:200]
    assert "[image1]: <image/gif," in text.content[0].text, text.content[0].text[-500:]
    assert "[image1]: <image/gif," in preview.structured_content["markdown"]
    assert "base64" not in text.content[0].text
    assert "base64" not in preview.structured_content["markdown"]


@pytest.mark.integration
def test_r5_utf16le_declared_image_kept_as_xml(tmp_path: Path) -> None:
    """F4: UTF-16LE XML sniffed as XML even when declared as image/png."""
    import io as _io

    utf16le = b"\xff\xfe" + '<?xml version="1.0"?><root/>'.encode("utf-16-le")
    raw = _native.markdown_to_docx("hello")
    raw = bytes(raw[0] if isinstance(raw, tuple) else raw)
    out = _io.BytesIO()
    with ZipFile(_io.BytesIO(raw)) as src, ZipFile(out, "w") as dst:
        for info in src.infolist():
            data = src.read(info)
            if info.filename == "[Content_Types].xml":
                data = data.replace(
                    b"</Types>",
                    b'<Override PartName="/word/media/custom.xml" ContentType="image/png"/></Types>',
                )
            dst.writestr(info.filename, data)
        dst.writestr("word/media/custom.xml", utf16le)
    data = out.getvalue()
    rebuilt, _xml_total = server._admitted_view(data, "u.docx")
    with ZipFile(_io.BytesIO(rebuilt)) as z:
        assert z.read("word/media/custom.xml") == utf16le


# -- round 6: bound the time, not the bytes -----------------------------------

_R6_W = W
_R6_R = "http://schemas.openxmlformats.org/officeDocument/2006/relationships"
_R6_PKG_REL = "http://schemas.openxmlformats.org/package/2006/relationships"
_R6_CT_NS = "http://schemas.openxmlformats.org/package/2006/content-types"
_R6_V = "urn:schemas-microsoft-com:vml"
_R6_WP = "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing"
_R6_MAIN_CT = "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"
_R6_HEADER_CT = "application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml"


def _r6_text(kib: float) -> str:
    return "word " * int(kib * 1024 // 5)


def _r6_doc(body: str) -> str:
    return (
        '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n'
        f'<w:document xmlns:w="{_R6_W}"><w:body>{body}<w:sectPr/></w:body></w:document>'
    )


def _r6_content_types(overrides: list[tuple[str, str]]) -> bytes:
    more = "".join(f'<Override PartName="/{n}" ContentType="{t}"/>' for n, t in overrides)
    return (
        '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n'
        f'<Types xmlns="{_R6_CT_NS}"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>'
        f'<Default Extension="xml" ContentType="application/xml"/>{more}</Types>'
    ).encode()


def _r6_root_rels(main: str) -> bytes:
    return (
        '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n'
        f'<Relationships xmlns="{_R6_PKG_REL}"><Relationship Id="rId1" Type="{_R6_R}/officeDocument" Target="{main}"/></Relationships>'
    ).encode()


def _r6_build(parts: dict[str, bytes], main: str = "word/document.xml") -> bytes:
    from zipfile import ZIP_DEFLATED

    out = BytesIO()
    with ZipFile(out, "w", ZIP_DEFLATED) as zf:
        for name, body in parts.items():
            zf.writestr(name, body)
    return out.getvalue()


def _r6_bypass_docx(case: str) -> bytes:
    """One review bypass shape: ~1 MiB of text in one logical paragraph."""
    from xml.sax.saxutils import escape as _escape

    t = _escape(_r6_text(1024))
    one = f"<w:p><w:r><w:t>{t}</w:t></w:r></w:p>"
    doc = _r6_doc
    main = "word/document.xml"
    parts: dict[str, bytes] = {}
    if case == "ppr":
        parts[main] = doc(f'<w:p><w:pPr><w:pStyle w:val="Normal"/></w:pPr><w:r><w:t>{t}</w:t></w:r></w:p>').encode()
    elif case == "ppr-wordlike":
        parts[main] = doc(
            f'<w:p w14:paraId="1A2B3C4D" w:rsidR="00A1B2C3" xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml">'
            f'<w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr>'
            f'<w:r><w:rPr><w:rFonts w:ascii="Times New Roman"/></w:rPr><w:t>{t}</w:t></w:r></w:p>'
        ).encode()
    elif case == "attr-slash":
        parts[main] = doc(f'<w:p w:rsidRPr="ABCD/"><w:r><w:t>{t}</w:t></w:r></w:p>').encode()
    elif case == "attr-slash-inside":
        parts[main] = doc(f'<w:p w:rsidRPr="AB/>CD"><w:r><w:t>{t}</w:t></w:r></w:p>').encode()
    elif case == "comment":
        chunks = [t[i : i + 100 * 1024] for i in range(0, len(t), 100 * 1024)]
        runs = "<!-- </w:p> -->".join(f"<w:r><w:t>{x}</w:t></w:r>" for x in chunks)
        parts[main] = doc(f"<w:p>{runs}</w:p>").encode()
    elif case == "cdata":
        chunks = [t[i : i + 100 * 1024] for i in range(0, len(t), 100 * 1024)]
        parts[main] = doc(f"<w:p><w:r><w:t>{'<![CDATA[</w:p>]]>'.join(chunks)}</w:t></w:r></w:p>").encode()
    elif case == "pi":
        chunks = [t[i : i + 100 * 1024] for i in range(0, len(t), 100 * 1024)]
        runs = "<?x </w:p> ?>".join(f"<w:r><w:t>{x}</w:t></w:r>" for x in chunks)
        parts[main] = doc(f"<w:p>{runs}</w:p>").encode()
    elif case == "txbx-vml":
        box = (
            f'<w:r><w:pict><v:shape xmlns:v="{_R6_V}"><v:textbox><w:txbxContent>'
            "<w:p><w:r><w:t>in the box</w:t></w:r></w:p></w:txbxContent></v:textbox></v:shape></w:pict></w:r>"
        )
        parts[main] = doc(f"<w:p>{box}<w:r><w:t>{t}</w:t></w:r></w:p>").encode()
    elif case == "txbx-drawingml":
        box = (
            '<w:r><mc:AlternateContent xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006">'
            f'<mc:Choice Requires="wps"><w:drawing><wp:inline xmlns:wp="{_R6_WP}"><wp:extent cx="1" cy="1"/>'
            '<wp:docPr id="1" name="tb"/><a:graphic xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">'
            '<a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape">'
            '<wps:wsp xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:spBody><w:txbxContent>'
            "<w:p><w:r><w:t>in the box</w:t></w:r></w:p></w:txbxContent></wps:spBody></wps:wsp>"
            "</a:graphicData></a:graphic></wp:inline></w:drawing></mc:Choice>"
            f'<mc:Fallback><w:pict><v:shape xmlns:v="{_R6_V}"><v:textbox><w:txbxContent>'
            "<w:p><w:r><w:t>in the box</w:t></w:r></w:p></w:txbxContent></v:textbox></v:shape></w:pict></mc:Fallback>"
            "</mc:AlternateContent></w:r>"
        )
        parts[main] = doc(f"<w:p>{box}<w:r><w:t>{t}</w:t></w:r></w:p>").encode()
    elif case == "prefix":
        parts[main] = (
            '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n'
            f'<q:document xmlns:q="{_R6_W}"><q:body><q:p><q:r><q:t>{t}</q:t></q:r></q:p><q:sectPr/></q:body></q:document>'
        ).encode()
    elif case == "default-ns":
        parts[main] = (
            '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n'
            f'<document xmlns="{_R6_W}"><body><p><r><t>{t}</t></r></p><sectPr/></body></document>'
        ).encode()
    elif case == "header-odd-name":
        main = "word/document.xml"
        parts[main] = (
            '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n'
            f'<w:document xmlns:w="{_R6_W}" xmlns:r="{_R6_R}"><w:body>'
            "<w:p><w:r><w:t>small body</w:t></w:r></w:p>"
            '<w:sectPr><w:headerReference w:type="default" r:id="rIdH"/></w:sectPr>'
            "</w:body></w:document>"
        ).encode()
        hdr = (
            f'<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n<w:hdr xmlns:w="{_R6_W}">{one}</w:hdr>'
        ).encode()
        parts["word/h1.xml"] = hdr
        parts["word/_rels/document.xml.rels"] = (
            '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n'
            f'<Relationships xmlns="{_R6_PKG_REL}">'
            f'<Relationship Id="rIdH" Type="{_R6_R}/header" Target="h1.xml"/>'
            "</Relationships>"
        ).encode()
        full = dict(parts)
        full["[Content_Types].xml"] = _r6_content_types([(main, _R6_MAIN_CT), ("word/h1.xml", _R6_HEADER_CT)])
        full["_rels/.rels"] = _r6_root_rels(main)
        return _r6_build(full)
    elif case == "main-odd-path":
        main = "word/main.xml"
        parts[main] = doc(one).encode()
        full = dict(parts)
        full["[Content_Types].xml"] = _r6_content_types([(main, _R6_MAIN_CT)])
        full["_rels/.rels"] = _r6_root_rels(main)
        return _r6_build(full)
    else:
        raise AssertionError(f"unknown bypass case {case!r}")
    full = dict(parts)
    full["[Content_Types].xml"] = _r6_content_types([(main, _R6_MAIN_CT)])
    full["_rels/.rels"] = _r6_root_rels(main)
    return _r6_build(full)


_R6_BYPASS_CASES = [
    "ppr",
    "ppr-wordlike",
    "attr-slash",
    "attr-slash-inside",
    "comment",
    "cdata",
    "pi",
    "txbx-vml",
    "txbx-drawingml",
    "prefix",
    "default-ns",
    "header-odd-name",
    "main-odd-path",
]


@pytest.mark.integration
@pytest.mark.parametrize("case", _R6_BYPASS_CASES)
@pytest.mark.parametrize("tool", ["docx_text", "docx_preview"])
def test_r6_bypass_shapes_hit_deadline(tmp_path: Path, monkeypatch: pytest.MonkeyPatch, case: str, tool: str) -> None:
    """R5-1/2/3: every admitted bypass shape answers with the deadline, fast."""
    import time as _time

    monkeypatch.setenv("JUBARTE_MCP_DEADLINE_S", "2")
    (tmp_path / "one.docx").write_bytes(_r6_bypass_docx(case))
    (tmp_path / "warm.docx").write_bytes(make_document("warm"))
    with _within():
        (warmed,) = call(tmp_path, ("docx_text", {"path": "warm.docx"}))
        assert not warmed.is_error, warmed.content[0].text[:200]
    start = _time.monotonic()
    with _within():
        (result,) = call(tmp_path, (tool, {"path": "one.docx"}))
    elapsed = _time.monotonic() - start
    assert elapsed < 5, (case, tool, elapsed)
    assert result.is_error, (case, tool, result.content[0].text[:200] if result.content else result)
    assert "2 s" in result.content[0].text, (case, tool, result.content[0].text[:200])
    assert "#189" in result.content[0].text or "issue #189" in result.content[0].text


@pytest.mark.integration
@pytest.mark.parametrize("tool", ["docx_text", "docx_preview"])
def test_r6_many_small_paragraphs_hit_deadline(tmp_path: Path, monkeypatch: pytest.MonkeyPatch, tool: str) -> None:
    """R5-4: 24 paragraphs just under the old limit cost minutes; the deadline bounds the call."""
    import time as _time
    from xml.sax.saxutils import escape as _escape

    monkeypatch.setenv("JUBARTE_MCP_DEADLINE_S", "2")
    t = _escape(_r6_text(127))
    body = "".join(f"<w:p><w:r><w:t>{t}</w:t></w:r></w:p>" for _ in range(24))
    (tmp_path / "many.docx").write_bytes(package(body))
    (tmp_path / "warm.docx").write_bytes(make_document("warm"))
    with _within():
        (warmed,) = call(tmp_path, ("docx_text", {"path": "warm.docx"}))
        assert not warmed.is_error, warmed.content[0].text[:200]
    start = _time.monotonic()
    with _within():
        (result,) = call(tmp_path, (tool, {"path": "many.docx"}))
    elapsed = _time.monotonic() - start
    assert elapsed < 5, (tool, elapsed)
    assert result.is_error, (tool, result.content[0].text[:200] if result.content else result)
    assert "2 s" in result.content[0].text
    assert "#189" in result.content[0].text or "issue #189" in result.content[0].text


@pytest.mark.integration
def test_r6_worker_restarts_after_deadline(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    """The next call on a small document succeeds after a deadline kill."""
    monkeypatch.setenv("JUBARTE_MCP_DEADLINE_S", "2")
    (tmp_path / "one.docx").write_bytes(_r6_bypass_docx("ppr"))
    with _within():
        (bad,) = call(tmp_path, ("docx_text", {"path": "one.docx"}))
    assert bad.is_error and "2 s" in bad.content[0].text
    (tmp_path / "small.docx").write_bytes(make_document("hello after deadline"))
    with _within():
        (good,) = call(tmp_path, ("docx_text", {"path": "small.docx"}))
        (preview,) = call(tmp_path, ("docx_preview", {"path": "small.docx"}))
    assert not good.is_error, good.content[0].text[:200]
    assert not preview.is_error, preview.content[0].text[:200]
    assert "hello after deadline" in good.content[0].text


def _r6_inflate_package(gib: float) -> bytes:
    """A package whose document.xml declares `gib` GiB of paragraph-less text."""
    from zipfile import ZIP_DEFLATED

    n = int(gib * 1024**3)
    head = (
        '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n'
        f'<w:document xmlns:w="{_R6_W}"><w:body><w:sectPr/>'.encode()
    )
    tail = b"</w:body></w:document>"
    out = BytesIO()
    with ZipFile(out, "w", ZIP_DEFLATED) as zf:
        zf.writestr("[Content_Types].xml", _r6_content_types([("word/document.xml", _R6_MAIN_CT)]))
        zf.writestr("_rels/.rels", _r6_root_rels("word/document.xml"))
        with zf.open("word/document.xml", "w", force_zip64=True) as stream:  # type: ignore[arg-type]
            stream.write(head)
            chunk = b"x" * (64 * 1024 * 1024)
            left = n - len(head) - len(tail)
            while left > 0:
                take = min(left, len(chunk))
                stream.write(chunk[:take])
                left -= take
            stream.write(tail)
    return out.getvalue()


def _r6_rss_mib() -> float:
    import resource as _resource

    rss = _resource.getrusage(_resource.RUSAGE_SELF).ru_maxrss
    # macOS reports bytes, Linux KiB.
    return rss / (1024 * 1024) if rss > 10**7 else rss / 1024


@pytest.mark.integration
@pytest.mark.parametrize("gib", [1, 2])
def test_r6_inflate_refused_without_inflating(tmp_path: Path, gib: float) -> None:
    """R5-5: GiB story parts are refused from the central directory alone.

    Admission runs in a fresh subprocess, so its peak RSS proves nothing
    was inflated; the parent only builds the (highly compressible) probe.
    """
    import json as _json
    import subprocess as _subprocess
    import sys as _sys

    data = _r6_inflate_package(gib)
    probe = tmp_path / "big.docx"
    probe.write_bytes(data)
    code = (
        "import json, resource, sys, time\n"
        "from jubarte import mcp_server as server\n"
        "t0 = time.monotonic()\n"
        "try:\n"
        "    server._admitted_view(open(sys.argv[1], 'rb').read(), 'big.docx')\n"
        "    out = {'admitted': True}\n"
        "except Exception as exc:\n"
        "    out = {'admitted': False, 'error': str(exc)}\n"
        "out['elapsed'] = time.monotonic() - t0\n"
        "rss = resource.getrusage(resource.RUSAGE_SELF).ru_maxrss\n"
        "out['rss_mib'] = rss / (1024 * 1024) if rss > 10**7 else rss / 1024\n"
        "print(json.dumps(out))\n"
    )
    with _within():
        proc = _subprocess.run(
            [_sys.executable, "-c", code, str(probe)],
            capture_output=True,
            text=True,
            timeout=60,
        )
    assert proc.returncode == 0, proc.stderr[-500:]
    out = _json.loads(proc.stdout.strip().splitlines()[-1])
    assert not out["admitted"], out
    assert "too large" in out["error"], out
    assert out["elapsed"] < 1, out
    assert out["rss_mib"] < 400, out


@pytest.mark.integration
def test_r6_tracked_change_paragraph_reads_normally(tmp_path: Path) -> None:
    """R5-6: a 480-run tracked-change paragraph (134 KiB XML, 17 K text) reads."""
    from xml.sax.saxutils import escape as _escape

    runs = "".join(
        f'<w:ins w:id="{i}" w:author="A" w:date="2026-01-01T00:00:00Z">'
        f"<w:r><w:t>{_escape('change text ')}</w:t></w:r></w:ins>"
        for i in range(240)
    ) + "".join(
        f'<w:del w:id="{1000 + i}" w:author="A" w:date="2026-01-01T00:00:00Z">'
        f"<w:r><w:delText>{_escape('gone text ')}</w:delText></w:r></w:del>"
        for i in range(240)
    )
    (tmp_path / "redline.docx").write_bytes(package(f"<w:p>{runs}</w:p>"))
    with _within():
        (text,) = call(tmp_path, ("docx_text", {"path": "redline.docx"}))
        (preview,) = call(tmp_path, ("docx_preview", {"path": "redline.docx"}))
        (changes,) = call(tmp_path, ("docx_changes", {"path": "redline.docx"}))
    assert not text.is_error, text.content[0].text[:200]
    assert not preview.is_error, preview.content[0].text[:200]
    assert not changes.is_error
    assert "change text" in text.content[0].text


@pytest.mark.integration
def test_r6_inspect_reports_original_sha_deterministically(tmp_path: Path) -> None:
    """R5-8: docx_inspect names the user's sha; the rebuild is deterministic."""
    import hashlib as _hashlib

    fixture = (
        Path(__file__).resolve().parents[2]
        / "tests/corpus/fresh_docx_fixtures_and_redlines/docx_lots_of_comments_addition_removal.docx"
    )
    data = fixture.read_bytes()
    (tmp_path / "pictures.docx").write_bytes(data)
    with _within():
        (first,) = call(tmp_path, ("docx_inspect", {"path": "pictures.docx"}))
        (second,) = call(tmp_path, ("docx_inspect", {"path": "pictures.docx"}))
    assert not first.is_error and not second.is_error
    expect = _hashlib.sha256(data).hexdigest()
    assert first.structured_content["source_sha256"] == expect
    assert second.structured_content["source_sha256"] == expect
    assert first.structured_content == second.structured_content
    a, _ = server._admitted_view(data, "pictures.docx")
    b, _ = server._admitted_view(data, "pictures.docx")
    assert a == b


@pytest.mark.integration
def test_r6_utf32_bom_sniffed_before_utf16(tmp_path: Path) -> None:
    """R5-11: a UTF-32 BOM is sniffed as XML even when declared as image/png."""
    import io as _io

    for bom, enc in (
        (b"\xff\xfe\x00\x00", "utf-32-le"),
        (b"\x00\x00\xfe\xff", "utf-32-be"),
    ):
        payload = bom + '<?xml version="1.0"?><root/>'.encode(enc)
        raw = _native.markdown_to_docx("hello")
        raw = bytes(raw[0] if isinstance(raw, tuple) else raw)
        out = _io.BytesIO()
        with ZipFile(_io.BytesIO(raw)) as src, ZipFile(out, "w") as dst:
            for info in src.infolist():
                body = src.read(info)
                if info.filename == "[Content_Types].xml":
                    body = body.replace(
                        b"</Types>",
                        b'<Override PartName="/word/media/custom.xml" ContentType="image/png"/></Types>',
                    )
                dst.writestr(info.filename, body)
            dst.writestr("word/media/custom.xml", payload)
        rebuilt, _xml_total = server._admitted_view(out.getvalue(), "u.docx")
        with ZipFile(_io.BytesIO(rebuilt)) as zf:
            assert zf.read("word/media/custom.xml") == payload


# -- round 7: harden the deadline worker ---------------------------------------

_R7_SLOW_KIB = 1024


def _r7_probe_source(tmpdir: str, slow_name: str = "slow.docx") -> str:
    """Probe: warm the worker, start a slow call, print the worker pid."""
    return (
        "import json, os, sys, threading, time\n"
        "def main():\n"
        "    sys.path.insert(0, os.environ['TMA_DIR'])\n"
        "    sys.path.insert(0, os.environ['SRV_DIR'])\n"
        "    from pathlib import Path\n"
        "    from jubarte import mcp_server as server\n"
        "    import test_mcp_apps as tma\n"
        "    from xml.sax.saxutils import escape\n"
        f"    tmp = Path({tmpdir!r}); tmp.mkdir(parents=True, exist_ok=True)\n"
        "    t = escape('word ' * (1024 * 1024 // 5))\n"
        f"    (tmp / {slow_name!r}).write_bytes(tma.package(f'<w:p><w:pPr/><w:r><w:t>{{t}}</w:t></w:r></w:p>'))\n"
        "    (tmp / 's.docx').write_bytes(tma.make_document('hi'))\n"
        "    tma.call(tmp, ('docx_text', {'path': 's.docx'}))\n"
        "    import jubarte.mcp_server as _s\n"
        "    pids = _s._worker_pids()\n"
        "    print(json.dumps({'pids': pids}), flush=True)\n"
        "    def go():\n"
        "        try:\n"
        "            tma.call(tmp, ('docx_text', {'path': 'slow.docx'}))\n"
        "        except Exception:\n"
        "            pass\n"
        "    th = threading.Thread(target=go, daemon=True)\n"
        "    th.start()\n"
        "    time.sleep(120)\n"
        "if __name__ == '__main__':\n"
        "    main()\n"
    )


def _r7_worker_alive(pid: int) -> bool:
    import os as _os

    try:
        _os.kill(pid, 0)
        return True
    except ProcessLookupError:
        return False
    except PermissionError:
        return True


def _r7_run_probe(tmp_path: Path, sig: str) -> dict[str, object]:
    """Spawn the probe, kill the probe parent, report worker liveness."""
    import json as _json
    import os as _os
    import signal as _signal
    import subprocess as _subprocess
    import sys as _sys
    import time as _time

    repo = Path(__file__).resolve().parents[2]
    env = dict(
        _os.environ,
        PYTHONPATH=f"{repo}/.scratch/bot9/python:{repo}/jubarte-python/tests",
        PYTHONDONTWRITEBYTECODE="1",
        TMA_DIR=str(repo / "jubarte-python/tests"),
        SRV_DIR=str(repo / ".scratch/bot9/python"),
        JUBARTE_MCP_DEADLINE_S="30",
    )
    probe = tmp_path / "_r7_probe.py"
    probe.write_text(_r7_probe_source(str(tmp_path / "r7work")))
    proc = _subprocess.Popen(
        [_sys.executable, "-B", str(probe)],
        stdout=_subprocess.PIPE,
        stderr=_subprocess.PIPE,
        text=True,
        env=env,
        cwd=str(repo),
    )
    assert proc.stdout is not None
    line = proc.stdout.readline()
    info = _json.loads(line)
    pids = [int(p) for p in info["pids"]]
    assert pids, info
    _time.sleep(0.5)
    proc.send_signal(getattr(_signal, sig))
    try:
        proc.wait(timeout=10)
    except Exception:
        proc.kill()
        proc.wait(timeout=10)
    out: dict[str, object] = {"pids": pids}
    deadline = _time.monotonic() + 3.0
    alive: list[int] = []
    while _time.monotonic() < deadline:
        alive = [p for p in pids if _r7_worker_alive(p)]
        if not alive:
            break
        _time.sleep(0.1)
    out["alive_after_3s"] = alive
    for p in alive:
        with _os.popen(f"kill -9 {p}") as _x:
            pass
    return out


@pytest.mark.integration
def test_r7_sigterm_midcall_no_orphan(tmp_path: Path) -> None:
    """Finding 1: SIGTERM mid-call leaves no worker behind."""
    with _within():
        out = _r7_run_probe(tmp_path, "SIGTERM")
    assert out["alive_after_3s"] == [], out


@pytest.mark.integration
def test_r7_sigkill_parent_no_orphan(tmp_path: Path) -> None:
    """Finding 1: SIGKILL of the parent leaves no worker behind."""
    with _within():
        out = _r7_run_probe(tmp_path, "SIGKILL")
    assert out["alive_after_3s"] == [], out


@pytest.mark.integration
def test_r7_concurrent_small_not_blocked(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    """Finding 2: a slow call does not head-of-line block a small one."""
    import threading as _threading
    import time as _time
    from xml.sax.saxutils import escape as _escape

    monkeypatch.setenv("JUBARTE_MCP_DEADLINE_S", "5")
    monkeypatch.delenv("JUBARTE_MCP_WORKERS", raising=False)
    t = _escape("word " * (1024 * 1024 // 5))
    (tmp_path / "slow.docx").write_bytes(package(f"<w:p><w:pPr/><w:r><w:t>{t}</w:t></w:r></w:p>"))
    (tmp_path / "small.docx").write_bytes(make_document("hello"))
    with _within():
        # Warm the pool so the timer measures the deadline, not the spawn.
        (warmed,) = call(tmp_path, ("docx_text", {"path": "small.docx"}))
        assert not warmed.is_error, warmed.content[0].text[:200]
        results: dict[str, dict[str, object]] = {}

        def run_slow() -> None:
            start = _time.monotonic()
            (result,) = call(tmp_path, ("docx_text", {"path": "slow.docx"}))
            results["slow"] = {
                "elapsed": round(_time.monotonic() - start, 3),
                "err": result.is_error,
                "head": result.content[0].text[:100],
            }

        def run_small() -> None:
            _time.sleep(0.3)
            start = _time.monotonic()
            (result,) = call(tmp_path, ("docx_text", {"path": "small.docx"}))
            results["small"] = {
                "elapsed": round(_time.monotonic() - start, 3),
                "err": result.is_error,
                "head": result.content[0].text[:60],
            }

        slow_th = _threading.Thread(target=run_slow)
        small_th = _threading.Thread(target=run_small)
        wall_start = _time.monotonic()
        slow_th.start()
        small_th.start()
        slow_th.join(40)
        small_th.join(40)
        wall = round(_time.monotonic() - wall_start, 3)
        assert not slow_th.is_alive() and not small_th.is_alive(), results
    assert results["small"]["err"] is False, results
    assert float(results["small"]["elapsed"]) < 2, results
    assert results["slow"]["err"] is True, results
    assert "5 s" in str(results["slow"]["head"]), results
    assert wall < 8, results


@pytest.mark.integration
def test_r7_oversized_reply_is_bounded(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    """Finding 3: a reply past JUBARTE_MCP_MAX_REPLY_BYTES is a tool error."""
    import jubarte.mcp_server as _server

    (tmp_path / "big.docx").write_bytes(make_document("x" * 5000))
    (tmp_path / "small.docx").write_bytes(make_document("hi"))
    with _within():
        with _server._WORKER_LOCK:
            _server._stop_all_locked()
        monkeypatch.setenv("JUBARTE_MCP_MAX_REPLY_BYTES", "1024")
        with _server._WORKER_LOCK:
            _server._stop_all_locked()
        (bad,) = call(tmp_path, ("docx_text", {"path": "big.docx"}))
        assert bad.is_error, bad.content
        assert "reply" in bad.content[0].text.lower(), bad.content[0].text[:200]
        with _server._WORKER_LOCK:
            _server._stop_all_locked()
        monkeypatch.delenv("JUBARTE_MCP_MAX_REPLY_BYTES", raising=False)
        (good,) = call(tmp_path, ("docx_text", {"path": "small.docx"}))
        assert not good.is_error, good.content[0].text[:200]
        assert "hi" in good.content[0].text
        with _server._WORKER_LOCK:
            _server._stop_all_locked()


@pytest.mark.integration
def test_r7_sigkill_midcall_reports_crash(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    """Finding 4: a worker killed mid-call reports a crash, then recovers."""
    import os as _os
    import threading as _threading
    import time as _time
    from xml.sax.saxutils import escape as _escape

    import jubarte.mcp_server as _server

    monkeypatch.setenv("JUBARTE_MCP_DEADLINE_S", "30")
    monkeypatch.delenv("JUBARTE_MCP_WORKERS", raising=False)
    t = _escape("word " * (1024 * 1024 // 5))
    (tmp_path / "slow.docx").write_bytes(package(f"<w:p><w:pPr/><w:r><w:t>{t}</w:t></w:r></w:p>"))
    (tmp_path / "small.docx").write_bytes(make_document("hello"))
    with _within():
        (warmed,) = call(tmp_path, ("docx_text", {"path": "small.docx"}))
        assert not warmed.is_error, warmed.content[0].text[:200]
        pids = _server._worker_pids()
        assert pids, "no worker after warm call"
        outcome: dict[str, object] = {}

        def run_slow() -> None:
            start = _time.monotonic()
            (result,) = call(tmp_path, ("docx_text", {"path": "slow.docx"}))
            outcome["elapsed"] = round(_time.monotonic() - start, 3)
            outcome["err"] = result.is_error
            outcome["text"] = result.content[0].text

        th = _threading.Thread(target=run_slow)
        th.start()
        _time.sleep(0.5)
        for pid in _server._worker_pids():
            with _os.popen(f"kill -9 {pid}"):
                pass
        th.join(30)
        assert not th.is_alive(), outcome
    assert outcome["err"] is True, outcome
    text = str(outcome["text"])
    assert "crashed" in text, text[:200]
    assert len(text.strip()) > len("crashed"), text[:200]
    with _within():
        (recovered,) = call(tmp_path, ("docx_text", {"path": "small.docx"}))
    assert not recovered.is_error, recovered.content[0].text[:200]
    assert "hello" in recovered.content[0].text


@pytest.mark.integration
def test_r7_build_server_warms_a_worker(tmp_path: Path) -> None:
    """Finding 5: build_server starts one worker in the background."""
    import time as _time

    import jubarte.mcp_server as _server

    with _within():
        with _server._WORKER_LOCK:
            _server._stop_all_locked()
        _server.build_server(root=tmp_path)
        end = _time.monotonic() + 10
        pids: list[int] = []
        while _time.monotonic() < end:
            pids = _server._worker_pids()
            if pids:
                break
            _time.sleep(0.1)
        assert pids, "no worker warmed by build_server"
        with _server._WORKER_LOCK:
            _server._stop_all_locked()


# -- round 8: close the last worker gaps -------------------------------------


@pytest.mark.integration
def test_r8_deadline_covers_recv_read(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    """Finding 1: a stalled reply read still hits the deadline, then recovers."""
    import pickle as _pickle
    import threading as _threading
    import time as _time

    import jubarte.mcp_server as _server

    monkeypatch.setenv("JUBARTE_MCP_DEADLINE_S", "3")
    (tmp_path / "small.docx").write_bytes(make_document("hello"))
    with _within():
        with _server._WORKER_LOCK:
            _server._stop_all_locked()
        closed = _threading.Event()
        captured: dict[str, object] = {}
        orig_spawn = _server._spawn_worker_locked

        class _FakeProc:
            exitcode: object = None
            pid: object = 999999

            def is_alive(self) -> bool:
                return True

            def terminate(self) -> None:
                closed.set()

            def kill(self) -> None:
                closed.set()

            def join(self, timeout: float | None = None) -> None:
                return None

        class _FakeConn:
            def send(self, obj: object) -> None:
                captured["obj"] = obj

            def poll(self, timeout: float | None = None) -> bool:
                return True

            def recv_bytes(self, maxlength: int | None = None) -> bytes:
                seq = captured["obj"][0] if "obj" in captured else 1  # type: ignore[index]
                # Drip-feed for 8 s: long past the 3 s deadline. A close
                # (the deadline kill) interrupts the stall with EOF.
                waited = 0.0
                while waited < 8.0:
                    if closed.is_set():
                        raise EOFError("closed")
                    _time.sleep(0.05)
                    waited += 0.05
                return _pickle.dumps((seq, True, ("hello", [])))

            def close(self) -> None:
                closed.set()

        def _fake_spawn() -> Any:
            # Called with _WORKER_LOCK held (like the real spawn).
            _server._POOL_TOTAL += 1
            proc, conn = _FakeProc(), _FakeConn()
            _server._POOL_ALL.add(proc)  # type: ignore[arg-type]
            return proc, conn

        monkeypatch.setattr(_server, "_spawn_worker_locked", _fake_spawn)
        start = _time.monotonic()
        (bad,) = call(tmp_path, ("docx_text", {"path": "small.docx"}))
        elapsed = _time.monotonic() - start
        assert bad.is_error, bad.content
        text = bad.content[0].text
        assert "3 s" in text, text[:200]
        assert "#189" in text or "issue #189" in text, text[:200]
        assert elapsed < 5.0, f"read not deadline-bound: {elapsed:.2f}s: {text[:100]}"
        # The next call runs on a real worker and succeeds.
        monkeypatch.setattr(_server, "_spawn_worker_locked", orig_spawn)
        with _server._WORKER_LOCK:
            _server._stop_all_locked()
            _server._POOL_ALL.clear()
            _server._POOL_TOTAL = 0
        (tmp_path / "after.docx").write_bytes(make_document("hello after deadline"))
        (good,) = call(tmp_path, ("docx_text", {"path": "after.docx"}))
        assert not good.is_error, good.content[0].text[:200]
        assert "hello after deadline" in good.content[0].text
        with _server._WORKER_LOCK:
            _server._stop_all_locked()


@pytest.mark.integration
def test_r8_pool_wait_counts_against_deadline(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    """Finding 2: waiting for a free worker counts against the call's deadline."""
    import time as _time

    import jubarte.mcp_server as _server

    monkeypatch.setenv("JUBARTE_MCP_WORKERS", "1")
    monkeypatch.setenv("JUBARTE_MCP_DEADLINE_S", "30")
    (tmp_path / "small.docx").write_bytes(make_document("hello"))
    with _within():
        with _server._WORKER_LOCK:
            _server._stop_all_locked()
        # Warm so one worker exists, then hold it to simulate saturation.
        (warmed,) = call(tmp_path, ("docx_text", {"path": "small.docx"}))
        assert not warmed.is_error, warmed.content[0].text[:200]
        with _server._WORKER_LOCK:
            assert _server._POOL_IDLE, "no idle worker to hold"
            held = _server._POOL_IDLE.pop()
        try:
            monkeypatch.setenv("JUBARTE_MCP_DEADLINE_S", "2")
            start = _time.monotonic()
            (result,) = call(tmp_path, ("docx_text", {"path": "small.docx"}))
            elapsed = _time.monotonic() - start
        finally:
            with _server._WORKER_LOCK:
                _server._POOL_IDLE.append(held)
                _server._POOL_COND.notify_all()
        assert elapsed < 3.0, f"waited past the deadline without an error: {elapsed:.2f}s"
        assert result.is_error, "expected a busy-pool error while saturated"
        text = result.content[0].text
        assert "JUBARTE_MCP_WORKERS" in text, text[:300]
        assert "busy" in text.lower(), text[:300]
        with _server._WORKER_LOCK:
            _server._stop_all_locked()


def test_r8_sigterm_handler_only_from_main(tmp_path: Path) -> None:
    """Finding 3: build_server and worker spawn install no signal handlers."""
    import signal as _signal
    import time as _time

    import jubarte.mcp_server as _server

    with _within():
        previous = _signal.getsignal(_signal.SIGTERM)
        old_flag = _server._SHUTDOWN_INSTALLED
        old_sig_flag = getattr(_server, "_SIGTERM_INSTALLED", False)
        try:
            _signal.signal(_signal.SIGTERM, _signal.SIG_DFL)
            _server._SHUTDOWN_INSTALLED = False
            if hasattr(_server, "_SIGTERM_INSTALLED"):
                _server._SIGTERM_INSTALLED = False
            before = _signal.getsignal(_signal.SIGTERM)
            with _server._WORKER_LOCK:
                _server._stop_all_locked()
            _server.build_server(root=tmp_path)
            # Let the background warm thread run its spawn, if any.
            _time.sleep(1.0)
            (tmp_path / "s.docx").write_bytes(make_document("hi"))
            (result,) = call(tmp_path, ("docx_text", {"path": "s.docx"}))
            assert not result.is_error, result.content[0].text[:200]
            after = _signal.getsignal(_signal.SIGTERM)
            assert after == before, f"build_server/spawn changed SIGTERM: {before!r} -> {after!r}"
        finally:
            with _server._WORKER_LOCK:
                _server._stop_all_locked()
            _server._SHUTDOWN_INSTALLED = old_flag
            if hasattr(_server, "_SIGTERM_INSTALLED"):
                _server._SIGTERM_INSTALLED = old_sig_flag
            try:
                _signal.signal(_signal.SIGTERM, previous)  # type: ignore[arg-type]
            except Exception:
                pass


@pytest.mark.integration
def test_r8_worker_has_lifeline(tmp_path: Path) -> None:
    """Finding 4: each worker dies when the parent's lifeline closes."""
    import os as _os
    import time as _time

    import jubarte.mcp_server as _server

    with _within():
        with _server._WORKER_LOCK:
            _server._stop_all_locked()
        (tmp_path / "small.docx").write_bytes(make_document("hi"))
        (warmed,) = call(tmp_path, ("docx_text", {"path": "small.docx"}))
        assert not warmed.is_error, warmed.content[0].text[:200]
        lifelines = getattr(_server, "_POOL_LIFELINES", None)
        assert lifelines, "no lifeline pipe tracked for the pool worker"
        with _server._WORKER_LOCK:
            write_fds = list(lifelines.values())
        assert write_fds, "lifeline table is empty"
        pids = _server._worker_pids()
        assert pids, "no worker after warm call"
        for fd in write_fds:
            with contextlib.suppress(Exception):
                fd.close() if hasattr(fd, "close") else _os.close(fd)
        end = _time.monotonic() + 5.0
        remaining_pids = pids
        while _time.monotonic() < end:
            remaining_pids = _server._worker_pids()
            if not remaining_pids:
                break
            _time.sleep(0.1)
        assert remaining_pids == [], f"worker survived lifeline close: {remaining_pids}"
        with _server._WORKER_LOCK:
            _server._stop_all_locked()


# -- round 9: worker ownership, honest pool errors, FIFO ----------------------


def _r9_partial_frame_child(conn: Any) -> None:
    """Send a reply header plus a fragment, then die mid-frame (exit 3)."""
    import os as _os
    import struct as _struct

    try:
        conn.recv()
    except Exception:
        pass
    frame = _struct.pack("!I", 1024 * 1024) + b"z" * 128
    _os.write(conn.fileno(), frame)
    _os._exit(3)


def _r9_stall_child(conn: Any) -> None:
    """Send a partial frame, then stall forever (never completes the frame)."""
    import os as _os
    import struct as _struct
    import time as _time

    try:
        conn.recv()
    except Exception:
        pass
    try:
        _os.write(conn.fileno(), _struct.pack("!I", 1024 * 1024) + b"z" * 128)
    except Exception:
        pass
    _time.sleep(60)


@pytest.mark.integration
def test_r9_stale_timer_kills_nobody(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    """Finding 1: a reply-read timer that fires after its call ended touches nothing.

    Call A completes (its timer is only "cancelled"); the already-decided
    callback is then fired while call B owns the same worker. B must still
    succeed. The race is injected with a monkeypatched hook, not a likely
    sleep: B taking the worker out of the idle pool is the event (polled
    under the lock with a timeout), and the 0.3 s afterwards is bounded
    positioning, not likelihood — B's 20000-paragraph document renders for
    seconds, so B is guaranteed to be blocked waiting for its reply while
    holding the worker when the stale callback fires.
    """
    import threading as _threading
    import time as _time
    from xml.sax.saxutils import escape as _escape

    import jubarte.mcp_server as _server

    monkeypatch.setenv("JUBARTE_MCP_DEADLINE_S", "20")
    monkeypatch.setenv("JUBARTE_MCP_WORKERS", "1")
    (tmp_path / "a.docx").write_bytes(make_document("call A payload"))
    body = "".join(
        f"<w:p><w:r><w:t>{_escape('line ' + str(i) + ' ' + 'y' * 120)}</w:t></w:r></w:p>" for i in range(20000)
    )
    (tmp_path / "b.docx").write_bytes(package(body))
    pending: list[Any] = []

    class _DeferredTimer:
        def __init__(self, interval: float, function: Any, *args: Any, **kwargs: Any) -> None:
            self.interval = interval
            self.function = function
            self.daemon = False
            self.cancelled = False
            pending.append(self)

        def start(self) -> None:
            pass

        def cancel(self) -> None:
            self.cancelled = True

        def fire(self) -> None:
            self.function()

    with _within():
        with _server._WORKER_LOCK:
            _server._stop_all_locked()
        (warmed,) = call(tmp_path, ("docx_text", {"path": "a.docx"}))
        assert not warmed.is_error, warmed.content[0].text[:200]
        monkeypatch.setattr(_server.threading, "Timer", _DeferredTimer)
        try:
            (done_a,) = call(tmp_path, ("docx_text", {"path": "a.docx"}))
            assert not done_a.is_error, done_a.content[0].text[:200]
            assert len(pending) == 1, pending
            stale = pending[0]
            assert stale.cancelled and stale.interval > 0
            out: dict[str, Any] = {}

            def run_b() -> None:
                start = _time.monotonic()
                (result,) = call(tmp_path, ("docx_text", {"path": "b.docx"}))
                full = result.content[0].text if result.content else ""
                out["elapsed"] = round(_time.monotonic() - start, 3)
                out["err"] = result.is_error
                out["head"] = full[:160]
                out["has_line_0"] = "line 0" in full

            th = _threading.Thread(target=run_b)
            th.start()
            # The event is B taking the worker: the idle pool drains while
            # B holds it. 0.3 s later B has sent its op and is blocked in
            # the reply-poll loop — its 20000-paragraph document renders for
            # seconds, so the stale callback below lands mid-render, while
            # B owns the worker. (Waiting for B to arm its own timer would
            # be too late: the timer arms only once the reply is ready.)
            owned = _time.monotonic() + 30
            while _time.monotonic() < owned:
                with _server._WORKER_LOCK:
                    if not _server._POOL_IDLE:
                        break
                _time.sleep(0.01)
            with _server._WORKER_LOCK:
                assert not _server._POOL_IDLE, f"B never took the worker: {out}"
            _time.sleep(0.3)
            stale.fire()
            th.join(timeout=40)
            assert not th.is_alive(), out
            assert out.get("err") is False, out
            assert out.get("has_line_0") is True, out
            (recovery,) = call(tmp_path, ("docx_text", {"path": "a.docx"}))
            assert not recovery.is_error, recovery.content[0].text[:200]
        finally:
            monkeypatch.undo()
            with _server._WORKER_LOCK:
                _server._stop_all_locked()


@pytest.mark.integration
def test_r9_waiter_past_deadline_keeps_worker(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    """Finding 2 (round 10: deterministic): a waiter past its deadline never takes a worker.

    The only worker is held out of the pool past the waiter's whole
    deadline, with pool total == desired so the waiter cannot spawn either:
    the waiter provably answers the busy-pool error without ever touching
    the worker. The worker then slides back and must be alive, unowned,
    and counted — and a recovery call succeeds on it.
    """
    import threading as _threading
    import time as _time

    import jubarte.mcp_server as _server

    monkeypatch.setenv("JUBARTE_MCP_WORKERS", "1")
    monkeypatch.setenv("JUBARTE_MCP_DEADLINE_S", "30")
    (tmp_path / "s.docx").write_bytes(make_document("hello"))
    with _within():
        with _server._WORKER_LOCK:
            _server._stop_all_locked()
        (warmed,) = call(tmp_path, ("docx_text", {"path": "s.docx"}))
        assert not warmed.is_error, warmed.content[0].text[:200]
        with _server._WORKER_LOCK:
            assert _server._POOL_TOTAL == 1, _server._POOL_TOTAL
            proc, conn = _server._POOL_IDLE.pop()
            pid = _server._pid_of(proc)
        assert pid, "no worker to hold"
        held = {"proc": proc, "conn": conn}
        monkeypatch.setenv("JUBARTE_MCP_DEADLINE_S", "2")
        out: dict[str, Any] = {}

        def waiter() -> None:
            start = _time.monotonic()
            (result,) = call(tmp_path, ("docx_text", {"path": "s.docx"}))
            out["elapsed"] = round(_time.monotonic() - start, 3)
            out["err"] = result.is_error
            out["head"] = result.content[0].text[:300] if result.content else ""

        th = _threading.Thread(target=waiter)
        try:
            th.start()
            # Hold the worker past the waiter's whole 2 s deadline: the
            # waiter must answer while the worker is still held.
            th.join(timeout=15)
            assert not th.is_alive(), out
            assert out.get("err") is True, out
            assert "JUBARTE_MCP_WORKERS" in str(out.get("head")), out
            assert "busy" in str(out.get("head")).lower(), out
            assert 1.0 <= float(out.get("elapsed", 0)) <= 15, out
            with _server._WORKER_LOCK:
                assert _server._POOL_TOTAL == 1, _server._POOL_TOTAL
                assert len(_server._POOL_IDLE) == 0, len(_server._POOL_IDLE)
                assert not _server._WORKER_OWNER, dict(_server._WORKER_OWNER)
        finally:
            if held["proc"] is not None:
                with _server._WORKER_LOCK:
                    _server._POOL_IDLE.append((held["proc"], held["conn"]))
                    held["proc"], held["conn"] = None, None
                    _server._POOL_COND.notify_all()
            th.join(timeout=15)
        try:
            assert _server._pid_of(proc) == pid, "held worker died"
            with _within():
                (recovery,) = call(tmp_path, ("docx_text", {"path": "s.docx"}))
            assert not recovery.is_error, recovery.content[0].text[:200]
        finally:
            with _server._WORKER_LOCK:
                _server._stop_all_locked()


@pytest.mark.integration
def test_r9_saturation_reports_busy(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    """Finding 3 (round 10: deterministic): a starved call names the pool.

    The only worker is held out of the pool for the small call's whole
    lifetime, with pool total == desired so it cannot spawn either: the
    small call provably cannot get a worker before its deadline. An event
    hooked on the queue wait (not a sleep) proves the call is queued, and
    the worker returns only after the call answers. It must answer "no
    worker became free within N s (JUBARTE_MCP_WORKERS=K workers were
    busy)".
    """
    import threading as _threading
    import time as _time

    import jubarte.mcp_server as _server

    monkeypatch.setenv("JUBARTE_MCP_WORKERS", "1")
    monkeypatch.setenv("JUBARTE_MCP_DEADLINE_S", "2")
    (tmp_path / "small.docx").write_bytes(make_document("hello"))
    with _within():
        with _server._WORKER_LOCK:
            _server._stop_all_locked()
        (warmed,) = call(tmp_path, ("docx_text", {"path": "small.docx"}))
        assert not warmed.is_error, warmed.content[0].text[:200]
        with _server._WORKER_LOCK:
            assert _server._POOL_TOTAL == 1, _server._POOL_TOTAL
            proc, conn = _server._POOL_IDLE.pop()
        held = {"proc": proc, "conn": conn}
        entered = _threading.Event()
        real_wait = _server._POOL_COND.wait

        def _signalling_wait(timeout: float | None = None) -> bool:
            entered.set()
            return real_wait(timeout=timeout)

        monkeypatch.setattr(_server._POOL_COND, "wait", _signalling_wait)
        out: dict[str, Any] = {}

        def run_small() -> None:
            start = _time.monotonic()
            (result,) = call(tmp_path, ("docx_text", {"path": "small.docx"}))
            out["elapsed"] = round(_time.monotonic() - start, 3)
            out["err"] = result.is_error
            out["head"] = result.content[0].text[:300] if result.content else ""

        th = _threading.Thread(target=run_small)
        try:
            th.start()
            assert entered.wait(timeout=10), "small call never reached the queue wait"
            th.join(timeout=30)
            assert not th.is_alive(), out
            small = {"err": out.get("err"), "head": out.get("head"), "elapsed": out.get("elapsed")}
            assert small.get("err") is True, out
            assert "JUBARTE_MCP_WORKERS" in str(small.get("head")), out
            assert "no worker became free" in str(small.get("head")), out
            assert 1.0 <= float(small.get("elapsed", 0)) <= 20, out
        finally:
            if held["proc"] is not None:
                with _server._WORKER_LOCK:
                    _server._POOL_IDLE.append((held["proc"], held["conn"]))
                    held["proc"], held["conn"] = None, None
                    _server._POOL_COND.notify_all()
            th.join(timeout=30)
            monkeypatch.setattr(_server._POOL_COND, "wait", real_wait)
        try:
            with _within():
                (recovery,) = call(tmp_path, ("docx_text", {"path": "small.docx"}))
            assert not recovery.is_error, recovery.content[0].text[:200]
        finally:
            with _server._WORKER_LOCK:
                _server._stop_all_locked()


def test_r9_pool_busy_grammar_single_worker(monkeypatch: pytest.MonkeyPatch) -> None:
    """Nit 11: the busy-pool message is grammatical with one worker."""
    import jubarte.mcp_server as _server

    monkeypatch.setenv("JUBARTE_MCP_WORKERS", "1")
    text = _server._pool_busy_message("docx_text s.docx", 2)
    assert "JUBARTE_MCP_WORKERS=1" in text, text
    assert "1 workers" not in text, text
    assert "1 worker was busy" in text, text
    monkeypatch.setenv("JUBARTE_MCP_WORKERS", "3")
    text3 = _server._pool_busy_message("docx_text s.docx", 2)
    assert "3 workers were busy" in text3, text3


@pytest.mark.integration
def test_r9_partial_frame_reports_crash(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    """Nit 5: a worker that dies mid-frame reports a crash with its exit code."""
    import multiprocessing as _mp
    import time as _time

    import jubarte.mcp_server as _server

    monkeypatch.setenv("JUBARTE_MCP_DEADLINE_S", "20")
    monkeypatch.setenv("JUBARTE_MCP_WORKERS", "1")
    (tmp_path / "s.docx").write_bytes(make_document("hello"))

    ctx = _mp.get_context("spawn")

    def fake_spawn() -> Any:
        parent, child = ctx.Pipe(duplex=True)
        proc = ctx.Process(target=_r9_partial_frame_child, args=(child,), daemon=True)
        proc.start()
        child.close()
        _server._POOL_TOTAL += 1
        _server._POOL_ALL.add(proc)
        return proc, parent

    with _within():
        with _server._WORKER_LOCK:
            _server._stop_all_locked()
        monkeypatch.setattr(_server, "_spawn_worker_locked", fake_spawn)
        (result,) = call(tmp_path, ("docx_text", {"path": "s.docx"}))
        text = result.content[0].text[:300] if result.content else ""
        _time.sleep(0.5)
        with _server._WORKER_LOCK:
            total = _server._POOL_TOTAL
            _server._stop_all_locked()
    assert result.is_error, text
    assert "crashed" in text, text
    assert "3" in text, text
    assert total == 0, total


def test_r9_sigterm_flag_only_on_success(tmp_path: Path) -> None:
    """Nit 6 (flag half): a failed install (non-main thread) marks nothing installed."""
    import threading as _threading

    import jubarte.mcp_server as _server

    old_flag = _server._SIGTERM_INSTALLED
    _server._SIGTERM_INSTALLED = False
    try:
        outcome: dict[str, Any] = {}

        def from_other_thread() -> None:
            _server._install_sigterm_handler()
            outcome["flag"] = _server._SIGTERM_INSTALLED

        th = _threading.Thread(target=from_other_thread)
        th.start()
        th.join(timeout=10)
        assert not th.is_alive()
        # signal.signal raises ValueError off the main thread, so the
        # install cannot have succeeded and the flag must stay clear.
        assert outcome.get("flag") is False, outcome
    finally:
        _server._SIGTERM_INSTALLED = old_flag


def test_r9_main_installs_sigterm_handler(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    """Nit 6 (positive half): main() installs the SIGTERM handler."""
    import signal as _signal

    import jubarte.mcp_server as _server

    old_flag = bool(getattr(_server, "_SIGTERM_INSTALLED", False))
    previous = _signal.getsignal(_signal.SIGTERM)
    setattr(_server, "_SIGTERM_INSTALLED", False)
    try:
        _signal.signal(_signal.SIGTERM, _signal.SIG_DFL)
        seen: dict[str, Any] = {}

        class _FakeMCP:
            def run(self, transport: str = "stdio") -> None:
                seen["transport"] = transport

        monkeypatch.setattr(_server, "build_server", lambda root: _FakeMCP())
        rc = _server.main(["--root", str(tmp_path)])
        assert rc == 0, rc
        assert seen.get("transport") == "stdio", seen
        assert bool(getattr(_server, "_SIGTERM_INSTALLED", False)) is True
        assert _signal.getsignal(_signal.SIGTERM) is not _signal.SIG_DFL
    finally:
        setattr(_server, "_SIGTERM_INSTALLED", old_flag)
        with contextlib.suppress(Exception):
            _signal.signal(_signal.SIGTERM, previous)


@pytest.mark.integration
def test_r9_real_kill_unblocks_read(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    """Nit 7: the reply-read kill path unblocks a real blocked recv_bytes.

    A child sends a partial frame (header + a fragment) and then stalls
    forever; the parent blocks in a real recv_bytes. The pool drop (close
    then terminate, exactly as the deadline timer does) must unblock the
    read promptly with an OSError/EOFError — no hang, no fake pipe.
    """
    import multiprocessing as _mp
    import threading as _threading
    import time as _time

    import jubarte.mcp_server as _server

    (tmp_path / "s.docx").write_bytes(make_document("hello"))

    ctx = _mp.get_context("spawn")
    with _within():
        with _server._WORKER_LOCK:
            _server._stop_all_locked()
        parent, child = ctx.Pipe(duplex=True)
        proc = ctx.Process(target=_r9_stall_child, args=(child,), daemon=True)
        proc.start()
        child.close()
        with _server._WORKER_LOCK:
            _server._POOL_TOTAL += 1
            _server._POOL_ALL.add(proc)
        try:
            parent.send((1, "read_view", (b"{}", "s.docx", True, True), {}))
            out: dict[str, Any] = {}

            def blocked_read() -> None:
                start = _time.monotonic()
                try:
                    parent.recv_bytes(maxlength=2 * 1024 * 1024)
                    out["exc"] = None
                except Exception as exc:
                    out["exc"] = exc
                out["elapsed"] = round(_time.monotonic() - start, 3)

            th = _threading.Thread(target=blocked_read)
            th.start()
            _time.sleep(0.5)
            assert th.is_alive(), "reader returned before the kill; stall harder"
            start = _time.monotonic()
            with _server._WORKER_LOCK:
                _server._drop_worker_locked(proc, parent)
            th.join(timeout=10)
            kill_elapsed = round(_time.monotonic() - start, 3)
            assert not th.is_alive(), out
            assert isinstance(out.get("exc"), (EOFError, OSError)), out
            assert float(out.get("elapsed", 1e9)) < 5.0, out
            assert kill_elapsed < 5.0, kill_elapsed
        finally:
            with contextlib.suppress(Exception):
                proc.terminate()
            with _server._WORKER_LOCK:
                _server._stop_all_locked()


@pytest.mark.integration
def test_r9_fd_growth_bounded_over_deadline_kills(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    """Nit 10: deadline kills leak no more fds than ordinary calls do.

    The round-8 review found 10 -> 14 parent fds over 50 kills in a
    standalone probe (tool-layer noise, not the lifeline). The pytest
    harness itself accumulates fds per call (50 fast calls grow 6 -> 23
    here), so an absolute ceiling would be flaky. This test is
    differential: 50 deadline kills must not grow the parent's fds more
    than 30 ordinary successful calls do. A pipe leaked per kill (+50)
    fails decisively; harness noise cancels out.
    """
    import gc as _gc
    import os as _os
    import time as _time
    from xml.sax.saxutils import escape as _escape

    import jubarte.mcp_server as _server

    (tmp_path / "small.docx").write_bytes(make_document("hello"))
    t = _escape("word " * (400 * 1024 // 5))
    (tmp_path / "slow.docx").write_bytes(package(f"<w:p><w:r><w:t>{t}</w:t></w:r></w:p>"))

    def _fds() -> int:
        return len(_os.listdir("/dev/fd"))

    def _settled_fds() -> int:
        # Reap other tests' garbage first: dead workers and their pipes are
        # collected late, so sample only after a collection + a beat.
        _gc.collect()
        _time.sleep(0.5)
        return _fds()

    with _within():
        monkeypatch.setenv("JUBARTE_MCP_WORKERS", "1")
        with _server._WORKER_LOCK:
            _server._stop_all_locked()
        monkeypatch.setenv("JUBARTE_MCP_DEADLINE_S", "30")
        (warmed,) = call(tmp_path, ("docx_text", {"path": "small.docx"}))
        assert not warmed.is_error, warmed.content[0].text[:200]
        for _ in range(10):
            (result,) = call(tmp_path, ("docx_text", {"path": "small.docx"}))
            assert not result.is_error, result.content[0].text[:200]
        fast_base = _settled_fds()
        for _ in range(30):
            (result,) = call(tmp_path, ("docx_text", {"path": "small.docx"}))
            assert not result.is_error, result.content[0].text[:200]
        kill_base = _settled_fds()
        monkeypatch.setenv("JUBARTE_MCP_DEADLINE_S", "0.5")
        kinds = {"deadline": 0, "other": 0}
        for _ in range(50):
            (result,) = call(tmp_path, ("docx_text", {"path": "slow.docx"}))
            head = result.content[0].text if result.content else ""
            if "took longer than" in head or "no worker became free" in head:
                kinds["deadline"] += 1
            else:
                kinds["other"] += 1
        with _server._WORKER_LOCK:
            total = _server._POOL_TOTAL
            idle = len(_server._POOL_IDLE)
            all_tracked = len(_server._POOL_ALL)
        kill_end = _settled_fds()
        with _server._WORKER_LOCK:
            _server._stop_all_locked()
    assert kinds["deadline"] == 50, kinds
    assert total == 0 and all_tracked == 0 and idle == 0, (total, all_tracked, idle)
    fast_growth = kill_base - fast_base
    kill_growth = kill_end - kill_base
    assert kill_growth <= max(fast_growth, 0) + 8, (
        f"deadline kills leak fds: 30 fast calls {fast_base} -> {kill_base} "
        f"(+{fast_growth}), 50 kills {kill_base} -> {kill_end} (+{kill_growth})"
    )


@pytest.mark.integration
def test_r10_spawn_failure_keeps_pool_consistent(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    """Round 9 attack 1 as a test: a spawn failure leaves no pool state behind.

    The first spawn raises (OSError/exhaustion); the call must answer a pool
    error, hold no ownership, count no worker — and the next call must spawn
    fine and succeed promptly.
    """
    import time as _time

    import jubarte.mcp_server as _server

    monkeypatch.setenv("JUBARTE_MCP_WORKERS", "1")
    monkeypatch.setenv("JUBARTE_MCP_DEADLINE_S", "15")
    (tmp_path / "s.docx").write_bytes(make_document("hello"))
    with _within():
        monkeypatch.setattr(_server, "_warm_pool_in_background", lambda: None)
        with _server._WORKER_LOCK:
            _server._stop_all_locked()
        real_spawn = _server._spawn_worker_locked
        calls = {"n": 0}

        def flaky_spawn() -> Any:
            calls["n"] += 1
            if calls["n"] == 1:
                raise RuntimeError("spawn-boom")
            return real_spawn()

        monkeypatch.setattr(_server, "_spawn_worker_locked", flaky_spawn)
        try:
            (bad,) = call(tmp_path, ("docx_text", {"path": "s.docx"}))
            assert bad.is_error, "a spawn failure must answer an error, not hang"
            head = bad.content[0].text if bad.content else ""
            assert "spawn-boom" in head or "engine worker failed" in head, head[:300]
            with _server._WORKER_LOCK:
                assert _server._POOL_TOTAL == 0, _server._POOL_TOTAL
                assert len(_server._POOL_IDLE) == 0, len(_server._POOL_IDLE)
                assert not _server._WORKER_OWNER, dict(_server._WORKER_OWNER)
            start = _time.monotonic()
            (good,) = call(tmp_path, ("docx_text", {"path": "s.docx"}))
            elapsed = _time.monotonic() - start
            assert not good.is_error, good.content[0].text[:200]
            assert "hello" in good.content[0].text, good.content[0].text[:200]
            assert elapsed < 10, f"recovery call stalled: {elapsed:.2f}s"
            with _server._WORKER_LOCK:
                assert _server._POOL_TOTAL == 1, _server._POOL_TOTAL
                assert len(_server._POOL_IDLE) == 1, len(_server._POOL_IDLE)
        finally:
            with _server._WORKER_LOCK:
                _server._stop_all_locked()


@pytest.mark.integration
def test_r10_wait_failure_keeps_pool_consistent(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    """Round 9 attack 2 as a test: a wait() failure leaves no pool state behind.

    The waiter raises inside the queue wait; the pool must stay consistent
    (no ownership held, worker counts right) and the next call must succeed
    promptly once the held worker returns.
    """
    import threading as _threading

    import jubarte.mcp_server as _server

    monkeypatch.setenv("JUBARTE_MCP_WORKERS", "1")
    monkeypatch.setenv("JUBARTE_MCP_DEADLINE_S", "15")
    (tmp_path / "s.docx").write_bytes(make_document("hello"))
    with _within():
        with _server._WORKER_LOCK:
            _server._stop_all_locked()
        (warmed,) = call(tmp_path, ("docx_text", {"path": "s.docx"}))
        assert not warmed.is_error, warmed.content[0].text[:200]
        with _server._WORKER_LOCK:
            proc, conn = _server._POOL_IDLE.pop()
        held = {"proc": proc, "conn": conn}
        try:
            real_wait = _server._POOL_COND.wait
            fired = {"n": 0}

            def bad_wait(timeout: float | None = None) -> bool:
                if fired["n"] == 0:
                    fired["n"] += 1
                    raise RuntimeError("wait-boom")
                return real_wait(timeout=timeout)

            monkeypatch.setattr(_server._POOL_COND, "wait", bad_wait)
            out: dict[str, Any] = {}

            def waiter() -> None:
                try:
                    (result,) = call(tmp_path, ("docx_text", {"path": "s.docx"}))
                    out["err"] = result.is_error
                    out["head"] = result.content[0].text[:200] if result.content else ""
                except Exception as exc:
                    out["exc"] = f"{type(exc).__name__}: {exc}"

            th = _threading.Thread(target=waiter)
            th.start()
            th.join(timeout=30)
            assert not th.is_alive(), out
            assert fired["n"] == 1, fired
            with _server._WORKER_LOCK:
                assert _server._POOL_TOTAL == 1, _server._POOL_TOTAL
                assert len(_server._POOL_IDLE) == 0, len(_server._POOL_IDLE)
                assert not _server._WORKER_OWNER, dict(_server._WORKER_OWNER)
                queue = getattr(_server, "_POOL_WAITERS", None)
                if queue is not None:
                    assert len(queue) == 0, f"abandoned ticket stalls the queue: {len(queue)}"
            monkeypatch.setattr(_server._POOL_COND, "wait", real_wait)
            with _server._WORKER_LOCK:
                _server._POOL_IDLE.append((held["proc"], held["conn"]))
                held["proc"], held["conn"] = None, None
                _server._POOL_COND.notify_all()
            (good,) = call(tmp_path, ("docx_text", {"path": "s.docx"}))
            assert not good.is_error, good.content[0].text[:200]
            with _server._WORKER_LOCK:
                assert _server._POOL_TOTAL == 1, _server._POOL_TOTAL
                assert len(_server._POOL_IDLE) == 1, len(_server._POOL_IDLE)
        finally:
            if held["proc"] is not None:
                with _server._WORKER_LOCK:
                    _server._POOL_IDLE.append((held["proc"], held["conn"]))
            with _server._WORKER_LOCK:
                _server._stop_all_locked()
