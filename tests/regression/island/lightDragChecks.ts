import { act } from "react";

type Helpers = {
  check: (condition: unknown, label: string) => void;
  bar: () => HTMLElement;
  seen: () => { drags: number; opens: number };
};

const press = (target: HTMLElement, movedBy: number, detail: number, clicked = target) => act(async () => {
  const at = (x: number) => ({ bubbles: true, button: 0, pointerId: 1, clientX: x, clientY: 10, screenX: x, screenY: 10 });
  target.dispatchEvent(new PointerEvent("pointerdown", at(20)));
  target.dispatchEvent(new PointerEvent("pointermove", at(20 + movedBy)));
  target.dispatchEvent(new PointerEvent("pointerup", at(20 + movedBy)));
  clicked.dispatchEvent(new MouseEvent("click", { ...at(20 + movedBy), detail }));
});

export async function checkLightDrag({ check, bar, seen }: Helpers, selector: string, name: string) {
  const did = async (target: HTMLElement, movedBy: number, detail = 1, clicked = target) => {
    const before = seen();
    await press(target, movedBy, detail, clicked);
    const after = seen();
    return `拖 ${after.drags - before.drags} 次，打开 ${after.opens - before.opens} 次`;
  };
  const light = () => bar().querySelector<HTMLElement>(selector)!;
  const dragged = await did(light(), 30);
  check(dragged === "拖 1 次，打开 0 次", `按住${name}能拖岛，松手不打开面板（${dragged}）`);
  const blank = await did(bar(), 0);
  check(blank === "拖 0 次，打开 1 次", `拖过${name}之后，点空白处照常打开（${blank}）`);
  const clicked = await did(light(), 2);
  check(clicked === "拖 0 次，打开 1 次", `点一下${name}照常打开，手抖 2 像素不算拖（${clicked}）`);
  const handle = bar().querySelector<HTMLElement>(".island__open-button") ?? light();
  const quick = await did(handle, 30, 0);
  check(quick === "拖 1 次，打开 0 次", `拖完系统补的那次点击不带次数时，也不打开面板（${quick}）`);
  const opens = seen().opens;
  await act(async () => {
    handle.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    handle.dispatchEvent(new MouseEvent("click", { bubbles: true, detail: 0 }));
  });
  check(seen().opens === opens + 1, "拖过之后按回车照常打开");
  const outer = bar().closest<HTMLElement>(".island")!;
  for (const [landed, where] of [[outer, "外圈"], [bar(), "整条"]] as const) {
    const slipped = await did(handle, 30, 1, landed);
    check(slipped === "拖 1 次，打开 0 次", `拖的时候岛在鼠标下面移开、点击落在${where}上，也不打开面板（${slipped}）`);
  }
  const outerClick = await did(outer, 0);
  check(outerClick === "拖 0 次，打开 1 次", `没拖过时点外圈照常打开（${outerClick}）`);
}
