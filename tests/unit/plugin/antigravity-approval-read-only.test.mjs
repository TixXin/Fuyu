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
  "git --version", "rg foo src", "rg -n '$store' src", "rg foo src/*.ts", "rg --files", "grep -rn foo src", "grep -rn foo --include=*.ts src", "grep -E \"a|b\" a.txt | sort | uniq -c",
  "find . -name '*.ts' -type f", raw`find . \( -name a -o -name b \)`, "sort -k2 -t, in.txt", "sort -rn a.txt", "tree -L 2 src", "date", "date +%s", "date -Iseconds", "date -u",
  "sed -n '1,20p' a.txt", "sed -n '10,$p' a.txt", "sed -n '/start/,/end/p' a.txt", "sed '/^$/d' a.txt", "sed 5q a.txt", "sed 's,/usr,/opt,g; s/we /they /' a.txt",
  "sed -n -e 1p -e '$p' a.txt", "sed -ne '3,5p' a.txt", "sed 's/[a-z]*$//' a.txt", "sed 's/[[:space:]]*$//' a.txt",
  "node --version", "node -v", "npm -v", "pnpm --version", "python3 --version", "python -V", "ruby --version", "cargo --version", "rustc -V", "go version", "java -version", "bash --version", "node --version && npm --version",
  "npm ls --depth 0", "npm view react version", "npm view @types/node versions --json", "pnpm why vite", "pnpm -C packages/a ls", "cargo tree --locked -d", "cargo --frozen tree", "cargo metadata --locked --no-deps --format-version 1",
  "gh pr view 12 --json title", "gh run list --limit 5", "docker ps -a", "docker logs web", "kubectl -n prod get pods -o wide", "kubectl get pods -ojson",
  "NO_COLOR=1 git status", "LC_ALL=C sort a.txt", "GIT_PAGER=cat git log -3", "PAGER= git log -3", "GIT_OPTIONAL_LOCKS=0 git status",
  "# list the files\nls", "ls # list the files", "ls\ngit status\n",
  "Get-ChildItem -Recurse src", "Get-Content a.txt | Select-Object -First 5", raw`Get-ChildItem C:\repo\src`, "Get-Process | Sort-Object CPU",
  "cd src && ls", "cd src/app && git status --short", "cd /repo && git log -3 | head", raw`cd C:\repo; ls`, "cd \"my app\" && rg foo", "cd .. && ls", "cd ~/work && git diff", "cd src; ls -la; cat a.txt", "Set-Location src; Get-ChildItem",
  "git status 2>&1", "git log -3 2>&1 | head -20", "ls src 2>&1 && pwd", "ls x || true",
  "git branch", "git branch -a", "git branch -vv", "git branch --show-current", "git branch --list main", "git branch --list main # current one", "git tag -l # all", "git branch -a --list \"feat/*\"", "cat ~/.gemini/GEMINI.md", "git tag", "git tag -l", "git tag -l \"v1.*\"", "git tag --list --sort=-creatordate", "git stash list", "git stash show stash@{0}", "git rev-list --count HEAD", "git ls-tree -r HEAD",
  "git cat-file -p HEAD", "git merge-base main HEAD", "git grep -n foo", "git reflog", "git reflog -5", "git reflog show main", "git worktree list", "git worktree list --porcelain", "git config --get user.name", "git config --global --get core.editor",
  "command -v node", "test -f a.txt && cat a.txt", "test -d src || ls", "[ -f a.txt ] && cat a.txt", "jq . package.json", "jq -r .version package.json", "cat a.json | jq -c \".items[0].name\"", "nl a.txt", "shasum -a 256 a.txt",
  "find . -name *.ts", "ps -ef", "ps aux", "ls \"$HOME/work\"", "find \"$HOME/work\" -name a.txt", "git diff \"$PWD/src\"", "cat .env.example", "gh run list -w ci.yml", "gh pr view $N", "rg foo src/*.ts 2>&1",
];

