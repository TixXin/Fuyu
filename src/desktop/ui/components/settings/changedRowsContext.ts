import { createContext, useContext } from "react";

const NONE: ReadonlySet<string> = new Set();

export const ChangedRowsContext = createContext<ReadonlySet<string>>(NONE);

export function useRowChanged(title: string, searchable: boolean): boolean {
  return useContext(ChangedRowsContext).has(title) && searchable;
}
