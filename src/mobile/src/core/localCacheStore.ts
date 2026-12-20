import { Directory, File, Paths } from "expo-file-system";
import { Platform } from "react-native";
import { CACHE_DIR_NAME, utf8ByteLength } from "./localCacheCrypto.ts";
import type { CacheFileBackend, CacheKeyBackend } from "./localCacheEngine.ts";
import { readJson, removeKey, writeJson } from "./storage.ts";

export const LOCAL_CACHE_SUPPORTED = Platform.OS !== "web";

function cacheRoot(): Directory {
  return new Directory(Paths.cache, CACHE_DIR_NAME);
}

function desktopDir(dirName: string): Directory {
  return new Directory(cacheRoot(), dirName);
}

function desktopFile(dirName: string, fileName: string): File {
  return new File(desktopDir(dirName), fileName);
}

const noopFiles: CacheFileBackend = {
  listDirs: async () => [],
  listFiles: async () => [],
  readText: async () => null,
  writeText: async () => 0,
  deleteFile: async () => undefined,
  deleteDir: async () => undefined,
  deleteRoot: async () => undefined,
};

const noopKeys: CacheKeyBackend = {
  read: async () => null,
  write: async () => undefined,
  remove: async () => undefined,
};

export const nativeCacheFiles: CacheFileBackend = LOCAL_CACHE_SUPPORTED
  ? {
      async listDirs() {
        try {
          const root = cacheRoot();
          if (!root.exists) return [];
          return root
            .list()
            .filter((entry): entry is Directory => entry instanceof Directory)
            .map((entry) => entry.name);
        } catch {
          return [];
        }
      },
      async listFiles(dirName) {
        try {
          const dir = desktopDir(dirName);
          if (!dir.exists) return [];
          return dir
            .list()
            .filter((entry): entry is File => entry instanceof File)
            .map((entry) => ({ name: entry.name, bytes: entry.size ?? 0 }));
        } catch {
          return [];
        }
      },
      async readText(dirName, fileName) {
        try {
          const file = desktopFile(dirName, fileName);
          return file.exists ? await file.text() : null;
        } catch {
          return null;
        }
      },
      async writeText(dirName, fileName, content) {
        const dir = desktopDir(dirName);
        if (!dir.exists) dir.create({ intermediates: true, idempotent: true });
        const file = new File(dir, fileName);
        if (!file.exists) file.create({ intermediates: true, overwrite: true });
        await file.write(content);
        return utf8ByteLength(content);
      },
      async deleteFile(dirName, fileName) {
        try {
          const file = desktopFile(dirName, fileName);
          if (file.exists) file.delete();
        } catch {
          return;
        }
      },
      async deleteDir(dirName) {
        try {
          const dir = desktopDir(dirName);
          if (dir.exists) dir.delete();
        } catch {
          return;
        }
      },
      async deleteRoot() {
        try {
          const root = cacheRoot();
          if (root.exists) root.delete();
        } catch {
          return;
        }
      },
    }
  : noopFiles;

export const nativeCacheKeys: CacheKeyBackend = LOCAL_CACHE_SUPPORTED
  ? {
      async read(key) {
        const value = await readJson<unknown>(key);
        return typeof value === "string" ? value : null;
      },
      async write(key, value) {
        await writeJson(key, value);
      },
      async remove(key) {
        await removeKey(key);
      },
    }
  : noopKeys;
