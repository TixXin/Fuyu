import { File } from "expo-file-system";
import { useCallback, useRef, useState } from "react";
import { readPicture } from "../../core/clipboardSurface.ts";
import { fromBase64Url } from "../../core/client.ts";
import { errorCode } from "../../core/connection.ts";
import { fetchFile, transferError, type Abort, type FetchMethods, type Fetched } from "../../core/fileTransfer.ts";
import { cacheSink } from "../../core/phoneFiles.ts";
import { clipCall } from "./useClipboard.ts";

export type OriginalJob = { id: string; done: number; total: number };

const CLIP_FETCH: FetchMethods = { open: "imageOpen", chunk: "imageChunk", done: "imageDone" };
const OLD_DESKTOP = new Set(["NOT_DECLARED", "METHOD_NOT_FOUND", "UNKNOWN_METHOD"]);

const call = (method: string, params?: Record<string, unknown>) => clipCall<unknown>(method, params);

async function singleFrame(id: string): Promise<Fetched> {
  const picture = readPicture(await call("image", { id, size: "original" }));
  if (!picture) throw transferError("NOT_FOUND");
  const name = `clipboard.${picture.mime === "image/jpeg" ? "jpg" : "png"}`;
  const bytes = fromBase64Url(picture.data);
  const sink = await cacheSink(name);
  try {
    await sink.write(bytes);
    return { name, bytes: bytes.length, uri: await sink.finish() };
  } catch (error) {
    sink.abort();
    throw error;
  }
}

export async function originalBase64(fetched: Fetched): Promise<string> {
  return new File(fetched.uri).base64();
}

export function useOriginal() {
  const [job, setJob] = useState<OriginalJob | null>(null);
  const current = useRef<Abort | null>(null);

  const fetchOriginal = useCallback(async (id: string): Promise<Fetched> => {
    if (current.current) throw transferError("BUSY");
    const abort: Abort = { aborted: false };
    current.current = abort;
    setJob({ id, done: 0, total: 0 });
    let shown = -1;
    try {
      return await fetchFile(call, id, cacheSink, {
        abort,
        methods: CLIP_FETCH,
        onProgress: (done, total) => {
          const percent = total ? Math.floor((done * 100) / total) : 100;
          if (percent === shown) return;
          shown = percent;
          setJob({ id, done, total });
        },
      });
    } catch (error) {
      if (OLD_DESKTOP.has(errorCode(error)) && !abort.aborted) return singleFrame(id);
      throw error;
    } finally {
      current.current = null;
      setJob(null);
    }
  }, []);

  const cancel = useCallback(() => {
    if (current.current) current.current.aborted = true;
  }, []);

  return { job, fetchOriginal, cancel };
}
