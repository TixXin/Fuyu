import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";
import { startHost } from "../../../packages/plugin-base/src/host/kernel.mjs";
import { installPackage, pack } from "../../../packages/plugin-cli/src/index.mjs";
import { ageOf, lunarOf, signIndex, zodiacIndex } from "../../../plugins/v3/official/calculator/src/age.ts";
import { bmiLevel, bmiOf, healthyRange } from "../../../plugins/v3/official/calculator/src/bmi.ts";
import { toChineseDigits, toChineseLower, toChineseUpper, toRmbUpper } from "../../../plugins/v3/official/calculator/src/chinese.ts";
import { FALLBACK_RATES_URL, RATES_URL, convertCurrency, fetchLatestRates, parseCurrencyApiResponse, parseRatesResponse, resolveFetcher } from "../../../plugins/v3/official/calculator/src/currency.ts";
import { addMonths, addWorkdays, dateSpan, formatDate, parseDate } from "../../../plugins/v3/official/calculator/src/dates.ts";
import { tryEvaluate } from "../../../plugins/v3/official/calculator/src/expr.ts";
import { formatNumber, parseNumber, parseValue } from "../../../plugins/v3/official/calculator/src/format.ts";
import { reverseChain, solve } from "../../../plugins/v3/official/calculator/src/kinship.ts";
import { describeChain, lookupTitle } from "../../../plugins/v3/official/calculator/src/kinshipTitles.ts";
import { annuity, combinedLoan, equalPrincipal } from "../../../plugins/v3/official/calculator/src/loan.ts";
import { DEFAULT_SETTINGS, TABS, mergePrefs, normalizeSettings, normalizePrefs, pushHistory } from "../../../plugins/v3/official/calculator/src/model.ts";
import { formatInBase, parseInBase } from "../../../plugins/v3/official/calculator/src/radix.ts";
import { calculate, calculatorSearchSource, searchCalculator } from "../../../plugins/v3/official/calculator/src/searchSource.ts";
import { parseQuery, resolveUnit } from "../../../plugins/v3/official/calculator/src/query.ts";
import { bonusTax, salaryTax } from "../../../plugins/v3/official/calculator/src/tax.ts";
import { UNITS, convertUnit } from "../../../plugins/v3/official/calculator/src/units.ts";

const near = (actual, expected, epsilon = 1e-6) => assert.ok(Math.abs(actual - expected) <= epsilon, `${actual} ≠ ${expected}`);

test("C149 expressions: precedence, implicit multiply, percent, functions", () => {
  assert.equal(tryEvaluate("1+2*3"), 7);
  assert.equal(tryEvaluate("(1+2)×3"), 9);
  assert.equal(tryEvaluate("2^3^2"), 512);
  assert.equal(tryEvaluate("-2^2"), -4);
  assert.equal(tryEvaluate("50%"), 0.5);
  assert.equal(tryEvaluate("2(3+4)"), 14);
  assert.equal(tryEvaluate("3 x 4"), 12);
  assert.equal(tryEvaluate("5!"), 120);
  assert.equal(tryEvaluate("max(3, 9, 4)"), 9);
  assert.equal(tryEvaluate("sqrt(16)"), 4);
  near(tryEvaluate("sin(30)"), 0.5);
  near(tryEvaluate("2pi"), 2 * Math.PI);
  assert.equal(tryEvaluate("12÷4"), 3);
  assert.equal(tryEvaluate("（1+1）"), 2);
  assert.equal(tryEvaluate("1+"), null);
  assert.equal(tryEvaluate("foo(1)"), null);
  assert.equal(tryEvaluate(""), null);
});

test("C149 number formatting", () => {
  assert.equal(formatNumber(1234567.891), "1,234,567.891");
  assert.equal(formatNumber(0.1 + 0.2), "0.3");
  assert.equal(formatNumber(1e20), "1e20");
  assert.equal(parseNumber("1,234.5"), 1234.5);
  assert.equal(parseNumber("abc"), null);
});

