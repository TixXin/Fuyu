const LOCAL = /^.+ is a link to .+, which does not exist$/;
const REMOTE = /([^\s;,]+) is a link to [^;\n]+?, which does not exist/g;

export const fileErrorText = (error: string, gone: string): string => (LOCAL.test(error) ? gone : error);

export const remoteErrorText = (error: string | null, gone: string): string | null =>
  error === null ? null : error.replace(REMOTE, (_, path: string) => `${path}: ${gone}`);
