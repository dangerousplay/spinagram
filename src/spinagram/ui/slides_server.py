"""``spinagram deck serve``: renders a slide deck natively, serves each slide as SVG and pushes ``slide`` events (SSE).

A change under the deck folder re-renders the deck in a worker thread; only slides whose SVG changed (or whose error
changed) produce an event. A compile error never blanks the preview: the affected slide (or every slide, when the failing
file cannot be tied to one) reports ``error`` while the last good SVG stays available to the client.
"""
from __future__ import annotations

import asyncio
import contextlib
import hashlib
import re
import socket
import sys
import threading
import webbrowser
from pathlib import Path
from typing import Any

from starlette.applications import Starlette
from starlette.concurrency import run_in_threadpool
from starlette.middleware import Middleware
from starlette.middleware.trustedhost import TrustedHostMiddleware
from starlette.requests import Request
from starlette.responses import HTMLResponse, JSONResponse, Response, StreamingResponse
from starlette.routing import Mount, Route
from starlette.staticfiles import StaticFiles

from .. import slides
from .events import EventBus
from .server import HOSTS, NO_STORE, PLACEHOLDER, STATIC, _err, _guard

WATCHED = {".tsx", ".ts", ".jsx", ".js", ".css", ".json", ".csv"}


class DeckState:
    """The last render of a deck folder: per slide an SVG, a version counter and an error, plus deck-level findings."""

    def __init__(self, folder: Path):
        self.folder = folder
        self.slides: dict[str, dict[str, Any]] = {}
        self.order: list[str] = []
        self.findings: list[dict] = []
        self.title = ""
        self.deck_error: str | None = None
        self.mode = "light"

    def refresh(self) -> list[dict]:
        """Re-render; returns the ``slide`` events for slides that changed."""
        events: list[dict] = []
        try:
            ir = slides.build_ir(self.folder, tokens=slides.MODES[self.mode], mode=self.mode)
        except slides.SlidesError as exc:
            return self._fail(str(exc))
        self.deck_error = None
        self.title = ir.get("title", "")
        self.findings = ir["findings"]
        rendered = {s["id"]: s for s in ir["slides"]}
        order = [s["id"] for s in ir["slides"]]
        by_slide: dict[str, list[str]] = {}
        for f in self.findings:
            if f["severity"] == "error":
                by_slide.setdefault(f["slide"], []).append(f"{f['rule']}: {f['message']}")
        try:
            declared = [s["id"] for s in slides.deck_config(self.folder)["slides"]]
        except slides.SlidesError:
            declared = order
        self.order = declared
        for sid in declared:
            svg = slides.render_svg(ir, sid) if sid in rendered else None
            err = "\n".join(by_slide[sid]) if sid in by_slide else None
            events += self._set(sid, svg, err)
        return events

    def _set(self, sid: str, svg: str | None, err: str | None) -> list[dict]:
        cur = self.slides.get(sid)
        digest = hashlib.sha1((svg or "").encode()).hexdigest()
        if cur and cur["digest"] == digest and cur["error"] == err:
            return []
        version = (cur["version"] + 1) if cur else 1
        keep = svg if svg is not None else (cur["svg"] if cur else None)
        self.slides[sid] = {"svg": keep, "digest": digest if svg is not None else (cur["digest"] if cur else ""), "error": err, "version": version}
        return [self.event(sid)]

    def _fail(self, message: str) -> list[dict]:
        """A compile or deck error: tie it to a slide when the file name says which, else to every slide."""
        self.deck_error = message
        m = re.match(r"(?:.*/)?slides/(?:\d+-)?([^/:.]+)\.[jt]sx?:", message)
        targets = [s for s in self.order if m and s == m.group(1)] or list(self.order)
        events: list[dict] = []
        for sid in targets:
            events += self._set(sid, None, message)
        if not self.order:
            events.append({"type": "deck-error", "message": message})
        return events

    def event(self, sid: str) -> dict:
        s = self.slides[sid]
        return {"type": "slide", "id": sid, "version": s["version"], "error": s["error"]}

    def summary(self) -> dict:
        return {"title": self.title, "error": self.deck_error,
                "mode": self.mode, "slides": [self.event(s) | {"type": "slide"} for s in self.order if s in self.slides],
                "findings": self.findings}


