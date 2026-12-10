import test from "node:test";
import assert from "node:assert/strict";
import {
  canPackZip,
  convertibleFormatsFor,
  formatLabel,
  imageExtensionOf,
} from "../../../src/desktop/ui/features/file-shelf/convert.ts";

test("imageExtensionOf extracts lowercase extensions and ignores dotfiles or extensionless names", () => {
  assert.equal(imageExtensionOf("photo.PNG"), "png");
  assert.equal(imageExtensionOf("a.b.jpeg"), "jpeg");
  assert.equal(imageExtensionOf(".png"), null);
  assert.equal(imageExtensionOf("README"), null);
  assert.equal(imageExtensionOf("trailing."), null);
});

test("convertibleFormatsFor omits current format and excludes folders or non-raster files", () => {
  assert.deepEqual(convertibleFormatsFor("hero.png", false), ["jpg", "webp"]);
  assert.deepEqual(convertibleFormatsFor("shot.JPG", false), ["png", "webp"]);
  assert.deepEqual(convertibleFormatsFor("shot.jpeg", false), ["png", "webp"]);
  assert.deepEqual(convertibleFormatsFor("banner.webp", false), ["png", "jpg"]);
  assert.deepEqual(convertibleFormatsFor("demo.gif", false), ["png", "jpg", "webp"]);
  assert.deepEqual(convertibleFormatsFor("legacy.BMP", false), ["png", "jpg", "webp"]);
  assert.deepEqual(convertibleFormatsFor("logo.svg", false), []);
  assert.deepEqual(convertibleFormatsFor("report.pdf", false), []);
  assert.deepEqual(convertibleFormatsFor("photos.png", true), []);
});

test("formatLabel formats user-facing names cleanly", () => {
  assert.equal(formatLabel("png"), "PNG");
  assert.equal(formatLabel("jpg"), "JPG");
  assert.equal(formatLabel("webp"), "WebP");
});

test("canPackZip requires at least one available item", () => {
  assert.equal(canPackZip([]), false);
  assert.equal(canPackZip([{ missing: true, unreachable: false }, { missing: false, unreachable: true }]), false);
  assert.equal(canPackZip([{ missing: true, unreachable: false }, { missing: false, unreachable: false }]), true);
});
