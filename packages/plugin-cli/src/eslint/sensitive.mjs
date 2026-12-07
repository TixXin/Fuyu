import { HOME_ENV, HOME_ENV_PREFIXES, PROCESS_INTERNALS, SENSITIVE_CALLS, SENSITIVE_MESSAGES, STRING_CODE_CALLS, sensitiveModule } from "@fuyu/plugin-review/rules";
import { DOCS, objectName, propertyName, stringValue } from "./ast.mjs";

export const SENSITIVE_RULE = "review-sensitive";

function moduleKind(specifier) {
  if (typeof specifier !== "string") return null;
  const bare = specifier.startsWith("node:") ? specifier.slice("node:".length) : specifier;
  return sensitiveModule(bare.split("/")[0]);
}

function calleeKind(callee) {
  for (const [kind, rule] of Object.entries(SENSITIVE_CALLS)) {
    if (callee.type === "Identifier" && rule.names.includes(callee.name)) return kind;
    if (rule.member && rule.names.includes(propertyName(callee))) return kind;
    const last = callee.type === "SequenceExpression" ? callee.expressions.at(-1) : null;
    if (rule.indirect && last?.type === "Identifier" && rule.names.includes(last.name)) return kind;
  }
  return null;
}

function codeString(node) {
  if (node?.type === "TemplateLiteral" || stringValue(node) !== null) return true;
  return node?.type === "BinaryExpression" && node.operator === "+" && codeString(node.left);
}

function homeVariable(node) {
  if (node.object.type !== "MemberExpression" || objectName(node.object) !== "process" || propertyName(node.object) !== "env") return false;
  const name = propertyName(node);
  if (name === null) return false;
  return HOME_ENV.includes(name) || HOME_ENV_PREFIXES.some((prefix) => name.length > prefix.length && name.startsWith(prefix));
}

const messages = Object.fromEntries(Object.entries(SENSITIVE_MESSAGES).map(([kind, text]) => [kind, `${text} (review:sensitive, ${kind})`]));

export const sensitiveRule = {
  meta: {
    type: "suggestion",
    docs: { description: "Code the market review shows to a maintainer before a version is listed", url: `${DOCS}#${SENSITIVE_RULE}` },
    schema: [],
    messages,
  },
  create(context) {
    const report = (node, kind) => {
      if (kind) context.report({ node, messageId: kind });
    };
    const load = (node, source, nonliteral) => {
      const specifier = stringValue(source);
      report(node, specifier === null ? nonliteral : moduleKind(specifier));
    };
    const fromModule = (node) => {
      if (node.source) report(node.source, moduleKind(node.source.value));
    };
    return {
      ImportDeclaration: fromModule,
      ExportNamedDeclaration: fromModule,
      ExportAllDeclaration: fromModule,
      ImportExpression: (node) => load(node, node.source, "import-nonliteral"),
      NewExpression: (node) => report(node, calleeKind(node.callee)),
      CallExpression(node) {
        const { callee } = node;
        if (callee.type === "Identifier" && callee.name === "require") return load(node, node.arguments[0], "require-nonliteral");
        if (callee.type === "Identifier" && STRING_CODE_CALLS.includes(callee.name) && codeString(node.arguments[0])) return report(node, "eval");
        if (objectName(callee) === "process" && PROCESS_INTERNALS.includes(propertyName(callee))) return report(node, "native-binding");
        report(node, calleeKind(callee));
      },
      MemberExpression(node) {
        if (homeVariable(node)) report(node, "home-dir");
      },
    };
  },
};
