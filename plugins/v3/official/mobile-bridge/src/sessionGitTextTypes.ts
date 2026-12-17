const TEXT_EXTENSIONS = new Set([
  ".ts", ".tsx", ".mts", ".cts", ".js", ".jsx", ".mjs", ".cjs", ".vue", ".svelte", ".astro",
  ".py", ".pyi", ".rb", ".go", ".rs", ".java", ".kt", ".kts", ".scala", ".groovy", ".gradle",
  ".c", ".h", ".cc", ".cpp", ".cxx", ".hpp", ".hh", ".m", ".mm", ".cs", ".fs", ".swift",
  ".php", ".pl", ".pm", ".lua", ".r", ".jl", ".dart", ".ex", ".exs", ".erl", ".hs", ".clj",
  ".ml", ".zig", ".nim", ".sol", ".proto", ".graphql", ".gql", ".tf",
  ".sh", ".bash", ".zsh", ".fish", ".ps1", ".psm1", ".bat", ".cmd",
  ".html", ".htm", ".css", ".scss", ".sass", ".less", ".svg", ".xml", ".xsl",
  ".md", ".mdx", ".markdown", ".rst", ".adoc", ".txt", ".tex",
  ".json", ".jsonc", ".json5", ".yaml", ".yml", ".toml", ".csv", ".tsv", ".sql", ".diff", ".patch",
]);

const TEXT_NAMES = new Set([
  "makefile", "dockerfile", "readme", "license", "licence", "changelog", "authors", "contributing",
  "codeowners", "notice", "copying", "gemfile", "rakefile", "procfile", "jenkinsfile", "vagrantfile",
  "justfile", "brewfile", ".gitignore", ".gitattributes", ".dockerignore", ".editorconfig", ".npmignore",
  ".prettierrc", ".eslintrc", ".nvmrc", ".prettierignore", ".eslintignore",
]);

export function isUntrackedTextPath(relPath: string): boolean {
  const name = (relPath.split("/").pop() ?? "").toLowerCase();
  if (!name) return false;
  if (TEXT_NAMES.has(name)) return true;
  const dot = name.lastIndexOf(".");
  return dot > 0 && TEXT_EXTENSIONS.has(name.slice(dot));
}
