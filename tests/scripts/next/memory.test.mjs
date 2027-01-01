import assert from "node:assert/strict";
import test from "node:test";
import { optionsFrom } from "../../../scripts/next/memory.mjs";
import { parseWindows, shellCommand } from "../../../scripts/next/memory-read.mjs";
import {
  baselineAt, chooseProcess, compareReading, fullest, heldGraphics, macKinds, parseDrawables, parseFootprint, parseHeapHoles, parseProcesses,
  readingText, steadyKinds, trendOf, trendText, windowsReading, withBaseline,
} from "../../../scripts/next/memory-report.mjs";

const RULE = "=".repeat(70);
const FOOTPRINT = `${RULE}
fuyu-next [88294]: 64-bit    Footprint: 116115712 B (16384 bytes per page)
${RULE}

      Dirty         Clean   Reclaimable    Regions    Category
        ---           ---           ---        ---    ---
 49971200 B           0 B           0 B         15    IOSurface
 35438592 B           0 B           0 B         20    Malloc Small
  9961472 B           0 B     2342912 B         50    IOAccelerator (graphics)
  4194304 B           0 B           0 B         65    Owned physical footprint (unmapped)
  3080192 B           0 B    50331648 B         68    Owned physical footprint (unmapped) (graphics)
  1507328 B           0 B           0 B         13    Malloc Metadata
   966656 B           0 B       49152 B         52    Stack
        ---           ---           ---        ---    ---
105119744 B           0 B    52723712 B        283    TOTAL

Shared with fuyu-next [91670]:
      Dirty         Clean   Reclaimable    Regions    Category
        ---           ---           ---        ---    ---
    32768 B           0 B           0 B          1    Untagged
        ---           ---           ---        ---    ---
    32768 B           0 B           0 B          1    TOTAL

Auxiliary data:
    phys_footprint: 116115712 B
    phys_footprint_peak: 486786488 B

${RULE}
fuyu-next [91670]: 64-bit    Footprint: 2343416 B (16384 bytes per page)
${RULE}

      Dirty         Clean   Reclaimable    Regions    Category
        ---           ---           ---        ---    ---
   442368 B           0 B           0 B          6    Malloc Small
   360952 B           0 B           0 B          1    page table
        ---           ---           ---        ---    ---
   803320 B           0 B           0 B          7    TOTAL

Auxiliary data:
    phys_footprint: 2343416 B
    phys_footprint_peak: 2343416 B

${RULE}
Summary Footprint: 118426360 B
${RULE}

      Dirty         Clean   Reclaimable    Regions    Category
        ---           ---           ---        ---    ---
 49971200 B           0 B           0 B         15    IOSurface
 35880960 B           0 B           0 B         26    Malloc Small
`;
const REGIONS = `fuyu-next [88294]

           start                end  [object-id]     VRT     DRT     CLN     RCL   tag (detail)
      ----------         ---------- ------------   -----   -----   -----   -----   ------------
       113688000 -        11368c000 [f990678390]       1       0       0       0   IOSurface
       11368c000 -        113690000 [0758ac8e40]       1       1       0       0   IOSurface SID: 0x23a  2x2 (&BGA)  'CAMetalLayer Display Drawable'
       121008000 -        121298000 [06a72a45ef]     164     164       0       0   IOSurface SID: 0x179  688x960 (&BGA)  'CAMetalLayer Display Drawable'
       12129c000 -        12152c000 [65c88f5dbb]     164     164       0       0   IOSurface SID: 0x198  688x960 (&BGA)  'CAMetalLayer Display Drawable'
       1260a0000 -        126ecc000 [14f3c85b5f]     907     907       0       0   IOSurface SID: 0x14  2400x1520 (&BGA)  'CAMetalLayer Display Drawable'
       126ff8000 -        127e24000 [99ebc78b44]     907     907       0       0   IOSurface SID: 0x154  2400x1520 (&BGA)  'CAMetalLayer Display Drawable'
       127e24000 -        128c50000 [7e162d4ccd]     907     907       0       0   IOSurface SID: 0x156  2400x1520 (&BGA)  'CAMetalLayer Display Drawable'
       1a179f000 -        1a17b8000 [0000000001]       7       0       0       0   __TEXT .../IOSurface
        unmapped -         unmapped [67490ad405]       8       8       0       0   Owned physical footprint (unmapped)
        unmapped -         unmapped [df4a74e6b5]     128       0       0     128   Owned physical footprint (unmapped) (graphics)
        unmapped -         unmapped [59d7e7050d]      34      34       0       0   Owned physical footprint (unmapped) (graphics)
`;
const HEAP = `                                          VIRTUAL   RESIDENT      DIRTY    SWAPPED ALLOCATION      BYTES DIRTY+SWAP          REGION
MALLOC ZONE                                  SIZE       SIZE       SIZE       SIZE      COUNT  ALLOCATED  FRAG SIZE  % FRAG   COUNT
===========                               =======  =========  =========  =========  =========  =========  =========  ======  ======
DefaultMallocZone_0x108204000               83.8M      8464K      8464K      25.0M      90812      26.2M      7227K     22%      78
DefaultPurgeableMallocZone_0x12158c000      16.0M         0K         0K        16K          1      16.0M         0K      0%       2
QuartzCore_0x1082e0000                       960K       272K       272K       576K       2236       170K       678K     80%      35
AttributeGraph graph data_0x113630000        240K         0K         0K       240K         20         5K       235K     98%      11
===========                               =======  =========  =========  =========  =========  =========  =========  ======  ======
TOTAL                                      102.3M      8848K      8848K      26.1M      97401      42.5M         0K      0%     135
`;
const INSTALLED = "/Applications/Fuyu Next.app/Contents/MacOS/fuyu-next";
const DEV = "/work/fuyu/src/fuyu/app/target/dev/Fuyu";

