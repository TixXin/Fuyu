import assert from "node:assert/strict";
import test from "node:test";
import {
  createIslandDropGateway,
  extractHtmlDropPayload,
  hasDroppableHtmlPayload,
  resolveDroppedFilesDispatch,
  shouldAcceptIslandFileDrop,
  shouldPreviewShelfOnEnter,
} from "../../../src/desktop/ui/features/plugin-kernel/islandDropGateway.ts";

function fakeShelf(overrides = {}) {
  const calls = {
    openShelf: 0,
    restoreShelf: 0,
    dropping: [],
    added: [],
  };
  const target = {
    enabled: true,
    expandOnDrop: true,
    isShelfOpen: () => false,
    isDraggingOut: () => false,
    setDropping: (value) => calls.dropping.push(value),
    openShelf: () => {
      calls.openShelf += 1;
    },
    restoreShelf: () => {
      calls.restoreShelf += 1;
    },
    addPaths: (paths) => {
      calls.added.push([...paths]);
    },
    ...overrides,
  };
  return { target, calls };
}

function fakeTransfer({ types = [], data = {}, files = [] } = {}) {
  return {
    types,
    files,
    getData: (format) => data[format] ?? "",
  };
}

test("disabling file-shelf keeps island drops active for plugin fileHandlers and never touches shelf", () => {
  const gateway = createIslandDropGateway();
  const shelf = fakeShelf({ enabled: false });
  const acceptedLog = [];
  const dropRequests = [];

  gateway.onAcceptanceChange((accepted) => acceptedLog.push(accepted));
  gateway.registerShelf(shelf.target);
  gateway.setHasPluginFileHandlers(true);
  gateway.onFileDrop((request) => dropRequests.push(request));

  assert.equal(gateway.isAccepted(), true);
  assert.equal(acceptedLog.at(-1), true);

  gateway.handleNativeEvent({ type: "enter", paths: ["/tmp/photo.png"] });
  gateway.handleNativeEvent({ type: "drop", paths: ["/tmp/photo.png"] });

  assert.equal(shelf.calls.openShelf, 0);
  assert.deepEqual(shelf.calls.added, []);
  assert.equal(dropRequests.length, 1);
  assert.deepEqual(dropRequests[0].paths, ["/tmp/photo.png"]);
  assert.equal(dropRequests[0].saveToShelf, null);
});

test("when both file-shelf and plugin handlers are active, dropping defers shelf insertion to user choice", () => {
  const gateway = createIslandDropGateway();
  const shelf = fakeShelf({ enabled: true, expandOnDrop: true });
  const dropRequests = [];

  gateway.registerShelf(shelf.target);
  gateway.setHasPluginFileHandlers(true);
  gateway.onFileDrop((request) => dropRequests.push(request));

  gateway.handleNativeEvent({ type: "enter", paths: ["/tmp/report.pdf"] });
  assert.equal(shelf.calls.openShelf, 0);
  assert.deepEqual(shelf.calls.dropping, []);

  gateway.handleNativeEvent({ type: "drop", paths: ["/tmp/report.pdf"] });
  assert.equal(shelf.calls.openShelf, 0);
  assert.deepEqual(shelf.calls.added, []);
  assert.equal(dropRequests.length, 1);
  assert.equal(typeof dropRequests[0].saveToShelf, "function");

  dropRequests[0].saveToShelf();
  assert.equal(shelf.calls.openShelf, 1);
  assert.deepEqual(shelf.calls.added, [["/tmp/report.pdf"]]);
});

test("when only file-shelf is enabled without plugin handlers, enter previews shelf and drop saves smoothly", () => {
  const gateway = createIslandDropGateway();
  const shelf = fakeShelf({ enabled: true, expandOnDrop: true });

  gateway.registerShelf(shelf.target);
  gateway.setHasPluginFileHandlers(false);

  gateway.handleNativeEvent({ type: "enter", paths: ["/tmp/a.txt"] });
  assert.equal(shelf.calls.openShelf, 1);
  assert.deepEqual(shelf.calls.dropping, [true]);

  gateway.handleNativeEvent({ type: "leave" });
  assert.equal(shelf.calls.restoreShelf, 1);
  assert.deepEqual(shelf.calls.dropping, [true, false]);

  gateway.handleNativeEvent({ type: "drop", paths: ["/tmp/a.txt"] });
  assert.deepEqual(shelf.calls.added, [["/tmp/a.txt"]]);
});

test("a file-shelf that registers again while the island opens still ends its drop preview", () => {
  for (const type of ["drop", "leave"]) {
    const gateway = createIslandDropGateway();
    const shelf = fakeShelf();
    const unregister = gateway.registerShelf(shelf.target);

    gateway.handleNativeEvent({ type: "enter", paths: ["/tmp/a.txt"] });
    unregister();
    gateway.registerShelf({ ...shelf.target, isShelfOpen: () => true });
    gateway.handleNativeEvent({ type, paths: ["/tmp/a.txt"] });

    assert.deepEqual(shelf.calls.dropping, [true, false], type);
    assert.equal(shelf.calls.restoreShelf, type === "leave" ? 1 : 0, type);
    assert.deepEqual(shelf.calls.added, type === "drop" ? [["/tmp/a.txt"]] : [], type);
  }
});