const EVERYDAY_OUTSIDE_WINDOWS = [
  "rg -n 'a|b' -g '*.ts' src", "grep -E 'a|b' a.txt | sort | uniq -c", "sed -E 's/(a|b)/new/gI' a.txt", "sed 's|/usr|/opt|g; s/we /they /' a.txt", "sed -n 1,20p a.txt", "gh pr list --jq '.[] | .title'", "jq '.a | .b' a.json",
  "ls x 2>/dev/null", "cat a.txt 2>/dev/null | head -5", "cd src && ls 2>/dev/null", "find . -name '*.ts' 2>/dev/null | wc -l", "git status; git branch",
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
    "git branch new", "git branch new # --list", "git tag v1 # -l", "git tag v1 #--list", "git branch -v new", "git branch -l new", "git branch --list a -D", "git branch --list -- a", "git branch --list -*", "git branch -D old", "git branch -m a b", "git branch -u origin/a", "git branch --edit-description", "git tag v1", "git tag -a v1 -m x", "git tag -l -d v1", "git tag -d v1", "git stash", "git stash drop", "git config user.name x", "git config core.pager x", "git config --get user.name --unset x", "git config --get http.https://example.com/.extraheader", "git config -f x --get a.b", "git config -l", "git worktree add ../x", "git worktree prune", "git worktree remove x", "git notes add -m x", "git reflog expire --all", "git reflog -5 delete x", "git reflog drop --all", "git stash list --output=x", "git stash push", "git stash clear", "git cat-file --textconv HEAD:a", "git grep -O foo", "git grep --open=make foo", "git grep -nO foo", "git rev-list --output=x HEAD",
    "git bisect run ./x", "git submodule foreach make", "git submodule update", "git -c core.pager=x log", "git -c alias.log=x log", "git --config-env=core.pager=X log", "git --exec-path=. status", "git --exec-path . status",
    "git diff --output=x", "git diff --output x", "git diff --outp=x", "git log --output=x", "git show --output=x", "git diff --ext-diff", "git diff --ext-d", "git log -p --ext-diff", "git STATUS", "git grep -Oid foo", "git log $ARGS", "git diff $'--output=x'",
    raw`git diff --out\put=x`, "git diff --{output=x,stat}", "git diff ${X:---output=x}", "git diff \"${X:---output=x}\"", "git fetch", "git archive -o x HEAD", "git status; git push",
  ],
  "arguments a shell can split or fill in": [
    "find .$IFS-delete", "find .${IFS}-delete", "sort a.txt$IFS-ox", "git log main$IFS--output=x", "git diff a${IFS}--output=x", "uniq a$IFS''b", "rg foo src$X", "gh auth status x$IFS--show-token", "gh pr view 1${IFS}-w", "uniq package*.json", "uniq a?", "find . -del*", "sort x -[o]*", "tree . -[o]*", "git diff --out*", "sed s/* a.txt", "date 0*", "test -f a*",
    "cat a 2>x", "ls 2>/dev/nul", "ls 2>/dev/null/x", "ls 2>&1x", "ls x2>/dev/null", "ls 1>/dev/null", "ls 2>>/dev/null", "ls 2> /dev/null", "ls >&2", raw`ls a\ 2>/dev/null`,
  ],
  "separators only some shells see": [
    raw`find . \; cat -delete`, raw`find . \| cat -delete`, raw`find . \&& cat -delete`, raw`find . \|| cat -delete`, raw`sort a \; cat -o x`, raw`git diff a \; cat --output=x`, "find .\rcat -delete", "sort a\rcat -o x", "ls\rpwd", "ls a\\",
    raw`echo 'a\'' ; make ; echo "'" '"'`,
  ],
  "changing folder to somewhere unclear": ["cd $X && ls", "cd $(make) && ls", "cd - && ls", "cd src* && ls", "cd a b && ls", "cd src && make", "cd src & ls", "cd \"$X\" && ls", raw`cd \\example.com\share && ls`, "cd -P src && ls", "cd +1 && ls"],
  "checks that evaluate what they are given": [
    "test -v 'a[$(make)]'", "test 'a[$(make)]' -eq 1", "[ 'a[0]' -eq 1 ]", "[ -v a ]", "test a -gt b", "[ -f a", "command make", "command -p ls", "command -pv ls", "jq -f a.jq b.json", "jq -L lib . a.json", "jq -i . a.json", "jq --in-place . a.json", "jq env a.json", "jq -n '$ENV.X'", "gh pr list --jq '$ENV.X'", "gh pr list --jq \"env\"",
  ],
  "places that hold passwords and keys": [
    "env", "printenv", "printenv TOKEN", "cat .env", "cat app/.env.local", "cat ./.env", "cat .envrc", "git show HEAD:.env", "cat ~/.netrc", "cat _netrc", "cat ~/.npmrc", "cat .npmrc", "cat ~/.git-credentials", "kubectl get secrets", "kubectl get secret web -o yaml", "kubectl get pods,secrets", "kubectl describe secret/web",
    "kubectl get --raw /api/v1/secrets", "kubectl get -f https://example.com/a.yaml", "kubectl get pods --cache-dir=x", "gci env:", "Get-ChildItem Env:", "ps eww", "ps -E", "cd ~ && cat .ssh/id_rsa", "cd ~/.ssh && cat id_rsa", "cd /etc && cat hosts", "echo $GITHUB_TOKEN", "echo \"$env:API_KEY\"", "cat .en*",
    "cat ~/.gemini/config/plugins/fuyu-antigravity-approval/relay.json", "cd ~/.gemini/config/plugins && cat x/relay.json",
    "cat ~/.gemini/config/plugins/fuyu-anti*/rel*", "grep -r key ~/.gemini/config/plugins", "rg key ~/.gemini", "rg key ~/.gemini/config/", "cat ~/.gemini/con*/plugins/a/b", "rg key \"$HOME/.gemini\"", raw`type C:\Users\a\.gemini\config\plugins\x\a.json`,
  ],
  "files, clipboard and other tools": [
    "cargo tree", "cargo tree # --locked", "cargo tree -d", "cargo metadata", "cargo tree --offline", "cargo tree --locked --config build.rustc=./x", "cargo +nightly tree --locked", "Get-Clipboard", "Get-Clipboard | Select-Object -First 1", "get-clipboard -raw", "gcb",
    "find . -exec make +", raw`find . -de\lete`, "find . -del'ete'", "find . $'-delete'", "find . ${X:--delete}", "find . -{delete,print}", "find * -name a", "find . -fls x",
    "sort -oout a.txt", "sort --outp=x a.txt", "sort -ro x a.txt", "sort.exe /O x a.txt", "sort --compress-prog=./x a.txt", "sort *.txt", "uniq -- -in out", raw`uniq in \
cat`, "date --se=x", "file --comp -m x", "tree -R -L 1 -H . src",
    "less '+!make' a.txt", "less --lesskey-content=x a.txt", "more '+!make' a.txt", "printf -v PATH /tmp/x; ls", "printf 'abc%n' PATH", "rg --pre=./x foo", "hostname -F x",
    "gh myext view", "gh auth status --show-token", "gh pr LIST", "gh pr view 1 --web", "gh pr view 1 -w", "gh repo view -w", "gh pr view 1 -cw", "gh pr list -*", "gh pr view a*", "gh pr list *", "npm view git+https://example.com/a.git", "npm view a/b", "npm ls --git=./x", "npm outdated --script-shell=./x", "yarn list", "yarn --version",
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
  assert.deepEqual(EVERYDAY_OUTSIDE_WINDOWS.filter((command) => !isReadOnly(command, "darwin")), []);
});

