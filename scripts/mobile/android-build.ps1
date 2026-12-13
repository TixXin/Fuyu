param([string]$Root = 'E:\fm', [string]$Task = 'assembleDebug', [string]$Cmake = '3.31.6', [switch]$Clean, [string]$Overlay)
$ErrorActionPreference = 'Continue'
$sdk = "$env:LOCALAPPDATA\Android\Sdk"
$env:ANDROID_HOME = $sdk
$env:ANDROID_SDK_ROOT = $sdk
$env:JAVA_HOME = "$env:LOCALAPPDATA\Android\jdk"
$env:Path = "$env:JAVA_HOME\bin;$sdk\platform-tools;$env:Path"
$env:CI = '1'
function Check($what) { if ($LASTEXITCODE -ne 0) { throw "$what failed: $LASTEXITCODE" } }

if (-not (Test-Path "$sdk\cmake\$Cmake")) {
  & "$sdk\cmdline-tools\latest\bin\android.exe" --no-metrics sdk install "cmake/$Cmake"; Check 'cmake install'
}
if (-not (Test-Path "$Root\.git")) {
  git clone --filter=blob:none --sparse --depth 1 https://github.com/TixXin/fuyu.git $Root; Check 'clone'
  git -C $Root sparse-checkout set src/mobile packages/mobile-client packages/jellyfish-pixel; Check 'sparse-checkout'
} else {
  git -C $Root fetch --depth 1 origin main; Check 'fetch'
  git -C $Root reset --hard FETCH_HEAD; Check 'reset'
}
git -C $Root clean -fdq -- src packages; Check 'clean'
git -C $Root log --oneline -1
if ($Overlay) { tar -xf $Overlay -C $Root; Check 'overlay' }

Set-Location "$Root\src\mobile"
if ($Clean) { foreach ($d in 'node_modules', 'android') { if (Test-Path $d) { cmd /c rmdir /s /q $d } } }
pnpm install --frozen-lockfile --config.node-linker=hoisted; Check 'pnpm install'
npx expo prebuild --platform android --no-install; Check 'prebuild'

Set-Location android
$props = Get-Content local.properties -ErrorAction SilentlyContinue | Where-Object { $_ -notmatch '^cmake\.dir=' }
$cmakeDir = "$sdk\cmake\$Cmake" -replace '\\', '/'
Set-Content local.properties (@($props) + "cmake.dir=$cmakeDir")
.\gradlew.bat $Task '-PreactNativeArchitectures=x86_64'; Check 'gradle'
Get-ChildItem -Recurse app\build\outputs\apk -Filter *.apk | Select-Object FullName, Length
