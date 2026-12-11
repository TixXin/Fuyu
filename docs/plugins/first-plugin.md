# 从零做一个插件

做一个「喝水」插件：岛上多一页，显示已经喝了几杯，点一下加一杯，重启浮屿后数字还在。大约 15 分钟，做完你会用到插件的三样东西：后台逻辑（宿主部分）、岛上的界面、清单里的声明。

想让 AI 代你写，直接看最后的[让 AI 来写](#让-ai-来写)。

## 准备

- Node 22.15 或更新。
- 浮屿开着。
- 知道一点 TypeScript 和 React 就够。

插件和浮屿权限一样，没有沙箱：宿主部分是普通的 Node 代码，能读写文件、联网、运行程序。所以只写这个功能需要的事。

## 建项目

```bash
npm create fuyu-plugin@latest water
```

它会问你的 GitHub 用户名（包名是 `@<用户名>/<插件名>`，只在本机用时随便填一个英文名）、从哪个模板开始和插件的中英文名字。这一篇用默认的 `island` 模板，直接回车。不想被问就把答案写在命令里：

```bash
npm create fuyu-plugin@latest water -- --owner <你的 GitHub 用户名> --name water --template island --display-name Water --display-name-zh 喝水 --yes
```

五个模板（`--template <名字>`，也可以在问的时候输编号）：

| 模板 | 生成什么 | 适合 |
|---|---|---|
| `island`（默认） | 用计时服务的宿主部分、岛上一页（`island.page/v1`）、设置分节（`settings.section/v1`），这一篇用的就是它 | 要在岛上常驻一页的插件 |
| `command` | 统一搜索里的命令（`mode: "view"`）：带动作面板的列表视图、详情视图和表单，宿主代码用 `ctx.commands.view`、`onAction`、`update` 给数据，浮屿来画 | 书签、短语、项目列表这类「搜一下、选一条、做个动作」的插件；视图格式见[命令的声明式视图](../architecture/plugins/command-views.md) |
| `search-source` | 往统一搜索里加一组结果（接缝 `search.sources`），回车复制 | 符号、链接、术语表这类只要搜得到的内容 |
| `clipboard-action` | 剪贴板面板（`Ctrl/⌘+K`）和划词动作条里的一个动作（接缝 `clipboard.actions`），示例是把多行合成一行 | 处理复制或选中的文字 |
| `desktop-widget` | 桌面上的一个组件（`desktop.widget/v1`），有天气插件时显示天气 | 桌面时钟、看板 |

除 `desktop-widget` 外每个模板都带 `tests/host.test.ts`，生成出来就能过 `npm run check` 和 `npm test`。后面「项目里有什么」按 `island` 模板讲；别的模板 `README.md` 里有自己的文件表。

然后装依赖，跑起来：

```bash
cd water
npm install
npm run dev
```

`npm run dev` 先构建，再把插件登记进正在运行的浮屿，之后盯着源码，改了自动重新构建，浮屿跟着重新加载。它不会自己退出，另开一个终端做后面的事。

现在展开岛，页头多了一个按钮，点开是脚手架自带的示例：一个计时页。下面把它改成喝水。

## 项目里有什么

| 文件 | 在哪里运行 | 清单里对应的声明 |
|---|---|---|
| `src/host.ts` | 浮屿的插件进程（Node）：后台逻辑、文件、联网 | `fuyu.host: "dist/host.js"` |
| `src/island.tsx` | 岛窗口（React） | `fuyu.client.island: "dist/island.js"` |
| `src/settings.tsx` | 设置窗口（React） | `fuyu.client.settings: "dist/settings.js"` |
| `src/styles.css` | 跟着引用它的窗口 | 不用声明 |
| `package.json` | 清单，浮屿的字段在 `fuyu` 下 | |
| `tests/host.test.ts` | 只在 `npm test`（`fuyu-plugin test`）里：示例测试，测宿主部分（2.3.0 起的脚手架才生成） | 不用声明，不进安装包 |
| `.github/workflows/ci.yml`、`eslint.config.mjs` | 推到 GitHub 后自动跑检查，见[自动检查](ci.md)；`npm run lint` 的规则（2.3.0 起） | |
| `shots/sample.ts` | 只在 `fuyu-plugin preview` 和 `shots` 里：替宿主部分应答岛上的调用，给预览和截图用（2.2.0 起的脚手架才生成） | 不用声明，不进安装包 |
| `AGENTS.md` | 给 AI 编程代理看的规则（2.1.0 起的脚手架才生成） | |
| `CLAUDE.md`、`.claude/skills/fuyu-plugin/` | 让 Claude Code 读 `AGENTS.md`，和一份从一句话需求做到通过检查的步骤（2.2.0 起） | |
| `GEMINI.md` | 让 Gemini CLI 读 `AGENTS.md`（2.2.0 之后的脚手架才生成） | |

三个部分都可以不要，用不上的连同清单里的那一行一起删。清单写的是构建出来的文件，构建按路径找源码：`dist/host.js` 来自 `src/host.ts`。

窗口里不能用 Node。窗口要读写文件、联网，都是去问宿主部分：

- 窗口问：`ctx.host.call(方法名)`；宿主答：`ctx.clients.handle(方法名, 处理函数)`。
- 宿主主动发：`ctx.clients.publish(主题, 数据)`；窗口听：`ctx.host.on(主题, 回调)`。

## 第一步：宿主部分

杯数存在插件的数据目录里。`ctx.dataDir` 是浮屿分给这个插件的文件夹，插件的数据都放在它下面。

读写文件要用 Node 的 `fs`，先装上 Node 的类型声明：

```bash
npm install -D @types/node
```

把 `src/host.ts` 整个换成：

```ts
/// <reference types="node" />
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import type { Context } from "fuyu-plugin";

export const name = "water";
export const inject = ["clients"];

export function apply(ctx: Context) {
  const file = join(ctx.dataDir, "count.json");
  let count = 0;
  try {
    count = Number(JSON.parse(readFileSync(file, "utf8")).count) || 0;
  } catch {
    count = 0;
  }

  ctx.clients.handle("count", () => count);
  ctx.clients.handle("drink", () => {
    count += 1;
    mkdirSync(ctx.dataDir, { recursive: true });
    writeFileSync(file, JSON.stringify({ count }));
    ctx.clients.publish("count", count);
    return count;
  });
}
```

- 第一行让 TypeScript 认得 `node:fs` 这些模块。只在宿主部分的文件里写，窗口代码用不了 Node。
- `inject` 列出这个文件用到的 `ctx` 上的东西：这里只用了 `ctx.clients`（和窗口通信）。用到别的服务（待办、消息、计时……）时，把服务名加进来，清单里也要加，见下面[改清单](#第三步删掉示例改清单)。
- `apply` 在插件启用时运行一次。插件停用时，经 `ctx` 登记的东西（处理函数、定时器、订阅）会自动撤掉，不用自己清理。
- 在浮屿仓库里建的项目，`"fuyu-plugin"` 写成 `"@fuyu/plugin-base"`；照生成的示例里的写法就行。

## 第二步：岛上的页面

界面文字放在 `src/text.ts`，中英文各一份，并用一个小的 `usePluginLocale(ctx)` 订阅 `ctx.locale`（用户在浮屿设置切语言时界面会立刻跟着变，不要在模块顶层用 `navigator.language` 写死）。把它整个换成：

```ts
import { useCallback, useSyncExternalStore } from "react";
import type { Context, LocaleId } from "fuyu-plugin";

const en = {
  drink: "I drank a glass",
  count: (cups: number) => `${cups} glasses so far`,
};

const zhCN: typeof en = {
  drink: "喝了一杯",
  count: (cups: number) => `已经喝了 ${cups} 杯`,
};

export function textFor(locale: LocaleId | string | undefined) {
  return typeof locale === "string" && locale.toLowerCase().startsWith("en") ? en : zhCN;
}

export function usePluginLocale(ctx: Context): LocaleId {
  const subscribe = useCallback(
    (notify: () => void) => {
      const off = ctx.locale?.onChange(() => notify());
      return () => {
        if (typeof off === "function") void off();
      };
    },
    [ctx],
  );
  const read = useCallback((): LocaleId => (ctx.locale?.current === "en" ? "en" : "zh-CN"), [ctx]);
  return useSyncExternalStore(subscribe, read, read);
}
```

再把 `src/island.tsx` 整个换成：

```tsx
import type { Context } from "fuyu-plugin";
import { useEffect, useState } from "react";
import { textFor, usePluginLocale } from "./text.ts";
import "./styles.css";

export default function apply(ctx: Context) {
  function Page() {
    const text = textFor(usePluginLocale(ctx));
    const [count, setCount] = useState(0);
    useEffect(() => {
      const off = ctx.host.on("count", setCount);
      void ctx.host.call<number>("count").then(setCount);
      return () => {
        void off();
      };
    }, []);
    return (
      <div className="water">
        <p className="water__note">{text.count(count)}</p>
        <button type="button" className="water__button" onClick={() => void ctx.host.call("drink")}>
          {text.drink}
        </button>
      </div>
    );
  }

  ctx.slots.add("island.page/v1", { id: "water", title: { "zh-CN": "喝水", en: "Water" }, component: Page });
}
```

- `ctx.slots.add("island.page/v1", …)` 往岛上加一页。岛和设置窗口上能放插件界面的位置叫插槽，有哪些见[服务、接缝与插槽参考](services-and-slots.md)「三、窗口界面插槽」。
- 页面先听 `count` 这个主题，再问一次当前的杯数。点按钮只调 `drink`，新的数字由宿主发回来，这样开着两个窗口也对得上。
- 界面文字中英文都要有，通过 `ctx.locale` 跟随浮屿界面语言，标题写成 `{ "zh-CN": "…", en: "…" }`。
- `src/styles.css` 里已经有 `.water`、`.water__note`、`.water__button` 这几个样式，颜色用的是 `--fuyu-plugin-text`、`--fuyu-plugin-accent`、`--fuyu-plugin-danger` 等 36 个设计令牌（见[插槽主题变量](services-and-slots.md#插槽主题变量slot_theme)），深色岛和浅色岛都能看。浮屿会把这些样式限定在你的插件自己的插槽里（见 [插件 CSS 的作用域](services-and-slots.md#插件-css-的作用域)），class 名仍带插件名做前缀，免得和你引的组件库撞名；用不上的规则可以删。

## 第三步：删掉示例，改清单

删掉示例里用不上的文件：`src/settings.tsx`、`src/timers.ts`、`src/useTimers.ts`，以及测计时器的示例测试 `tests/host.test.ts`（2.3.0 起的脚手架才有；它引用 `src/timers.ts`，不删的话 `typecheck` 和 `npm test` 会报错。想留测试就照[测试插件](testing.md)改成测喝水）。

示例数据 `shots/sample.ts` 还在应答计时器，也换掉（2.1.0 及更早的脚手架没有这个文件，可以跳过）。它替宿主部分应答岛上的 `count` 和 `drink`，给不开浮屿时的预览和截图用：

```ts
import type { SampleDemo, ShotsSample } from "fuyu-plugin";

let count = 3;

export default {
  host: {
    calls: {
      count: () => count,
      drink: (_params: unknown, demo: SampleDemo) => {
        count += 1;
        demo.publish("count", count);
        return count;
      },
    },
  },
} satisfies ShotsSample;
```

再改 `package.json` 里 `fuyu` 下的三处，让声明和代码对得上：

```json
"client": {
  "island": "dist/island.js"
},
"inject": {
  "required": ["clients"]
},
"slots": ["island.page/v1"]
```

- `client` 去掉了 `settings`，因为 `src/settings.tsx` 删了。
- `inject.required` 去掉了 `timers/v1`，和 `src/host.ts` 里的 `inject` 一样。
- `slots` 只留用到的 `island.page/v1`。

浮屿、构建和市场都会拿清单和代码比，对不上的插件会被标出来：声明了没用的要删，用了没声明的要加。字段的完整说明见[清单和安装包](package.md)。

## 看效果，自查

`npm run dev` 还开着的话，保存后岛上的页面已经换成喝水了：点「喝了一杯」，数字加一；退出浮屿再打开，数字还在。

没出现时，看 `npm run dev` 的终端：构建错误、插件启动失败的原因和你在 `src/host.ts` 里 `console.log` 的内容都打在那里。怎么打断点、怎么调界面见[调试插件](debugging.md)。

不开浮屿也能先看界面（`fuyu-plugin` 2.2.0 起）：

```bash
npx fuyu-plugin preview --watch --open
```

浏览器里是插件自己的岛上页面和收起条，能点，下面是它在市场上的卡片。这时宿主部分不运行，岛上的调用由 `shots/sample.ts` 里的示例数据应答，示例数据要跟着宿主部分改：比如给 `drink` 写一个函数，把杯数加一再 `demo.publish` 出去，写法见[截图和封面](screenshots.md#让预览能点demo)。改了源码或示例数据，页面自己刷新。

然后跑这几项检查：

```bash
npm run typecheck
npm run lint
npm test
npm run check
```

- `typecheck`：类型。
- `lint`：除了常规规则，还会拦 `setTimeout`、`addEventListener`、手写 `<style>` 这类插件停用后撤不掉的写法。定时器在宿主部分用 `ctx.setTimeout`、`ctx.setInterval`，样式用 `import "./styles.css"`。
- `test`：跑 `tests/` 下的测试（2.3.0 起；删了示例测试、还没写自己的，就先跳过）。
- `check`：市场会拦下的问题（报错），和上架前该补的东西（告警，比如还没有截图、依赖有变化）。新项目会以 `ok with N warning(s)` 结束，这就是通过；只在自己电脑上用，告警可以不管。

不想要这个插件了，把开发登记去掉：

```bash
npx fuyu-plugin dev --clean
```

## 让 AI 来写

浮屿的 设置 → 关于 → 插件系统 里有「让 AI 帮你写」：写下想要的功能，点「复制提示词」，发给能运行命令的 AI 代理（Claude Code、Codex、Cursor 这类）。提示词会让它建项目、先读文档再写、跑上面三项检查，并在做完后告诉你插件读了什么、写了什么、连了哪些网址。

脚手架（2.1.0 起）生成的 `AGENTS.md` 写的是同一套规则：声明要和代码对得上、名字只用文档里有的、停用时要撤干净。多数 AI 编程代理打开项目时会自己读它。2.2.0 起它还带上全部服务和插槽的速查表，指向随 `fuyu-plugin` 装进 `node_modules/fuyu-plugin/docs/` 的这套文档（AI 不用联网也能查），并配一个 `CLAUDE.md` 和一份 Claude Code 的 skill（`.claude/skills/fuyu-plugin/`），写清从一句话需求到通过检查、能在 `preview` 里点开的步骤。2.2.0 之后，`AGENTS.md` 顶上的受管区块由 `fuyu-plugin dev` 和 `check` 跟着装的 SDK 更新，老项目也会补上，见[命令行](cli.md#agentsmd-里的受管区块)。

在自己的项目里直接说要什么也行：比如在新建的项目里对 AI 说「把它改成收起条上显示今天喝了几杯水，点开能加一杯」。2026-12 用 Claude 和 Gemini 各试了几个这样的题目，都一次做到 `check` 通过。

AI 写的插件和别的插件一样，有浮屿的全部权限。用之前看一眼它列出的那份清单。

## 下一步

- 在收起条上放一个小块、给消息加来源、加设置项：[服务、接缝与插槽参考](services-and-slots.md)。
- 用浮屿的服务（待办、剪贴板、计时、消息、翻译）：同一篇的「一、公开服务」，示例里的 `timers/v1` 就是一个。
- 清单的全部字段、联网要声明的 `fuyu.network`：[清单和安装包](package.md)。
- 命令行的其余命令（图标、截图、打包）：[命令行](cli.md)。
- 抄现成的写法：[官方插件的源码](../../plugins/v3/official)（天气、番茄钟、世界时钟、GitHub Issues）。
- 发到市场：[发布](publish.md)和[市场规则](market-rules.md)。
