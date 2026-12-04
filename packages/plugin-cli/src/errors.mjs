import { explainIssue } from "./issue-codes.mjs";

export class BuildError extends Error {
  constructor(message, issues = []) {
    super(message);
    this.name = "BuildError";
    this.issues = issues;
  }
}

export function formatIssue(issue) {
  const where = issue.file ? `${issue.file}${issue.line ? `:${issue.line}${issue.column ? `:${issue.column}` : ""}` : ""}: ` : issue.path ? `${issue.path}: ` : "";
  return `${where}${issue.message}${issue.code ? ` [${issue.code}]` : ""}`;
}

export function issuePrinter() {
  const explained = new Set();
  return (issue) => {
    const line = formatIssue(issue);
    const { fix, docs } = explainIssue(issue);
    if (!fix || explained.has(issue.code)) return line;
    explained.add(issue.code);
    return `${line}\n  fix: ${fix}\n  docs: ${docs}`;
  };
}