test("history marks are asked about where a shell could fill them in", () => {
  for (const command of ["echo \"!!\"", "ls !$", "ls !make", raw`ls \\!make`]) assert.equal(isReadOnly(command, "darwin"), false, command);
  for (const command of ["rg -g '!dist' foo", "echo \"done!\"", "find . ! -name a"]) assert.equal(isReadOnly(command, "darwin"), true, command);
});

test("on Windows, text only some of its shells read as one piece is asked about", () => {
  for (const command of ["echo 'a & make'", "echo 'a | make'", "echo 'a > b'", "echo 'a\" & make \"'", "git diff 'x --output=y'", "find . 'x -delete y'", "uniq ; ;", "uniq a ;\nuniq a ; b", "git diff a; cat --output=x", "sort a; cat -o x", "git diff x,--output=y", "uniq a,b", "git diff --out^put=x", "echo ^\"a & make\"", "echo \"%X:~0,1%\"", "echo \"a\nb\"", "ls x 2>/dev/null", raw`sort.exe /Oout.txt a.txt`, "sort.exe a.txt /o/b"]) {
    assert.equal(isReadOnly(command, "win32"), false, command);
  }
});

test("on Windows, text that goes on right after a closing quote is asked about", () => {
  const joined = ["git log \"HEAD\"--output=x", "git log 'HEAD'--output=x", "git show \"HEAD\"--ext-diff", "sort.exe \"a\"/o \"b\"", "uniq \"a\"b", "find . -name \"x\"-delete", "rg \"foo\"--pre=x .", "gh pr view \"1\"--web", "git log \"a\"\" --output=x\"", "git log \"\"--output=x", "git log a\"b\"\" --output=x\"", "uniq \"a\",b"];
  for (const command of joined) assert.equal(isReadOnly(command, "win32"), false, command);
  for (const command of ["git log --format=\"%h %s\" -3", "rg \"foo\" src; ls", "cat \"a b.txt\"|sort", "cat \"a.txt\"\r\nls"]) assert.equal(isReadOnly(command, "win32"), true, command);
  assert.equal(isReadOnly("ls \"$HOME\"/work", "darwin"), true);
});