test("footprint output splits into kinds that add up to the total of both processes", () => {
  const found = parseFootprint(FOOTPRINT);
  assert.deepEqual(found.processes.map(({ pid, footprint, peak }) => [pid, footprint, peak]), [[88294, 116115712, 486786488], [91670, 2343416, 2343416]]);
  assert.equal(found.processes[0].categories.length, 7);
  assert.equal(found.total, 118426360);
  assert.deepEqual(macKinds(found), { byKind: { canvas: 47.7, gpu: 12.4, heap: 35.7, other: 17.2 }, reclaimableMb: 50.2 });
});

test("drawables of the same size are counted together, largest first", () => {
  const drawables = parseDrawables(`${REGIONS}${FOOTPRINT}`);
  assert.deepEqual(drawables.map(({ width, height, mb, count }) => [width, height, mb, count]), [[2400, 1520, 14.2, 3], [688, 960, 2.6, 2], [2, 2, 0, 1]]);
  assert.equal(drawables[0].name, "CAMetalLayer Display Drawable");
});

test("graphics memory the system took back for a while still counts when watching for growth", () => {
  assert.equal(heldGraphics(REGIONS), 162 * 16384);
  const steady = steadyKinds(`${REGIONS}${FOOTPRINT}`);
  assert.equal(steady.byKind.gpu, 2.5);
  assert.equal(steady.totalMb, 103);
  assert.equal(fullest([{ total: 110 }, { total: 161 }, { total: 160 }]).total, 161);
});

test("holes in the heap are added up over the zones", () => {
  assert.equal(parseHeapHoles(HEAP), 7.9);
  assert.equal(parseHeapHoles("no zones"), null);
});

test("only Fuyu Next processes are taken, and the plugin process is told apart", () => {
  const paths = `88294     1 ${INSTALLED}\n91670 88294 ${INSTALLED}\n  300     1 ${DEV}\n  301     1 /Applications/Fuyu.app/Contents/MacOS/fuyu\n  302     1 /sim/Fuyu.app/Fuyu\n  303     1 /bin/zsh\n`;
  const commands = `88294 ${INSTALLED}\n91670 ${INSTALLED} --plugins\n  300 ${DEV}\n  303 /bin/zsh -c ${INSTALLED} --plugins\n`;
  const found = parseProcesses(paths, commands);
  assert.deepEqual(found.map(({ pid, plugins }) => [pid, plugins]), [[88294, false], [91670, true], [300, false]]);
  const picked = chooseProcess(found);
  assert.deepEqual([picked.main.pid, picked.main.build, picked.plugins.map(({ pid }) => pid), picked.others.map(({ pid }) => pid)], [88294, "release", [91670], [300]]);
  assert.equal(chooseProcess(found, 300).main.build, "dev");
  assert.equal(chooseProcess(found, 91670).main, undefined);
  assert.deepEqual(chooseProcess([]).mains, []);
  const twice = chooseProcess([...found, { pid: 5, parent: 1, path: INSTALLED, plugins: false }]);
  assert.equal(twice.main, undefined);
  assert.equal(twice.mains.length, 3);
});

const windowsMain = { pid: 27580, parent: 1, path: "C:\\Fuyu Next\\fuyu-next.exe", plugins: false, version: "0.1.0", privateBytes: 89169920, peakBytes: 229011456, threads: 62, handles: 840, gpuBytes: 41316352, gpuSharedBytes: 1347584 };
const windowsPlugins = { ...windowsMain, pid: 19092, parent: 27580, plugins: true, privateBytes: 3317760, peakBytes: 3424256, threads: 5, handles: 184, gpuBytes: 0, gpuSharedBytes: 0 };