test("C149 unit conversion", () => {
  assert.equal(convertUnit("length", 1, "km", "m"), 1000);
  near(convertUnit("length", 1, "in", "cm"), 2.54);
  near(convertUnit("weight", 1, "jin", "kg"), 0.5);
  near(convertUnit("area", 1, "mu", "m2"), 666.6666667, 1e-6);
  near(convertUnit("area", 1, "qing", "mu"), 100);
  near(convertUnit("temperature", 100, "c", "f"), 212);
  near(convertUnit("temperature", 0, "k", "c"), -273.15);
  near(convertUnit("speed", 36, "kmh", "mps"), 10);
  assert.equal(convertUnit("data", 1, "GiB", "MiB"), 1024);
  assert.equal(convertUnit("time", 2, "h", "min"), 120);
  for (const [category, units] of Object.entries(UNITS)) {
    for (const unit of units) near(convertUnit(category, convertUnit(category, 3.5, unit.id, units[0].id), units[0].id, unit.id), 3.5, 1e-9);
  }
});

test("C149 currency", () => {
  const parsed = parseRatesResponse({ result: "success", time_last_update_unix: 1_700_000_000, rates: { USD: 1, CNY: 7.2, EUR: 0.9, bad: "x" } });
  assert.deepEqual(parsed, { rates: { USD: 1, CNY: 7.2, EUR: 0.9 }, updatedAt: 1_700_000_000_000 });
  assert.equal(parseRatesResponse({ result: "error" }), null);
  near(convertCurrency(parsed.rates, 72, "CNY", "USD"), 10);
  near(convertCurrency(parsed.rates, 9, "EUR", "CNY"), 72);
  assert.equal(convertCurrency(parsed.rates, 1, "CNY", "JPY"), null);

  const fallbackParsed = parseCurrencyApiResponse({ date: "2026-12-08", usd: { usd: 1, cny: 7.1, twd: 32.5, mop: 8.05, btc: 0.00001, longcode: 2, bad: -1 } });
  assert.deepEqual(fallbackParsed, { rates: { USD: 1, CNY: 7.1, TWD: 32.5, MOP: 8.05, BTC: 0.00001 }, updatedAt: Date.UTC(2026, 11, 8) });
  assert.equal(parseCurrencyApiResponse({ date: "2026-12-08", usd: { cny: 7.1 } }), null);
  assert.equal(parseCurrencyApiResponse(null), null);
});

test("currency rates fall back to jsDelivr CDN when primary fails and preserve primary error if both fail", async () => {
  const calls = [];
  const primaryOnly = await fetchLatestRates(async (url) => {
    calls.push(url);
    return { ok: true, status: 200, json: async () => ({ result: "success", time_last_update_unix: 1_700_000_000, rates: { USD: 1, CNY: 7.2 } }) };
  });
  assert.deepEqual(calls, [RATES_URL]);
  assert.equal(primaryOnly.rates.CNY, 7.2);

  calls.length = 0;
  const fallbackUsed = await fetchLatestRates(async (url) => {
    calls.push(url);
    if (url === RATES_URL) return { ok: false, status: 503, json: async () => ({}) };
    return { ok: true, status: 200, json: async () => ({ date: "2026-12-08", usd: { usd: 1, cny: 7.1, twd: 32.5, mop: 8.05 } }) };
  });
  assert.deepEqual(calls, [RATES_URL, FALLBACK_RATES_URL]);
  assert.deepEqual(fallbackUsed, { rates: { USD: 1, CNY: 7.1, TWD: 32.5, MOP: 8.05 }, updatedAt: Date.UTC(2026, 11, 8) });

  calls.length = 0;
  await assert.rejects(
    () => fetchLatestRates(async (url) => {
      calls.push(url);
      if (url === RATES_URL) throw new Error("primary offline");
      return { ok: false, status: 502, json: async () => ({}) };
    }),
    /primary offline/,
  );
  assert.deepEqual(calls, [RATES_URL, FALLBACK_RATES_URL]);
});

