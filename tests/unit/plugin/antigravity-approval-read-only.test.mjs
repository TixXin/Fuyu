import assert from "node:assert/strict";
import { test } from "node:test";
import { isReadOnly, passesQuietly } from "../../../plugins/v3/official/antigravity-approval/src/policy.ts";

const raw = String.raw;

const EVERYDAY = [
  "ls", "ls -la src", "ls *.ts", "pwd", "cat README.md", raw`cat my\ file.txt`, "cat a.txt b.txt | wc -l", "head -n 20 a.txt", "tail -n 5 a.log",
  "wc -l src/*.ts", "echo done", "printf '%s\\n' hello", "which node", "ps aux | grep node", "du -sh .", "stat a.txt", "less -N a.txt",
  "git status", "git status --short --branch", "git -C /repo status", "git --no-pager log -5", "git log --oneline -20", "git log -p -- src/a.ts",
  "git log --format='%h %s' HEAD~3..HEAD", "git log @{u}..HEAD", "git diff", "git diff --stat HEAD~1", "git diff --cached -- src", "git show HEAD:README.md",
  "git blame -L 1,20 a.ts", "git rev-parse HEAD", "git ls-files src", "git describe --tags", "git remote", "git remote -v", "git remote show origin", "git remote get-url origin",
  "git --version", "rg foo src", "rg -n '$store' src", "rg -n 'a|b' -g '*.ts' src", "rg --files", "grep -rn foo src", "grep -E 'a|b' a.txt | sort | uniq -c",
  "find . -name '*.ts' -type f", raw`find . \( -name a -o -name b \)`, "sort -k2 -t, in.txt", "sort -rn a.txt", "tree -L 2 src", "date", "date +%s", "date -Iseconds", "date -u", "env",
  "sed -n 1,20p a.txt", "sed -n '10,$p' a.txt", "sed -n '/start/,/end/p' a.txt", "sed '/^$/d' a.txt", "sed 5q a.txt", "sed -E 's/(a|b)/new/gI' a.txt", "sed 's|/usr|/opt|g; s/we /they /' a.txt",
  "sed -n -e 1p -e '$p' a.txt", "sed -ne '3,5p' a.txt", "sed 's/[a-z]*$//' a.txt", "sed 's/[[:space:]]*$//' a.txt",
  "node --version", "node -v", "npm -v", "pnpm --version", "python3 --version", "python -V", "ruby --version", "cargo --version", "rustc -V", "go version", "java -version", "bash --version", "node --version && npm --version",
  "npm ls --depth 0", "npm view react version", "npm view @types/node versions --json", "pnpm why vite", "pnpm -C packages/a ls", "cargo tree --locked -d", "cargo --frozen tree", "cargo metadata --locked --no-deps --format-version 1",
  "gh pr view 12 --json title", "gh run list --limit 5", "docker ps -a", "docker logs web", "kubectl -n prod get pods -o wide", "kubectl get pods -ojson",
  "NO_COLOR=1 git status", "LC_ALL=C sort a.txt", "GIT_PAGER=cat git log -3", "PAGER= git log -3", "GIT_OPTIONAL_LOCKS=0 git status",
  "# list the files\nls", "ls # list the files", "ls\ngit status\n",
  "Get-ChildItem -Recurse src", "Get-Content a.txt | Select-Object -First 5", raw`Get-ChildItem C:\repo\src`, "Get-Process | Sort-Object CPU",
];