test("Windows adds the plugin process and keeps video memory out of the total", () => {
  const rows = parseWindows(`#< CLIXML\r\nFUYU-MEMORY ${JSON.stringify([windowsMain, windowsPlugins])}\r\n`);
  const reading = windowsReading(chooseProcess(rows));
  assert.equal(reading.totalMb, 88.2);
  assert.deepEqual(reading.byKind, { main: 85, plugins: 3.2, gpu: 39.4 });
  assert.deepEqual([reading.peakMb, reading.threads, reading.handles], [218.4, 67, 1024]);
  assert.equal("gpu" in windowsReading({ main: { ...windowsMain, gpuBytes: null }, plugins: [] }).byKind, false);
  assert.throws(() => parseWindows("nothing"));
  const [command, args] = shellCommand("some-pc");
  assert.equal(command, "ssh");
  assert.deepEqual(args.slice(args.indexOf("--"), args.indexOf("--") + 3), ["--", "some-pc", "powershell"]);
  assert.equal(shellCommand()[0], "powershell");
});

const reading = { platform: "mac", build: "release", state: "collapsed", date: "2026-12-30", totalMb: 160, peakMb: 464, byKind: { canvas: 48, gpu: 60, heap: 36, other: 16 }, threads: 30, processes: [{ pid: 1, role: "main", mb: 160 }] };

test("a reading fails only past ten percent and ten megabytes, or past the target", () => {
  const entry = { totalMb: 150, byKind: { canvas: 48, gpu: 50, heap: 36, other: 16 } };
  assert.deepEqual(compareReading(reading, entry).problems, []);
  const grown = compareReading({ ...reading, totalMb: 170, byKind: { ...reading.byKind, heap: 46 } }, entry);
  assert.equal(grown.problems.length, 1);
  assert.deepEqual(grown.grown.map((line) => line.split(" ")[0]).sort(), ["堆", "显卡"]);
  assert.deepEqual(compareReading({ ...reading, totalMb: 60 }, { ...entry, totalMb: 52 }).problems, []);
  assert.match(compareReading({ ...reading, totalMb: 181 }, null).problems[0], /目标线 180/);
  assert.equal(compareReading(reading, null).hasBaseline, false);
  assert.deepEqual(compareReading({ ...reading, build: "dev", totalMb: 400 }, null).problems, []);
  const windows = { platform: "windows", build: "release", totalMb: 88, byKind: { main: 85, plugins: 3, gpu: 80 } };
  assert.match(compareReading(windows, { totalMb: 88, byKind: { main: 85, plugins: 3, gpu: 39 } }).problems[0], /显卡专用显存/);
});

test("a baseline is kept by platform, build and state without touching the others", () => {
  const empty = { mac: { release: {}, dev: {} }, windows: { release: {}, dev: {} } };
  const once = withBaseline(empty, reading, { commit: "abc", note: "first" });
  const twice = withBaseline(once, { ...reading, state: "settings", totalMb: 170 });
  assert.deepEqual(baselineAt(twice, reading), { totalMb: 160, byKind: reading.byKind, commit: "abc", date: "2026-12-30", note: "first" });
  assert.equal(twice.mac.release.settings.totalMb, 170);
  assert.deepEqual(empty.mac.release, {});
  assert.equal(baselineAt(twice, { ...reading, platform: "windows" }), null);
});

test("growth per hour comes from the settled part only", () => {
  const samples = Array.from({ length: 21 }, (_, index) => {
    const heap = index < 4 ? 80 - index * 10 : 40 + index / 10;
    return { seconds: index * 30, totalMb: 100 + heap, byKind: { canvas: 100, heap } };
  });
  const trend = trendOf(samples);
  assert.deepEqual([trend.skipped, trend.count, trend.minutes], [5, 16, 7.5]);
  assert.deepEqual([trend.total.perHour, trend.byKind.canvas.perHour, trend.byKind.heap.perHour], [12, 0, 12]);
  assert.match(trendText(trend, "mac"), /总数：140\.5 → 142 MB，\+12 MB\/小时/);
  assert.equal(trendOf(samples.slice(0, 4)).total.perHour, null);
  assert.equal(trendOf(samples.slice(0, 1)).count, 1);
  assert.equal(trendOf([]), null);
});

test("the written result names the kinds and the state", () => {
  const text = readingText({ ...reading, samples: [110, 160], drawables: [{ width: 2400, height: 1520, mb: 14.2, count: 3, name: "" }, { width: 2, height: 2, mb: 0, count: 1, name: "" }] });
  assert.match(text, /收起闲置/);
  assert.match(text, /画布 2400x1520：3 张，每张 14\.2 MB/);
  assert.doesNotMatch(text, /2x2/);
  assert.match(text, /在 110–160 MB 之间跳/);
});

test("options that make no sense are refused", () => {
  assert.equal(optionsFrom(["--pid", "12"]).pid, 12);
  for (const args of [["--pid", "0"], ["--pid", "x"], ["--host=-oProxyCommand=x"], ["--state", "odd"], ["--state", "toString"], ["--save"], ["--compare"], ["--watch", "0"], ["--watch", "5", "--save", "--state", "settings"]]) {
    assert.throws(() => optionsFrom(args), undefined, args.join(" "));
  }
});