test("exchange rates go through ctx.http and move on when a source never answers", async (t) => {
  t.mock.method(globalThis, "fetch", async (url) => {
    throw new Error(`global fetch used for ${url}`);
  });
  t.mock.method(AbortSignal, "timeout", () => {
    const stop = new AbortController();
    setImmediate(() => stop.abort(new DOMException("timed out", "TimeoutError")));
    return stop.signal;
  });
  const calls = [];
  const fetcher = resolveFetcher({
    http: {
      fetch: (url) => {
        calls.push(url);
        return url === RATES_URL ? new Promise(() => {}) : Promise.resolve({ ok: true, status: 200, json: async () => ({ date: "2026-12-08", usd: { usd: 1, cny: 7.1 } }) });
      },
    },
  });
  assert.equal((await fetchLatestRates(fetcher)).rates.CNY, 7.1);
  assert.deepEqual(calls, [RATES_URL, FALLBACK_RATES_URL]);
  await assert.rejects(resolveFetcher({})(RATES_URL), /global fetch used/, "older versions of Fuyu without ctx.http keep working");
});

test("C149 Chinese numerals and RMB in words", () => {
  assert.equal(toRmbUpper("0"), "零元整");
  assert.equal(toRmbUpper("1234.56"), "壹仟贰佰叁拾肆元伍角陆分");
  assert.equal(toRmbUpper("1000.05"), "壹仟元零伍分");
  assert.equal(toRmbUpper("100000"), "壹拾万元整");
  assert.equal(toRmbUpper("10010"), "壹万零壹拾元整");
  assert.equal(toRmbUpper("100000001"), "壹亿零壹元整");
  assert.equal(toRmbUpper("0.5"), "伍角整");
  assert.equal(toRmbUpper("12.3"), "壹拾贰元叁角整");
  assert.equal(toRmbUpper("-8"), "负捌元整");
  assert.equal(toRmbUpper("1.999"), "贰元整");
  assert.equal(toChineseLower("12"), "十二");
  assert.equal(toChineseLower("105"), "一百零五");
  assert.equal(toChineseLower("3.14"), "三点一四");
  assert.equal(toChineseUpper("2024"), "贰仟零贰拾肆");
  assert.equal(toChineseDigits("2026"), "二〇二六");
  assert.equal(toRmbUpper("abc"), null);
});

test("C149 number bases", () => {
  assert.equal(parseInBase("ff", 16), 255n);
  assert.equal(parseInBase("0b1010", 2), 10n);
  assert.equal(parseInBase("12", 2), null);
  assert.equal(formatInBase(255n, 2), "11111111");
  assert.equal(formatInBase(255n, 16), "FF");
  assert.equal(formatInBase(-35n, 36), "-Z");
  assert.equal(formatInBase(parseInBase("123456789012345678901234567890", 10), 16), "18EE90FF6C373E0EE4E3F0AD2");
});

test("C149 dates", () => {
  const a = parseDate("2026-01-01");
  const b = parseDate("2026-03-01");
  assert.equal(parseDate("2026-02-30"), null);
  const span = dateSpan(a, b);
  assert.equal(span.days, 59);
  assert.equal(span.months, 2);
  assert.equal(span.monthDays, 0);
  assert.equal(dateSpan(b, a).days, -59);
  assert.equal(dateSpan(parseDate("2026-11-16"), parseDate("2026-11-23")).workdays, 5);
  assert.equal(formatDate(addMonths(parseDate("2026-01-31"), 1)), "2026-02-28");
  assert.equal(formatDate(addWorkdays(parseDate("2026-11-20"), 1)), "2026-11-23");
  assert.equal(formatDate(addWorkdays(parseDate("2026-11-23"), -1)), "2026-11-20");
});

test("C149 income tax: cumulative withholding and bonus", () => {
  const result = salaryTax({ salary: 25_000, insurance: 5_625, special: 2_000, bonus: 60_000 });
  assert.equal(result.months[0].tax, 371.25);
  assert.equal(result.months[2].tax, 450);
  assert.equal(result.months[3].tax, 1237.5);
  assert.equal(result.salaryTax, 12_780);
  assert.equal(bonusTax(60_000), 5_790);
  assert.equal(bonusTax(36_000), 1_080);
  assert.equal(result.bonusBest, "separate");
  assert.equal(result.totalTax, 18_570);
  const low = salaryTax({ salary: 5_000, insurance: 0, special: 0, bonus: 0 });
  assert.equal(low.totalTax, 0);
});

