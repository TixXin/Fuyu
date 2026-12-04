import { CLEANUP_RULES } from "@fuyu/plugin-review/rules";
import { DOCS, globalReferences, memberMatches, propertyName, stringValue } from "./ast.mjs";

function cleanupRule(id, rule) {
  return {
    meta: {
      type: "problem",
      docs: { description: rule.message, url: `${DOCS}#${id}` },
      schema: [],
      messages: { unmanaged: rule.message },
    },
    create(context) {
      const report = (node) => context.report({ node, messageId: "unmanaged" });
      const visitors = {};
      if (rule.globals) {
        visitors.Program = (node) => {
          for (const reference of globalReferences(context.sourceCode.getScope(node), rule.globals)) report(reference.identifier);
        };
      }
      if (rule.members) {
        visitors.MemberExpression = (node) => {
          if (memberMatches(node, rule.members)) report(node);
        };
      }
      if (rule.createElement) {
        visitors.CallExpression = (node) => {
          const tag = stringValue(node.arguments[0]);
          if (propertyName(node.callee) === "createElement" && tag !== null && rule.createElement.includes(tag.toLowerCase())) report(node);
        };
      }
      if (rule.constructors) {
        visitors.NewExpression = (node) => {
          if (node.callee.type === "Identifier" && rule.constructors.includes(node.callee.name)) report(node);
        };
      }
      return visitors;
    },
  };
}

export const CLEANUP_RULE_NAMES = Object.freeze(Object.keys(CLEANUP_RULES));
export const cleanupRules = Object.fromEntries(Object.entries(CLEANUP_RULES).map(([id, rule]) => [id, cleanupRule(id, rule)]));