const ASKED = {
  "version flags on programs that do more than print a version": [
    "echo 'make' | sh -v", "echo 'make' | bash -v", "echo 'make' | zsh -v", "echo 'make' | python -v", "echo 'make' | python3 -v", "echo 'make' | ruby -v", "echo 'make' | node -v", "echo 'make' | perl -v", "echo 'make' | pwsh -v",
    "echo 'make' | bash --version", "echo 'make' | node --version", "cat a.sh |\nbash --version", "cat a.sh | # note\nnode --version", "sh -v", "bash -v", "python -v", "sh version", "bash version", "node version", "python version",
    "make version", "make -v version", "just version", "npx version", "npx --version", "npm run version", "npm version", "pnpm version", "yarn version", "cargo version x", "./tool --version", "tool --version", "task version", "sh -V", "NODE --Version",
  ],
  "sed scripts that write, run or read something else": [
    "sed -n '1w/tmp/x' a.txt", "sed -n '1w out.txt' a.txt", "sed -n w/tmp/x a.txt", "sed '1W/tmp/x' a.txt", "sed '1e' a.txt", "sed 1eid a.txt", "sed '1e make' a.txt", "sed '1r/tmp/x' a.txt", "sed '1R/tmp/x' a.txt",
    "sed s/a/b/w/tmp/x a.txt", "sed 's/a/b/gw out' a.txt", "sed s/a/make/e a.txt", "sed 's/a/make/ge' a.txt", "sed 's,a,b,w/tmp/x' a.txt", "sed '/a/w/tmp/x' a.txt", "sed '/a/{w/tmp/x\n}' a.txt", "sed -n 'p;w/tmp/x' a.txt", "sed -n 'p\nw/tmp/x' a.txt",
    "sed 's/[/]/p;s/x]/w out/' a.txt", "sed 's/[[:space:]/]/w out/' a.txt", "sed -n p a.txt -i", "sed -n p -i.bak a.txt", "sed -ni p a.txt", "sed --in-pl p a.txt", "sed -f a.sed b.txt", "sed --fil=a.sed b.txt", "sed -e p -e 'w/tmp/x' a.txt",
    "sed --expression=w/tmp/x a.txt", "sed -new/tmp/x a.txt", raw`sed 1\w/tmp/x a.txt`, "sed -n \"$S\" a.txt", "sed -n 1p *.txt", "sed", "sed '1{e' a.txt", "sed 'y/a/b/w x' a.txt",
  ],
  "git forms that write or steer git": [
    "git remote -v remove origin", "git remote --verbose set-url origin x", "git remote -v add o x", "git remote -v update", "git remote prune origin", "git remote rename a b", "git remote show ../other", "git remote set-head origin -a",
    "git branch", "git branch new", "git branch -D old", "git tag v1", "git tag -d v1", "git stash", "git stash drop", "git config user.name x", "git config core.pager x", "git worktree add ../x", "git notes add -m x", "git reflog expire --all",
    "git bisect run ./x", "git submodule foreach make", "git submodule update", "git -c core.pager=x log", "git -c alias.log=x log", "git --config-env=core.pager=X log", "git --exec-path=. status", "git --exec-path . status",
    "git diff --output=x", "git diff --output x", "git diff --outp=x", "git log --output=x", "git show --output=x", "git diff --ext-diff", "git diff --ext-d", "git log -p --ext-diff", "git STATUS", "git grep -Oid foo", "git log $ARGS", "git diff $'--output=x'",
    raw`git diff --out\put=x`, "git diff --{output=x,stat}", "git diff ${X:---output=x}", "git diff \"${X:---output=x}\"", "git fetch", "git archive -o x HEAD", "git status; git push",
  ],
  "files, clipboard and other tools": [
    "cargo tree", "cargo tree -d", "cargo metadata", "cargo tree --offline", "cargo tree --locked --config build.rustc=./x", "cargo +nightly tree --locked", "Get-Clipboard", "Get-Clipboard | Select-Object -First 1", "get-clipboard -raw", "gcb",
    "find . -exec make +", raw`find . -de\lete`, "find . -del'ete'", "find . $'-delete'", "find . ${X:--delete}", "find . -{delete,print}", "find * -name a", "find . -fls x",
    "sort -oout a.txt", "sort --outp=x a.txt", "sort -ro x a.txt", "sort.exe /O x a.txt", "sort --compress-prog=./x a.txt", "sort *.txt", "uniq -- -in out", raw`uniq in \
cat`, "date --se=x", "file --comp -m x", "tree -R -L 1 -H . src",
    "less '+!make' a.txt", "less --lesskey-content=x a.txt", "more '+!make' a.txt", "printf -v PATH /tmp/x; ls", "printf 'abc%n' PATH", "rg --pre=./x foo", "hostname -F x",
    "gh myext view", "gh auth status --show-token", "gh pr LIST", "gh pr view 1 --web", "npm view git+https://example.com/a.git", "npm view a/b", "npm ls --git=./x", "npm outdated --script-shell=./x", "yarn list", "yarn --version",
    "kubectl --kubeconfig x get pods", "kubectl get pods --kubeconfig=x", "kubectl get pods --server https://example.com", "kubectl get pods -s https://example.com", "docker -H tcp://example.com ps", "docker --config x ps", raw`ls \\example.com\share`, raw`Get-ChildItem '\\example.com\share'`,
  ],
  "environment prefixes": [
    "PATH=. ls", "PATH= ls", "PATH=cat ls", "HOME=/tmp/x git status", "XDG_CONFIG_HOME=/tmp/x git status", "GIT_EXTERNAL_DIFF=./x git diff", "GIT_SSH_COMMAND=x git remote show origin", "GIT_CONFIG_COUNT=1 git status", "GIT_PAGER=./x git log", "PAGER=x git log", "PAGER=1 git log",
    "LESSOPEN='|x' less a.txt", "LD_PRELOAD=./x.so ls", "DYLD_INSERT_LIBRARIES=x ls", "RUSTC=./x cargo tree --locked", "NODE_OPTIONS='-r ./x' node --version", "ANYTHING=1 ls", "RIPGREP_CONFIG_PATH=x rg foo", "BASH_ENV=x bash --version", "X=1", "IFS=x ls",
  ],
  "a reading command wrapped in or joined to something else": [
    "env ls", "env -S 'make'", "xargs ls", "ls | xargs rm", "find . | xargs -I{} make", "time ls", "nohup ls", "sudo ls", "sudo cat a", "doas ls", "command ls", "builtin echo a", "exec ls", "eval ls", "eval 'make'", "source a.sh", ". a.sh", "nice ls", "timeout 5 ls", "watch ls", "caffeinate ls",
    "ls $(make)", "ls `make`", "ls \"$(make)\"", "ls \"`make`\"", "ls <(make)", "ls =(make)", "ls\nmake", "ls\r\nmake", "ls;make", "ls||make", "ls|make", "ls & make", "ls&make", "ls &", "ls |& sh", "ls > x", "ls >> x", "ls 2> x", "ls >| x", "ls &> x", "cat < x", "cat <<E\nx\nE",
    "r'm' x", "'rm' x", "\"rm\" x", raw`r\m x`, "s\"h\" -v", "/bin/rm x", "/bin/sh -v", "./ls", "RM x", "rm.exe x", "SH.EXE -v", "ls.cmd", "cat.cmd a", "$X", "$X a", "${X} a", "(ls)", "{ ls; }", "! ls", "if ls; then make; fi", "ls() { make; }", "function ls { make; }", "alias ls=make",
  ],
  "text the shell and a plain reader would split differently": [
    "ls # 'a\nmake #'", "ls # it's\nmake '", "echo $'\\''; make; '", "echo $\"a\"", "echo @'\nit's\n'@; make; '", "echo @\"\na\n\"@", "echo --% ' \nmake '", raw`echo "\$(make)"`, "echo \"\\`make\\`\"",
    "echo ${X@P}", "echo \"${X:=y}\"", "echo $path[PATH=5]", "echo $[1+1]", "ls\u0000x", "ls\u00a0x", raw`ls \(make)`, raw`ls \\(make)`, raw`find . \(make\)`, "echo \"a\\\nb\"", "ls {a,b}", "gci | gi -Path {make}", "Get-ChildItem | Get-Item -Path {make}",
  ],
  "PowerShell ways to run something": [
    "& rm x", "& 'C:\\x.exe'", "&{make}", "iex 'make'", "Invoke-Expression 'make'", "'make' | iex", "echo make | Invoke-Expression", "Start-Process x", "saps x", "Invoke-Command { make }", "icm { make }", "powershell -c make", "pwsh -Command make", "powershell.exe -version 5", "cmd /c make",
    "Get-ChildItem | % { make }", "Get-ChildItem | ForEach-Object Delete", "Get-Content a | Set-Content b", "Get-Content a | Out-File b", "Get-Content a | Tee-Object b", "[IO.File]::Delete('x')", "$x.Delete()", "Set-Clipboard x", "Set-Alias ls rm; ls x", "$env:PATH='x'; ls", ". .\\a.ps1", "echo a`\nb",
  ],
};