test("on Windows, names cmd fills in are asked about in any case and from two letters on", () => {
  for (const command of ["dir %cd%", "dir %CD%", "echo %path%", "echo %cmdcmdline%", "dir \"a&b\" %CmdCmdLine%", "dir %ProgramFiles(x86)%", "echo %h%cd%", "dir %=C:%", "dir \"a\" %=c:%"]) assert.equal(isReadOnly(command, "win32"), false, command);
  for (const command of ["git log --format=\"%h %s\"", "git log --format=%h%n%s", "date \"+%Y%m%d\""]) assert.equal(isReadOnly(command, "win32"), true, command);
  assert.equal(isReadOnly("dir %cd%", "darwin"), true);
});

test("on Windows, patterns a program fills in by itself are asked about when they could turn into an option", () => {
  for (const command of ["sort x ^-[o]*", "sort x '-[o]*'", "sort x \"-[o]*\"", "find . '-del*'", "find . -name '*'", "uniq 'a*'"]) assert.equal(isReadOnly(command, "win32"), false, command);
  for (const command of ["find . -name '*test*'", "find . -path \"*/src/*\"", "rg \"[a-z]+\" src", "find . -name '*.ts'"]) assert.equal(isReadOnly(command, "win32"), true, command);
});

test("a carriage return is asked about outside Windows, where it stays part of the word", () => {
  for (const command of ["uniq a \r\n", "ls\r\npwd", "ls\r", "ls 'a\r\n'"]) assert.equal(isReadOnly(command, "darwin"), false, JSON.stringify(command));
  assert.equal(isReadOnly("ls\r\npwd\r\n", "win32"), true);
  assert.equal(isReadOnly("uniq a \r\n", "win32"), false);
});

for (const [group, commands] of Object.entries(ASKED)) {
  test(`asked about: ${group}`, () => {
    const options = { skipReadOnly: true, allowPrefixes: [] };
    for (const platform of ["darwin", "win32"]) {
      assert.deepEqual(commands.filter((command) => passesQuietly(command, options, platform)), [], platform);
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
