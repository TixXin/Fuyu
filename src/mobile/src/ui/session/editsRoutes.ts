export const SESSION_EDITS_ROUTE = "/session-edits";
export const SESSION_EDIT_FILE_ROUTE = "/session-edit-file";
export const LEGACY_EDIT_ROUTES = { "/session-changes": SESSION_EDITS_ROUTE, "/session-diff": SESSION_EDIT_FILE_ROUTE } as const;