test("everyday reading commands are never asked about", () => {
  for (const platform of ["darwin", "win32"]) assert.deepEqual(EVERYDAY.filter((command) => !isReadOnly(command, platform)), [], platform);
});

for (const [group, commands] of Object.entries(ASKED)) {
  test(`asked about: ${group}`, () => {
    const options = { skipReadOnly: true, allowPrefixes: [] };
    for (const platform of ["darwin", "win32"]) {
      assert.deepEqual(commands.filter((command) => isReadOnly(command, platform) || passesQuietly(command, options, platform)), [], platform);
    }
  });
}

test("short PowerShell aliases count only on Windows, where other systems have programs of the same name", () => {
  for (const command of ["gci src", "gc a.txt | select -First 5", "gp x", "sls foo a.txt", "gps | where Name -eq a", "Get-ChildItem | measure"]) {
    assert.equal(isReadOnly(command, "win32"), true, command);
    assert.equal(isReadOnly(command, "darwin"), false, command);
  }
  assert.equal(isReadOnly("sls deploy | compare a b", "linux"), false);
  assert.equal(isReadOnly("Get-ChildItem | gi -Path {make}", "win32"), false);
});

test("curly quotes and long dashes are asked about only on Windows, where PowerShell reads them as syntax", () => {
  for (const command of ["rg 'a\u2019; make; \u2018b'", "rg '\u201ca\u201d' src", "ls \u2013x"]) {
    assert.equal(isReadOnly(command, "win32"), false, command);
    assert.equal(isReadOnly(command, "darwin"), true, command);
  }
});

test("a credential location is asked about however it is spelled", () => {
  const options = { skipReadOnly: true, allowPrefixes: [] };
  for (const command of ["cat ~/.ssh/id_rsa", "cat ~/.s'sh'/id_rsa", raw`cat ~/.s\sh/id_rsa`, "cat ~/\".ssh\"/id_rsa", "cat ~/.s*/id_rsa", "cat ~/.ss?/config", "head $HOME/.a[w]s/credentials"]) {
    assert.equal(passesQuietly(command, options), false, command);
  }
  assert.equal(passesQuietly("cat ~/notes/*.md", options), true);
});

test("a command that starts the way the user allowed still passes with braces and variables in its arguments", () => {
  const options = { skipReadOnly: true, allowPrefixes: ["pnpm test"] };
  for (const command of ["pnpm test src/{a,b}", "pnpm test ${FILE:-all}", "pnpm test *.mjs && git status"]) assert.equal(passesQuietly(command, options), true, command);
  for (const command of ["pnpm test # 'a\nmake #'", "pnpm test $'\\''; make; '"]) assert.equal(passesQuietly(command, options), false, command);
});
