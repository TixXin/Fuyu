export const DOCS = "https://tixxin.github.io/Fuyu/ci";

export function stringValue(node) {
  if (node?.type === "Literal" && typeof node.value === "string") return node.value;
  if (node?.type === "TemplateLiteral" && node.expressions.length === 0) return node.quasis[0].value.cooked;
  return null;
}

export function propertyName(node) {
  if (node?.type !== "MemberExpression") return null;
  if (!node.computed && node.property.type === "Identifier") return node.property.name;
  return stringValue(node.property);
}

export function objectName(node) {
  return node?.type === "MemberExpression" && node.object.type === "Identifier" ? node.object.name : null;
}

export function memberMatches(node, members) {
  const property = propertyName(node);
  if (property === null) return false;
  const object = objectName(node);
  return members.some((entry) => entry.property === property && (entry.object === undefined || entry.object === object));
}

export function globalReferences(scope, names) {
  const wanted = new Set(names);
  const declared = scope.variables.filter((variable) => variable.defs.length === 0 && wanted.has(variable.name)).flatMap((variable) => variable.references);
  const unresolved = scope.through.filter((reference) => wanted.has(reference.identifier.name));
  return [...declared, ...unresolved].filter((reference) => reference.identifier.parent?.type !== "TSTypeQuery");
}