test("C149 mortgage", () => {
  const level = annuity(1_000_000, 4.9, 360);
  near(level.firstPayment, 5307.27, 0.01);
  const principal = equalPrincipal(1_000_000, 4.9, 360);
  near(principal.firstPayment, 6861.11, 0.01);
  near(principal.totalInterest, 737_041.67, 0.01);
  const zero = annuity(120_000, 0, 120);
  assert.equal(zero.firstPayment, 1000);
  const combo = combinedLoan([{ amount: 1_000_000, rate: 4.9 }, { amount: 500_000, rate: 3.1 }], 30, "annuity");
  near(combo.firstPayment, level.firstPayment + annuity(500_000, 3.1, 360).firstPayment);
});

test("C149 kinship terms, both ways", () => {
  const zh = (chain, self) => solve(chain, self, (key) => lookupTitle(key, "zh-CN"), (c) => describeChain(c, "zh-CN")).titles;
  assert.deepEqual(zh(["f", "m"], "male"), ["奶奶"]);
  assert.deepEqual(zh(["m", "ob", "w"], "male"), ["舅妈"]);
  assert.deepEqual(zh(["f", "ob", "s"], "female"), ["堂哥", "堂弟"]);
  assert.deepEqual(zh(["f", "s"], "male").sort(), ["哥哥", "弟弟", "自己"].sort());
  assert.deepEqual(zh(["f", "s"], "female").sort(), ["哥哥", "弟弟"].sort());
  assert.deepEqual(zh(["m", "h"], "male"), ["爸爸"]);
  assert.deepEqual(zh(["w", "f"], "male"), ["岳父"]);
  assert.deepEqual(zh(["s", "w", "m"], "male"), ["亲家母"]);
  assert.deepEqual(zh(["ob", "f"], "female"), ["爸爸"]);
  const back = reverseChain(["f", "m"], "female");
  assert.deepEqual(back, { chain: ["s", "d"], self: "female" });
  assert.deepEqual(zh(back.chain, back.self), ["孙女"]);
  const aunt = reverseChain(["m", "os"], "male");
  assert.deepEqual(zh(aunt.chain, aunt.self), ["外甥"]);
});

test("C149 BMI", () => {
  near(bmiOf(170, 65), 22.4913, 1e-4);
  assert.equal(bmiLevel(23.9, "cn"), "normal");
  assert.equal(bmiLevel(24.5, "cn"), "over");
  assert.equal(bmiLevel(24.5, "who"), "normal");
  assert.equal(bmiLevel(17, "who"), "under");
  const [low, high] = healthyRange(170, "cn");
  near(low, 53.465);
  near(high, 69.36);
  assert.equal(bmiOf(0, 60), null);
});

test("C149 prefs keep only known values", () => {
  const prefs = normalizePrefs({ tab: "nope", units: { length: "km", weight: "parsec" }, history: ["1+1 = 2", 3], fields: { "loan.years": "20", bad: 1 } });
  assert.equal(prefs.tab, "calc");
  assert.equal(prefs.units.length, "km");
  assert.equal(prefs.units.weight, "kg");
  assert.deepEqual(prefs.history, ["1+1 = 2"]);
  assert.deepEqual(prefs.fields, { "loan.years": "20" });
  const merged = mergePrefs(prefs, { tab: "tax", fields: { "tax.salary": "9000" } });
  assert.equal(merged.tab, "tax");
  assert.deepEqual(merged.fields, { "loan.years": "20", "tax.salary": "9000" });
  assert.deepEqual(pushHistory(["a", "b"], "b"), ["b", "a"]);
});

