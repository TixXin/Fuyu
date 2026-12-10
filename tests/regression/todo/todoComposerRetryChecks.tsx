import { act, StrictMode, useState } from "react";
import { createRoot } from "react-dom/client";
import { I18nProvider } from "../../../src/desktop/ui/i18n";
import { TodoIslandComposer } from "../../../src/desktop/ui/features/todos/island/TodoIslandComposer";
import type { AddTodoOptions } from "../../../src/desktop/ui/features/todos/types";
import { click, pickFiles, pngFile, settle } from "./todoIslandImageChecks";

type CheckFn = (condition: unknown, label: string) => void;

export async function runTodoComposerRetryChecks({ removedPaths, check }: { removedPaths: string[]; check: CheckFn }) {
  const answers: boolean[] = [];
  const added: (AddTodoOptions | undefined)[] = [];
  let latestDraft = "";

  function Harness() {
    const [draft, setDraft] = useState("补交发票");
    latestDraft = draft;
    return (
      <TodoIslandComposer
        draft={draft}
        draftDate={null}
        currentDate="2026-11-09"
        target=""
        projects={[]}
        onDraftChange={setDraft}
        onDraftDateChange={() => undefined}
        onPickTarget={() => undefined}
        onAddTodo={(_project, options) => {
          const accepted = answers.shift() ?? true;
          if (accepted) added.push(options);
          return accepted;
        }}
      />
    );
  }

  const host = document.createElement("div");
  document.body.append(host);
  const root = createRoot(host);
  const cells = () => host.querySelectorAll(".todo-note-images__cell").length;
  const submit = () =>
    act(async () => {
      host.querySelector<HTMLFormElement>(".todo-island__composer")!.requestSubmit();
    });
  try {
    await act(async () => {
      root.render(
        <StrictMode>
          <I18nProvider>
            <Harness />
          </I18nProvider>
        </StrictMode>,
      );
    });
    const picker = host.querySelector<HTMLInputElement>('.todo-island__composer input[type="file"]')!;
    await pickFiles(picker, [pngFile("invoice.png", 1700000300000)]);
    await settle(() => cells() === 1);
    const removedBefore = removedPaths.length;
    answers.push(false);
    await submit();
    check(
      added.length === 0 && cells() === 1 && latestDraft === "补交发票" && removedPaths.length === removedBefore,
      "添加待办没成功时，添加框留着草稿文字和图片，kept 文件不丢也不删",
    );
    await submit();
    const savedNote = added[0]?.note ?? "";
    check(
      added.length === 1 && savedNote.includes("](</kept/upload_") && cells() === 0 && removedPaths.length === removedBefore,
      "再提交一次成功后，留下的草稿图片随待办一起保存",
    );

    await pickFiles(picker, [pngFile("split-b.png", 1700000460000), pngFile("split-a.png", 1700000400000)]);
    await settle(() => cells() === 2);
    answers.push(false, true);
    await click(host.querySelector<HTMLElement>(".todo-note-images__split"));
    check(
      added.length === 2 && cells() === 1 && removedPaths.length === removedBefore,
      "拆分成多条待办时，没加上的那张图留在添加框里，不丢也不删",
    );

    await act(async () => {
      root.unmount();
    });
    await settle(() => removedPaths.length === removedBefore + 1);
    check(removedPaths.length === removedBefore + 1, "留下的草稿图片在添加框关掉时仍会清理");
  } finally {
    try {
      await act(async () => {
        root.unmount();
      });
    } catch {
      void 0;
    }
    host.remove();
  }
}
