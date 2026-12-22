param(
  [string]$Root = 'E:\fm',
  [ValidateSet('both', 'apk', 'aab')][string]$Format = 'both',
  [string]$Abis = 'armeabi-v7a,arm64-v8a',
  [string]$Cmake = '3.31.6',
  [string]$Version = '',
  [int]$VersionCode = 0,
  [switch]$Clean,
  [string]$Overlay
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.IO.Compression.FileSystem
$sdk = "$env:LOCALAPPDATA\Android\Sdk"
$env:ANDROID_HOME = $sdk
$env:ANDROID_SDK_ROOT = $sdk
$env:JAVA_HOME = "$env:LOCALAPPDATA\Android\jdk"
$env:Path = "$env:JAVA_HOME\bin;$sdk\platform-tools;$env:Path"
$env:CI = '1'
$env:FUYU_STORE_BUILD = '1'
$minTargetSdk = 35

function Check($what) { if ($LASTEXITCODE -ne 0) { throw "$what failed: $LASTEXITCODE" } }

function Scan-Archive([string]$ArchivePath, [string]$Kind) {
  $forbiddenPattern = '(?i)(\.p8|\.p12|\.jks|\.keystore|\.pem|\.key|\.mobileprovision|(^|/)grant_secret[^/]*|(^|/)fcm\.json|service[-_]?account[^/]*\.json|(^|/)\.env(\.[^/]+)?|keystore\.properties)$'
  $intranetPattern = '(?i)\b(?:https?|wss?)://(?:127\.0\.0\.1|localhost|0\.0\.0\.0|10(?:\.\d{1,3}){3}|192\.168(?:\.\d{1,3}){2}|172\.(?:1[6-9]|2\d|3[01])(?:\.\d{1,3}){2}|100\.(?:6[4-9]|[7-9]\d|1[01]\d|12[0-7])(?:\.\d{1,3}){2}|[a-z0-9-]+\.local)(?::\d+)?\b'
  $zip = [System.IO.Compression.ZipFile]::OpenRead($ArchivePath)
  try {
    $hasArm64 = $false
    $hasArmv7 = $false
    $hasManifestMf = $false
    $hasV1Cert = $false
    foreach ($entry in $zip.Entries) {
      $full = $entry.FullName -replace '\\', '/'
      $leaf = [System.IO.Path]::GetFileName($full)
      if ($full -match '(^|/)lib/arm64-v8a/') { $hasArm64 = $true }
      if ($full -match '(^|/)lib/armeabi-v7a/') { $hasArmv7 = $true }
      if ($full -eq 'META-INF/MANIFEST.MF') { $hasManifestMf = $true }
      if ($full -match '(?i)^META-INF/[^/]+\.(?:RSA|DSA|EC)$') { $hasV1Cert = $true }
      if ($full -match '(?i)TestPushReceiver') { throw "$Kind 包含调试接收器: $full" }
      if ($leaf -and $leaf -ne 'google-services.json' -and $full -match $forbiddenPattern) {
        throw "$Kind 包含禁止打包的密钥或环境文件: $full"
      }
      if ($full -match '(?i)\.(json|properties|txt|xml|jsbundle|bundle)$' -and $entry.Length -gt 0 -and $entry.Length -lt 31457280) {
        $reader = New-Object System.IO.StreamReader($entry.Open())
        try {
          $content = $reader.ReadToEnd()
          if ($content -match $intranetPattern) {
            throw "$Kind 检测到本地/内网地址 ($full): $($Matches[0])"
          }
        } finally {
          $reader.Dispose()
        }
      }
    }
    if (-not $hasArm64) { throw "$Kind 缺少 64 位原生库 arm64-v8a" }
    if (-not $hasArmv7) { throw "$Kind 缺少 32 位原生库 armeabi-v7a" }
    if ($Kind -eq 'APK' -and (-not $hasManifestMf -or -not $hasV1Cert)) {
      throw 'APK 缺少 META-INF V1 (JAR) 签名证书文件（MANIFEST.MF / *.RSA）'
    }
  } finally {
    $zip.Dispose()
  }
}

$abiList = @($Abis -split ',' | ForEach-Object { $_.Trim() } | Where-Object { $_ })
foreach ($requiredAbi in @('arm64-v8a', 'armeabi-v7a')) {
  if ($abiList -notcontains $requiredAbi) {
    throw "正式包必须包含架构 $requiredAbi，当前 -Abis: $Abis"
  }
}

$keystore = $env:FUYU_ANDROID_KEYSTORE_PATH
$alias = $env:FUYU_ANDROID_KEY_ALIAS
$storePass = $env:FUYU_ANDROID_KEYSTORE_PASSWORD
$keyPass = $env:FUYU_ANDROID_KEY_PASSWORD
if ([string]::IsNullOrWhiteSpace($keystore) -or [string]::IsNullOrWhiteSpace($alias) -or [string]::IsNullOrEmpty($storePass) -or [string]::IsNullOrEmpty($keyPass)) {
  throw '缺少 Android 正式签名环境变量（FUYU_ANDROID_KEYSTORE_PATH / FUYU_ANDROID_KEY_ALIAS / FUYU_ANDROID_KEYSTORE_PASSWORD / FUYU_ANDROID_KEY_PASSWORD），已停止构建。'
}
if (-not (Test-Path $keystore)) {
  throw "找不到签名文件: $keystore"
}

if (-not (Test-Path "$sdk\cmake\$Cmake")) {
  & "$sdk\cmdline-tools\latest\bin\android.exe" --no-metrics sdk install "cmake/$Cmake"; Check 'cmake install'
}
if (-not (Test-Path "$Root\.git")) {
  git clone --filter=blob:none --sparse --depth 1 https://github.com/TixXin/fuyu.git $Root; Check 'clone'
} else {
  git -C $Root fetch --depth 1 origin main; Check 'fetch'
  git -C $Root reset --hard FETCH_HEAD; Check 'reset'
}
git -C $Root sparse-checkout set src/mobile packages/mobile-client packages/jellyfish-pixel; Check 'sparse-checkout'
git -C $Root clean -fdq -- src packages; Check 'clean'
git -C $Root log --oneline -1
if ($Overlay) { tar -xf $Overlay -C $Root; Check 'overlay' }

if (-not [string]::IsNullOrWhiteSpace($Version)) { $env:FUYU_MOBILE_VERSION = $Version }
if ($VersionCode -gt 0) { $env:FUYU_ANDROID_VERSION_CODE = "$VersionCode" }

Set-Location "$Root\src\mobile"
if ($Clean) { foreach ($d in 'node_modules', 'android') { if (Test-Path $d) { cmd /c rmdir /s /q $d } } }
pnpm install --frozen-lockfile --config.node-linker=hoisted; Check 'pnpm install'
npx expo prebuild --platform android --clean --no-install; Check 'prebuild'

$initFile = Join-Path ([System.IO.Path]::GetTempPath()) ("fuyu-sign-" + [guid]::NewGuid().ToString('N') + '.gradle')
$initScript = @'
allprojects {
  plugins.withId('com.android.application') {
    android {
      signingConfigs {
        release {
          storeFile file(System.getenv('FUYU_ANDROID_KEYSTORE_PATH'))
          storePassword System.getenv('FUYU_ANDROID_KEYSTORE_PASSWORD')
          keyAlias System.getenv('FUYU_ANDROID_KEY_ALIAS')
          keyPassword System.getenv('FUYU_ANDROID_KEY_PASSWORD')
          enableV1Signing = true
          enableV2Signing = true
          enableV3Signing = true
        }
      }
    }
    extensions.getByName('androidComponents').finalizeDsl { ext ->
      ext.buildTypes.getByName('release').signingConfig = ext.signingConfigs.getByName('release')
    }
  }
}
'@

try {
  [System.IO.File]::WriteAllText($initFile, $initScript, (New-Object System.Text.UTF8Encoding($false)))
  Set-Location android
  $props = Get-Content local.properties -ErrorAction SilentlyContinue | Where-Object { $_ -notmatch '^cmake\.dir=' }
  $cmakeDir = "$sdk\cmake\$Cmake" -replace '\\', '/'
  Set-Content local.properties (@($props) + "cmake.dir=$cmakeDir")

  $tasks = @()
  if ($Format -eq 'both' -or $Format -eq 'apk') { $tasks += 'assembleRelease' }
  if ($Format -eq 'both' -or $Format -eq 'aab') { $tasks += 'bundleRelease' }
  & .\gradlew.bat --init-script $initFile @tasks "-PreactNativeArchitectures=$Abis"; Check 'gradle release'

  $buildTools = Get-ChildItem "$sdk\build-tools" -Directory | Sort-Object Name -Descending | Select-Object -First 1
  $apksigner = if ($buildTools) { Join-Path $buildTools.FullName 'apksigner.bat' } else { '' }
  $aapt2 = if ($buildTools) { Join-Path $buildTools.FullName 'aapt2.exe' } else { '' }
  $zipalign = if ($buildTools) { Join-Path $buildTools.FullName 'zipalign.exe' } else { '' }

  $artifacts = @()
  if ($Format -eq 'both' -or $Format -eq 'apk') {
    $apk = Get-ChildItem -Recurse 'app\build\outputs\apk\release' -Filter '*.apk' | Select-Object -First 1
    if (-not $apk) { throw '找不到正式签名 APK 产物' }
    if (-not ($apksigner -and (Test-Path $apksigner))) { throw '找不到 Android SDK apksigner，无法校验 APK 签名方案' }
    if (-not ($aapt2 -and (Test-Path $aapt2))) { throw '找不到 Android SDK aapt2，无法校验 APK 清单与架构' }
    $certOut = (& $apksigner verify --min-sdk-version 21 --verbose --print-certs $apk.FullName | Out-String)
    Check 'apksigner verify'
    if ($certOut -notmatch 'Verified using v1 scheme \(JAR signing\):\s*true') { throw 'APK 缺少 V1 (JAR) 签名，部分国产 ROM 安装器会报缺乏开发者证书' }
    if ($certOut -notmatch 'Verified using v2 scheme \(APK Signature Scheme v2\):\s*true') { throw 'APK 缺少 V2 签名' }
    if ($certOut -notmatch 'Verified using v3 scheme \(APK Signature Scheme v3\):\s*true') { throw 'APK 缺少 V3 签名' }
    if ($certOut -match 'CN=Android Debug') { throw 'APK 使用了 Android Debug 证书签名' }
    Write-Output (($certOut -split "`r?`n" | Where-Object { $_ -and $_ -notmatch '^WARNING:' }) -join "`n")
    if ($zipalign -and (Test-Path $zipalign)) {
      & $zipalign -c -P 16 4 $apk.FullName | Out-Null
      Check 'zipalign -c -P 16 4'
    }
    $badging = (& $aapt2 dump badging $apk.FullName | Out-String)
    Check 'aapt2 dump badging'
    if ($badging -match 'application-debuggable') { throw 'APK 开启了 android:debuggable' }
    if ($badging -match '(?m)^testOnly\b') { throw 'APK 开启了 android:testOnly=true，普通用户无法安装' }
    $manifestXml = (& $aapt2 dump xmltree $apk.FullName --file AndroidManifest.xml | Out-String)
    Check 'aapt2 dump xmltree'
    if ($manifestXml -match 'android:testOnly\([^)]*\)=\(type 0x12\)0xffffffff|android:testOnly\([^)]*\)=true') {
      throw 'APK 开启了 android:testOnly=true，普通用户无法安装'
    }
    if ($manifestXml -notmatch 'android:networkSecurityConfig') { throw 'APK 缺少网络安全配置 android:networkSecurityConfig' }
    if ($manifestXml -match 'exp\+fuyu-mobile|expo-development-client') { throw 'APK 里有开发客户端的 scheme，不是商店包' }
    if ($badging -match "targetSdkVersion:'(\d+)'") {
      if ([int]$Matches[1] -lt $minTargetSdk) { throw "APK targetSdkVersion=$($Matches[1]) 低于 Google Play 最低要求 $minTargetSdk" }
    } else {
      throw '无法读取 APK targetSdkVersion'
    }
    if ($badging -notmatch 'arm64-v8a') { throw 'APK 缺少 64 位架构 arm64-v8a' }
    if ($badging -notmatch 'armeabi-v7a') { throw 'APK 缺少 32 位架构 armeabi-v7a' }
    Write-Output (($badging -split "`n" | Where-Object { $_ -match '^(package:|sdkVersion:|targetSdkVersion:|uses-permission:|native-code:)' }) -join "`n")
    Scan-Archive -ArchivePath $apk.FullName -Kind 'APK'
    $artifacts += $apk
  }
  if ($Format -eq 'both' -or $Format -eq 'aab') {
    $aab = Get-ChildItem -Recurse 'app\build\outputs\bundle\release' -Filter '*.aab' | Select-Object -First 1
    if (-not $aab) { throw '找不到正式签名 AAB 产物' }
    $jarOut = (& jarsigner -verify -certs $aab.FullName | Out-String)
    Check 'jarsigner verify'
    if ($jarOut -match 'CN=Android Debug') { throw 'AAB 使用了 Android Debug 证书签名' }
    Scan-Archive -ArchivePath $aab.FullName -Kind 'AAB'
    $artifacts += $aab
  }
  $artifacts | Select-Object FullName, Length
} finally {
  if (Test-Path $initFile) { Remove-Item -Force $initFile }
}