def create_slides_app(folder: str | Path, watch: bool = True) -> Starlette:
    root = Path(folder).resolve()
    state = DeckState(root)
    bus = EventBus()
    lock = asyncio.Lock()

    async def refresh() -> None:
        async with lock:
            for ev in await run_in_threadpool(state.refresh):
                bus.publish(ev)

    async def deck(_: Request) -> Response:
        return JSONResponse(state.summary(), headers=NO_STORE)

    async def slide_svg(req: Request) -> Response:
        s = state.slides.get(req.path_params["sid"])
        if s is None or s["svg"] is None:
            return _err(404 if s is None else 422, (s or {}).get("error") or "no such slide")
        return Response(s["svg"], media_type="image/svg+xml", headers=NO_STORE)

    async def set_mode(req: Request) -> Response:
        blocked = _guard(req)
        if blocked:
            return blocked
        mode = (await req.json()).get("mode")
        if mode not in slides.MODES:
            return _err(400, f"mode must be one of {', '.join(slides.MODES)}")
        if mode != state.mode:
            state.mode = mode
            for cur in state.slides.values():
                cur["digest"] = ""  # every slide changes: new versions, new events
            await refresh()
        return JSONResponse({"mode": state.mode}, headers=NO_STORE)

    async def bundle(_: Request) -> Response:
        """What the browser needs to run the deck itself (Slides page, browser engine mode)."""
        try:
            return JSONResponse(await run_in_threadpool(slides.browser_bundle, root, slides.MODES[state.mode]), headers=NO_STORE)
        except slides.SlidesError as exc:
            return _err(422, str(exc))

    async def runtime(_: Request) -> Response:
        return Response(slides.runtime_js(), media_type="text/javascript", headers=NO_STORE)

    async def tailwind(_: Request) -> Response:
        return Response(slides.tailwind_js(), media_type="text/javascript", headers=NO_STORE)

    async def font(req: Request) -> Response:
        fonts = slides.default_fonts()
        i = int(req.path_params["n"])
        if not 0 <= i < len(fonts):
            return _err(404, "no such font")
        return Response(fonts[i], media_type="font/ttf")

    async def events(_: Request) -> Response:
        return StreamingResponse(bus.stream(), media_type="text/event-stream",
                                 headers={"Cache-Control": "no-cache", "X-Accel-Buffering": "no"})

    async def placeholder(_: Request) -> Response:
        return HTMLResponse(PLACEHOLDER)

    routes = [Route("/api/deck", deck), Route("/api/slides/{sid}.svg", slide_svg), Route("/api/events", events),
              Route("/api/deck/bundle", bundle), Route("/api/deck/mode", set_mode, methods=["PUT"]), Route("/api/deck/runtime.js", runtime), Route("/api/deck/tailwind.js", tailwind), Route("/api/deck/fonts/{n:int}", font)]
    routes.append(Mount("/", StaticFiles(directory=STATIC, html=True)) if (STATIC / "index.html").is_file() else Route("/", placeholder))

    async def watcher(stop: asyncio.Event) -> None:
        from watchfiles import awatch
        async for changes in awatch(str(root), stop_event=stop, debounce=150, step=50,
                                    watch_filter=lambda _c, p: Path(p).suffix in WATCHED and "build" not in Path(p).relative_to(root).parts[:1]):
            if changes:
                await refresh()

    @contextlib.asynccontextmanager
    async def lifespan(_app):
        bus.bind(asyncio.get_running_loop())
        await refresh()
        stop = asyncio.Event()
        task = asyncio.create_task(watcher(stop)) if watch else None
        try:
            yield
        finally:
            stop.set()
            if task:
                task.cancel()
                with contextlib.suppress(asyncio.CancelledError, Exception):
                    await task

    app = Starlette(routes=routes, lifespan=lifespan, middleware=[Middleware(TrustedHostMiddleware, allowed_hosts=HOSTS)])
    app.state.deck = state
    return app


def run(folder: str, *, port: int = 8765, open_browser: bool = True) -> int:
    import uvicorn

    sock = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    sock.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    try:
        sock.bind(("127.0.0.1", port))
    except OSError as exc:
        print(f"spinagram: port {port} unavailable ({exc.strerror}); try --port 0", file=sys.stderr)
        return 2
    url = f"http://127.0.0.1:{sock.getsockname()[1]}/"
    print(f"spinagram deck serve: {folder}\n  {url}  (Ctrl+C to stop)", flush=True)
    if open_browser:
        threading.Timer(0.6, webbrowser.open, args=(url,)).start()
    uvicorn.Server(uvicorn.Config(create_slides_app(folder), log_level="warning")).run(sockets=[sock])
    return 0