test("turning file-shelf off during a drag ends its drop preview at once", () => {
  const gateway = createIslandDropGateway();
  const shelf = fakeShelf();
  const unregister = gateway.registerShelf(shelf.target);

  gateway.handleNativeEvent({ type: "enter", paths: ["/tmp/a.txt"] });
  unregister();
  gateway.registerShelf({ ...shelf.target, enabled: false });
  assert.deepEqual(shelf.calls.dropping, [true, false]);

  gateway.handleNativeEvent({ type: "leave" });
  assert.deepEqual(shelf.calls.dropping, [true, false]);
  assert.equal(shelf.calls.restoreShelf, 0);
});

test("native drops are ignored while dragging out from file-shelf", () => {
  const gateway = createIslandDropGateway();
  const shelf = fakeShelf({ isDraggingOut: () => true });
  const received = [];

  gateway.registerShelf(shelf.target);
  gateway.setHasPluginFileHandlers(true);
  gateway.onFileDrop((request) => received.push(request));

  gateway.handleNativeEvent({ type: "drop", paths: ["/tmp/self.png"] });
  assert.deepEqual(received, []);
  assert.deepEqual(shelf.calls.added, []);
});

test("pure decision helpers cover shelf/plugin acceptance and dispatch combinations", () => {
  assert.equal(
    shouldAcceptIslandFileDrop({ shelfEnabled: false, shelfExpandOnDrop: false, shelfOpen: false, hasPluginHandlers: true }),
    true,
  );
  assert.equal(
    shouldAcceptIslandFileDrop({ shelfEnabled: false, shelfExpandOnDrop: false, shelfOpen: false, hasPluginHandlers: false }),
    false,
  );
  assert.equal(
    shouldPreviewShelfOnEnter({ shelfEnabled: true, shelfExpandOnDrop: true, shelfOpen: false, hasPluginHandlers: true }),
    false,
  );
  assert.equal(
    shouldPreviewShelfOnEnter({ shelfEnabled: true, shelfExpandOnDrop: true, shelfOpen: true, hasPluginHandlers: true }),
    true,
  );
  assert.equal(
    resolveDroppedFilesDispatch({ paths: ["/a"], shelfEnabled: false, shelfExpandOnDrop: false, shelfOpen: false, hasMatchingPluginHandlers: true }),
    "plugins-only",
  );
  assert.equal(
    resolveDroppedFilesDispatch({ paths: ["/a"], shelfEnabled: true, shelfExpandOnDrop: true, shelfOpen: false, hasMatchingPluginHandlers: true }),
    "choice",
  );
  assert.equal(
    resolveDroppedFilesDispatch({ paths: ["/a"], shelfEnabled: true, shelfExpandOnDrop: true, shelfOpen: false, hasMatchingPluginHandlers: false }),
    "shelf-only",
  );
});

test("HTML5 drop parser recognizes plain text, http URLs, and web images while ignoring native local files and internal drags", () => {
  assert.deepEqual(
    extractHtmlDropPayload(fakeTransfer({ types: ["text/plain"], data: { "text/plain": "  hello world  " } })),
    { kind: "text", text: "hello world" },
  );

  assert.deepEqual(
    extractHtmlDropPayload(
      fakeTransfer({
        types: ["text/uri-list", "text/plain"],
        data: {
          "text/uri-list": "# comment\nhttps://fuyu.tix.xin/docs\n",
          "text/plain": "Fuyu Docs",
        },
      }),
    ),
    { kind: "url", url: "https://fuyu.tix.xin/docs", title: "Fuyu Docs" },
  );

  assert.deepEqual(
    extractHtmlDropPayload(fakeTransfer({ types: ["text/plain"], data: { "text/plain": "https://example.com/path" } })),
    { kind: "url", url: "https://example.com/path" },
  );

  assert.deepEqual(
    extractHtmlDropPayload(
      fakeTransfer({
        types: ["text/html"],
        data: { "text/html": '<img src="https://cdn.example.com/banner.webp" alt="banner">' },
      }),
    ),
    { kind: "image", url: "https://cdn.example.com/banner.webp", name: "banner.webp", mime: "image/*" },
  );

  assert.deepEqual(
    extractHtmlDropPayload(
      fakeTransfer({
        types: ["Files", "text/html"],
        data: { "text/html": '<img src="https://cdn.example.com/pic.png">' },
        files: [{ name: "pic.png", type: "image/png" }],
      }),
    ),
    { kind: "image", url: "https://cdn.example.com/pic.png", name: "pic.png", mime: "image/png" },
  );

  const nativeFilesTransfer = fakeTransfer({ types: ["Files"], files: [{ name: "local.png", type: "image/png" }] });
  assert.equal(hasDroppableHtmlPayload(nativeFilesTransfer), false);
  assert.equal(extractHtmlDropPayload(nativeFilesTransfer), null);

  const gateway = createIslandDropGateway();
  const seen = [];
  gateway.onContentDrop((payload) => seen.push(payload));
  assert.equal(gateway.handleHtmlDrop(fakeTransfer({ types: ["text/plain"], data: { "text/plain": "skip" } }), true), null);
  assert.equal(seen.length, 0);

  const delivered = gateway.handleHtmlDrop(fakeTransfer({ types: ["text/plain"], data: { "text/plain": "translate me" } }), false);
  assert.deepEqual(delivered, { kind: "text", text: "translate me" });
  assert.deepEqual(seen, [{ kind: "text", text: "translate me" }]);
});
