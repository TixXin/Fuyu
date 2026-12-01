import { act } from "react";

export async function unfoldSettingsSidebar(root: ParentNode = document) {
  for (const folder of [...root.querySelectorAll<HTMLButtonElement>(".settings-sidebar__folder[aria-expanded='false']")]) {
    await act(async () => { folder.click(); });
  }
}
