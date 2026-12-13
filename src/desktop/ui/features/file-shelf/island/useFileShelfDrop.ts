import { useEffect, useRef, useState } from "react";
import { islandDropGateway } from "../../plugin-kernel/islandDropGateway.ts";
import type { FileShelfController } from "../useFileShelf";

type FileShelfDropOptions<Page extends string> = {
  enabled: boolean;
  expandOnDrop: boolean;
  mode: string;
  page: Page;
  isTucked: boolean;
  isPeeking: boolean;
  shelf: Pick<FileShelfController, "addPaths" | "isDraggingOut">;
  openIslandPage: (page: "shelf") => void;
  setPage: (page: Page) => void;
  collapseIsland: () => void;
  tuckIsland: () => void;
  minimizeToEdge: () => void;
};

export function useFileShelfDrop<Page extends string>(options: FileShelfDropOptions<Page>) {
  const [isDropping, setIsDropping] = useState(false);
  const latestRef = useRef(options);
  const restoreRef = useRef<(() => void) | null>(null);

  useEffect(() => {
    latestRef.current = options;
  });

  useEffect(() => {
    const unregister = islandDropGateway.registerShelf({
      enabled: options.enabled,
      expandOnDrop: options.expandOnDrop,
      isShelfOpen: () => latestRef.current.mode === "expanded" && latestRef.current.page === "shelf",
      isDraggingOut: () => latestRef.current.shelf.isDraggingOut(),
      setDropping: setIsDropping,
      openShelf: () => {
        const current = latestRef.current;
        if (current.mode === "expanded" && current.page === "shelf") return;
        const previousPage = current.page;
        restoreRef.current = current.isTucked
          ? current.tuckIsland
          : current.isPeeking
            ? current.minimizeToEdge
            : current.mode === "collapsed"
              ? current.collapseIsland
              : () => latestRef.current.setPage(previousPage);
        current.openIslandPage("shelf");
      },
      restoreShelf: () => {
        const restore = restoreRef.current;
        restoreRef.current = null;
        restore?.();
      },
      addPaths: (paths) => {
        restoreRef.current = null;
        void latestRef.current.shelf.addPaths([...paths]);
      },
    });
    return unregister;
  }, [options.enabled, options.expandOnDrop, options.mode, options.page]);

  return isDropping;
}
