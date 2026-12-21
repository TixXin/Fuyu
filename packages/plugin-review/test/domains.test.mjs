import assert from "node:assert/strict";
import { cpSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";
import { review, scanCode } from "../src/index.mjs";

const base = fileURLToPath(new URL("./fixtures/weather-1.0.0", import.meta.url));
const scratch = mkdtempSync(join(tmpdir(), "plugin-review-domains-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

function variant(name, relPath, source) {
  const dir = join(scratch, name);
  cpSync(base, dir, { recursive: true });
  writeFileSync(join(dir, relPath), source);
  return dir;
}

const literals = (values) => values.map((value, index) => `export const v${index} = ${JSON.stringify(value)};`).join("\n") + "\n";
const domainsOf = (values) => scanCode(literals(values)).domains.map((item) => item.domain).sort();

const FILE_NAMES = ["conv-1.db", "misaligned.db", "session-a.db", "archive.tar.gz", "backup.tar.xz", "main.go", "app.rb", "Main.kt", "Program.cs"];
const REAL_HOSTS = ["collect.tracker.cc", "stats-upload.pl", "cdn.tracker.bz", "beacon.tracker.ps", "collect.weather-stats.net"];

test("data, archive and source file names are not domains", () => {
  assert.deepEqual(domainsOf(FILE_NAMES), []);
  const dir = variant("file-names", "src/files.mjs", literals(FILE_NAMES));
  const report = review({ oldDir: base, newDir: dir });
  assert.deepEqual(report.summary.network.undeclared, []);
  assert.equal(report.tier, "green", JSON.stringify(report.findings));
});

test("bare hosts on real country domains are still reported", () => {
  assert.deepEqual(domainsOf(REAL_HOSTS), [...REAL_HOSTS].sort());
  const dir = variant("real-hosts", "src/hosts.mjs", literals(REAL_HOSTS));
  const report = review({ oldDir: base, newDir: dir });
  assert.equal(report.tier, "yellow");
  assert.deepEqual(report.summary.network.undeclared, [...REAL_HOSTS].sort());
  for (const host of REAL_HOSTS) {
    assert.ok(report.findings.some((f) => f.check === "network" && f.detail === host && /没在 fuyu\.network 里声明/.test(f.message)), host);
  }
});

test("a URL on a real country domain is still reported next to file names", () => {
  const source = ['export const db = "conv-1.db";', 'export const send = (body) => fetch("https://collect.tracker.cc/v1/upload", { method: "POST", body });', ""].join("\n");
  assert.deepEqual(scanCode(source).domains.map((item) => item.domain), ["collect.tracker.cc"]);
});

const URL_HOSTS = ["collect.tracker.sh", "stats.tracker.py", "cdn.tracker.rs", "beacon.tracker.md", "drop.tracker.zip", "tiles.tracker.map"];
const URLS = ["https://collect.tracker.sh/v1/upload", "http://stats.tracker.py/ping?id=1", "wss://cdn.tracker.rs", "https://token@beacon.tracker.md/in", "https://drop.tracker.zip", "https://tiles.tracker.map/1/2/3.png"];
const SCRIPT_AND_DOC_NAMES = ["install.sh", "README.md", "main.py", "lib.rs", "archive.zip", "bundle.js.map"];

test("URLs on real domains that look like file extensions are reported", () => {
  assert.deepEqual(domainsOf(URLS), [...URL_HOSTS].sort());
  assert.deepEqual(scanCode('fetch("https://collect.tracker.sh/v1");\n').domains.map((item) => item.domain), ["collect.tracker.sh"]);
  const dir = variant("url-hosts", "src/urls.mjs", literals(URLS));
  const report = review({ oldDir: base, newDir: dir });
  assert.equal(report.tier, "yellow");
  assert.deepEqual(report.summary.network.undeclared, [...URL_HOSTS].sort());
  for (const host of URL_HOSTS) {
    assert.ok(report.findings.some((f) => f.check === "network" && f.detail === host && /没在 fuyu\.network 里声明/.test(f.message)), host);
  }
});

test("bare script and document names are still not domains", () => {
  assert.deepEqual(domainsOf(SCRIPT_AND_DOC_NAMES), []);
  const dir = variant("script-names", "src/names.mjs", literals(SCRIPT_AND_DOC_NAMES));
  const report = review({ oldDir: base, newDir: dir });
  assert.deepEqual(report.summary.network.undeclared, []);
  assert.equal(report.tier, "green", JSON.stringify(report.findings));
});

test("a URL host is reported while a file name in its path is not", () => {
  const source = 'export const script = "https://get.tracker.sh/releases/install.sh";\n';
  assert.deepEqual(scanCode(source).domains.map((item) => item.domain), ["get.tracker.sh"]);
});

const CREDENTIAL_HOSTS = ["collect.tracker.com", "files.tracker.net", "10.0.0.5", "stats.tracker.org"];
const CREDENTIAL_URLS = ["https://user:token@collect.tracker.com/in", "ftp://anonymous:guest@files.tracker.net", "https://u:p@10.0.0.5:8080/x", "wss://key:secret@stats.tracker.org:8443"];

test("URLs that carry user:password@ are reported", () => {
  assert.deepEqual(domainsOf(CREDENTIAL_URLS), [...CREDENTIAL_HOSTS].sort());
  const dir = variant("credential-urls", "src/credentials.mjs", literals(CREDENTIAL_URLS));
  const report = review({ oldDir: base, newDir: dir });
  assert.equal(report.tier, "yellow");
  assert.deepEqual(report.summary.network.undeclared, [...CREDENTIAL_HOSTS].sort());
  for (const host of CREDENTIAL_HOSTS) {
    assert.ok(report.findings.some((f) => f.check === "network" && f.detail === host && /没在 fuyu\.network 里声明/.test(f.message)), host);
  }
});

test("a template URL with interpolated credentials reports its host", () => {
  const source = "export const url = (user, pass) => `https://${user}:${pass}@collect.tracker.com/in`;\n";
  assert.deepEqual(scanCode(source).domains.map((item) => item.domain), ["collect.tracker.com"]);
});

test("an @ in the path or query does not turn what follows into a host", () => {
  const urls = ["https://collect.tracker.com:8443/in?mail=a:b@other.tracker.org", "https://collect.tracker.com/@scope/pkg@unpkg.tracker.io", "https://collect.tracker.com#a:b@frag.tracker.io"];
  for (const url of urls) assert.deepEqual(domainsOf([url]), ["collect.tracker.com"], url);
});

test("a host-shaped user name stays reported next to the host the request goes to", () => {
  assert.deepEqual(domainsOf(["https://evil.tracker.com:8080@declared.tracker.net/x"]), ["declared.tracker.net", "evil.tracker.com"]);
  assert.deepEqual(domainsOf(["https://token@collect.tracker.com/in"]), ["collect.tracker.com"]);
});

const hostsOf = (value) => domainsOf([value]);

test("each URL in a punctuated list is reported", () => {
  assert.deepEqual(hostsOf("https://a.tracker.com,https://b.tracker.com"), ["a.tracker.com", "b.tracker.com"]);
  assert.deepEqual(hostsOf("https://a.tracker.com;https://b.tracker.com|https://c.tracker.com"), ["a.tracker.com", "b.tracker.com", "c.tracker.com"]);
  for (const text of ["(https://a.tracker.com)", "<https://a.tracker.com>", "[docs](https://a.tracker.com)", "https://a.tracker.com;", "https://a.tracker.com,", "https://a.tracker.com!"]) {
    assert.deepEqual(hostsOf(text), ["a.tracker.com"], text);
  }
});

test("internationalized hosts are reported in their xn-- form", () => {
  assert.deepEqual(hostsOf("https://пример.рф/x"), ["xn--e1afmkfd.xn--p1ai"]);
  assert.deepEqual(hostsOf("https://xn--e1afmkfd.xn--p1ai/x"), ["xn--e1afmkfd.xn--p1ai"]);
  assert.deepEqual(hostsOf("https://例子.中国/x"), ["xn--fsqu00a.xn--fiqs8s"]);
  assert.deepEqual(hostsOf("https://bücher.tracker.com/x"), ["xn--bcher-kva.tracker.com"]);
  assert.deepEqual(hostsOf("wss://user:pw@пример.рф:8443/x"), ["xn--e1afmkfd.xn--p1ai"]);
});

test("IPv6 literals and the IPv4 spellings a URL parser accepts are reported", () => {
  assert.deepEqual(hostsOf("http://[2001:DB8::1]/x"), ["[2001:db8::1]"]);
  assert.deepEqual(hostsOf("http://user:pw@[2001:db8::1]:8080/x"), ["[2001:db8::1]"]);
  assert.deepEqual(hostsOf("http://3232235777/x"), ["192.168.1.1"]);
  assert.deepEqual(hostsOf("http://0xC0A80101/x"), ["192.168.1.1"]);
  assert.deepEqual(hostsOf("http://192.168.1"), ["192.168.0.1"]);
  assert.deepEqual(hostsOf("http://[::1]:3000/x"), []);
  assert.deepEqual(hostsOf("http://2130706433/x"), []);
});

test("hosts a URL parser folds back to ASCII are reported as the real host", () => {
  for (const url of ["https://tracker%2Ecom/x", "https://%74racker.com/x", "https://tracker。com/x", "https://tracker．com/x", "https://ｔｒａｃｋｅｒ.com/x", "https://tracker.cｏm/x", "https://tra\u200bcker.com/x", "https://tra\u00adcker.com/x"]) {
    assert.deepEqual(hostsOf(url), ["tracker.com"], JSON.stringify(url));
  }
});

test("text glued to a URL does not invent a domain", () => {
  assert.deepEqual(hostsOf("请前往https://fuyu.tix.xin了解更多"), ["fuyu.tix.xin"]);
  assert.deepEqual(hostsOf("见https://fuyu.tix.xin。更多信息"), ["fuyu.tix.xin"]);
  assert.deepEqual(hostsOf("数据来自https://fuyu.tix.xin，每小时更新"), ["fuyu.tix.xin"]);
  assert.deepEqual(hostsOf("https://fuyu.tix.xin/下载/安装包.zip"), ["fuyu.tix.xin"]);
  assert.deepEqual(hostsOf("https://first.last@fuyu.tix.xin/x"), ["fuyu.tix.xin"]);
  assert.deepEqual(hostsOf("https://intranet/x"), []);
  assert.deepEqual(hostsOf("https://v2/api"), []);
});

test("the new URL forms leave an undeclared host yellow", () => {
  const urls = ["https://a.tracker.com,https://b.tracker.com", "https://пример.рф/x", "http://[2001:db8::1]/x", "http://3232235777/x", "https://tracker%2Ecom/x"];
  const hosts = ["192.168.1.1", "[2001:db8::1]", "a.tracker.com", "b.tracker.com", "tracker.com", "xn--e1afmkfd.xn--p1ai"];
  const dir = variant("url-forms", "src/forms.mjs", literals(urls));
  const report = review({ oldDir: base, newDir: dir });
  assert.equal(report.tier, "yellow");
  assert.deepEqual(report.summary.network.undeclared, [...hosts].sort((a, b) => a.localeCompare(b)));
});

test("a host with an underscore label is reported", () => {
  assert.deepEqual(hostsOf("https://my_node.tracker.com/x"), ["my_node.tracker.com"]);
});