const PLUGIN_DIR = fileURLToPath(new URL("../../../plugins/v3/official/calculator", import.meta.url));
const scratch = mkdtempSync(join(tmpdir(), "fuyu-c149-calculator-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

test("C155 percent adds onto the left side, ans is the last result", () => {
  assert.equal(tryEvaluate("100+10%"), 110);
  assert.equal(tryEvaluate("100-10%"), 90);
  assert.equal(tryEvaluate("200*10%"), 20);
  assert.equal(tryEvaluate("50%"), 0.5);
  assert.equal(tryEvaluate("ans*2", { ans: 21 }), 42);
  assert.equal(tryEvaluate("ans*2"), null);
});

test("C155 fields take expressions", () => {
  assert.equal(parseValue("1,200"), 1200);
  assert.equal(parseValue("12*3"), 36);
  assert.equal(parseValue("100+10%"), 110);
  assert.equal(parseValue("12*3+"), null);
  assert.equal(parseValue(""), null);
});

test("C155 natural conversions in the calc page", () => {
  assert.deepEqual(resolveUnit("公里"), { kind: "unit", category: "length", id: "km" });
  assert.deepEqual(resolveUnit("美金"), { kind: "currency", code: "USD" });
  assert.equal(resolveUnit("nothing"), null);
  const km = parseQuery("5 km to mi");
  assert.equal(km.value, 5);
  assert.deepEqual([km.from.id, km.to.id], ["km", "mi"]);
  const usd = parseQuery("100美元换成人民币");
  assert.deepEqual([usd.from.code, usd.to.code], ["USD", "CNY"]);
  assert.deepEqual([parseQuery("$20 in eur").from.code, parseQuery("$20 in eur").to.code], ["USD", "EUR"]);
  const inch = parseQuery("1 in to cm");
  assert.deepEqual([inch.from.id, inch.to.id], ["in", "cm"]);
  const jin = parseQuery("3斤是多少公斤");
  assert.deepEqual([jin.value, jin.from.id, jin.to.id], [3, "jin", "kg"]);
  assert.equal(parseQuery("37℃ to ℉").to.id, "f");
  assert.equal(parseQuery("2*ans km to m", { ans: 3 }).value, 6);
  assert.equal(parseQuery("5 km to kg"), null);
  assert.equal(parseQuery("1+2"), null);
});

test("C155 new unit categories", () => {
  near(convertUnit("angle", 180, "deg", "rad"), Math.PI);
  near(convertUnit("pressure", 1, "atm", "kPa"), 101.325);
  near(convertUnit("energy", 1, "kcal", "kJ"), 4.184);
  near(convertUnit("power", 1, "hp", "W"), 745.6998715822702, 1e-3);
  for (const category of ["angle", "pressure", "energy", "power"]) assert.ok(UNITS[category].length >= 6, category);
});

test("C155 age, lunar birthday, zodiac and sign", () => {
  const birth = Date.UTC(1990, 0, 20);
  const age = ageOf(birth, Date.UTC(2026, 10, 20));
  assert.equal(age.years, 36);
  assert.equal(age.nominal, 38);
  assert.equal(age.nextBirthday, Date.UTC(2027, 0, 20));
  assert.equal(age.daysToBirthday, 61);
  assert.equal(lunarOf(birth).yearName, "己巳");
  assert.equal(zodiacIndex(birth), 5);
  assert.equal(signIndex(birth), 0);
  assert.equal(signIndex(Date.UTC(2000, 0, 19)), 11);
  assert.equal(signIndex(Date.UTC(2000, 11, 25)), 11);
  assert.equal(ageOf(Date.UTC(2000, 1, 29), Date.UTC(2001, 1, 28)).years, 1);
});

test("C155 settings and tabs", () => {
  assert.equal(DEFAULT_SETTINGS.keypad, true);
  assert.equal(normalizeSettings({ keypad: false }).keypad, false);
  assert.equal(normalizeSettings({ keypad: "no" }).keypad, true);
  assert.deepEqual(TABS.slice(0, 3), ["calc", "paper", "currency"]);
  for (const tab of ["angle", "pressure", "energy", "power"]) assert.ok(TABS.includes(tab), tab);
  assert.equal(new Set(TABS).size, TABS.length);
});

test("C149 the calculator packs, installs and runs in startHost", async () => {
  const packed = await pack(PLUGIN_DIR, { official: true, allowExperimental: false, outDir: join(scratch, "built"), packDir: join(scratch, "packed") });
  assert.equal(packed.manifest.name, "@fuyu/calculator");
  assert.deepEqual(packed.manifest.fuyu.network, ["open.er-api.com", "cdn.jsdelivr.net"]);
  assert.deepEqual(packed.manifest.fuyu.commands.map((item) => item.id), ["open"]);
  const hostDir = join(scratch, "host");
  mkdirSync(hostDir, { recursive: true });
  installPackage(packed.file, { dir: hostDir, source: "market", official: true, expectedSha256: packed.sha256 });
  const host = await startHost({ dir: hostDir, appVersion: "0.4.0" });
  try {
    await host.settle();
    assert.equal(host.status().find((item) => item.id === "@fuyu/calculator")?.state, "dormant");
    const prefs = await host.ctx.clients.call("@fuyu/calculator", "calculator.prefs");
    assert.ok(prefs && typeof prefs === "object");
    assert.equal(host.status().find((item) => item.id === "@fuyu/calculator")?.state, "running");
  } finally {
    await host.stop();
  }
});

test("C191.5 the unified search answers sums and conversions, copies the plain number, and leaves words and plain numbers alone", () => {
  let wanted = 0;
  const env = { digits: () => 10, rates: () => ({ USD: 1, CNY: 7.2 }), wantRates: () => void (wanted += 1) };
  const answer = (text, locale = "zh-CN") => calculate(text, locale, env).map((item) => [item.title, item.copy]);
  assert.deepEqual(answer("(3+4)*2"), [["(3+4)*2 = 14", "14"]]);
  assert.deepEqual(answer("5英尺换成米"), [["5英尺换成米 = 1.524 米", "1.524"]]);
  assert.deepEqual(answer("5 ft to m", "en"), [["5 ft to m = 1.524 Metre", "1.524"]]);
  assert.deepEqual(answer("100 usd to cny"), [["100 usd to cny = 720.00 CNY", "720.00"]]);
  assert.equal(wanted, 1);
  for (const text of ["2024", "vsc", "微信", "1/0", ""]) assert.deepEqual(answer(text), [], text);
  assert.equal(calculate("1+1", "en", env)[0].subtitle, "Result · Enter to copy");
});

test("C191.7 a currency search with no saved rates waits for the rates download, and a failed download gives nothing without asking a third time", async () => {
  let rates = {};
  let asked = 0;
  const env = {
    digits: () => 10,
    rates: () => rates,
    wantRates: () => {
      asked += 1;
      return Promise.resolve().then(() => void (rates = { USD: 1, CNY: 7 }));
    },
  };
  const source = calculatorSearchSource(env);
  assert.ok(Array.isArray(source.search({ text: "1+2", locale: "zh-CN" })), "sums still answer at once");
  const found = await source.search({ text: "100 usd to cny", locale: "en" });
  assert.deepEqual(found.map((item) => [item.title, item.copy]), [["100 usd to cny = 700.00 CNY", "700.00"]]);
  assert.equal(asked, 2);
  assert.ok(Array.isArray(source.search({ text: "100 usd to cny", locale: "en" })), "with rates saved the answer comes at once");

  let failed = 0;
  const offline = { digits: () => 10, rates: () => ({}), wantRates: () => Promise.resolve(void (failed += 1)) };
  assert.deepEqual(await searchCalculator("100 usd to cny", "zh-CN", offline), []);
  assert.equal(failed, 2);
  const rejected = () => {
    const promise = Promise.reject(new Error("offline"));
    promise.catch(() => undefined);
    return promise;
  };
  const broken = { digits: () => 10, rates: () => ({}), wantRates: rejected };
  assert.deepEqual(await searchCalculator("100 usd to cny", "zh-CN", broken), []);
});
