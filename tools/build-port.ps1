<#
.SYNOPSIS
Builds the windowed port on Windows for the game a profile describes.

.DESCRIPTION
Recompiles the dump's RPX, builds the module DLL with Clang and the patched
Cemu host with MSVC, and collects both under build-port\package.

Needs Visual Studio C++ build tools, LLVM, CMake, Ninja and Git on the
machine, VCPKG_ROOT pointing at a vcpkg checkout, VULKAN_SDK set by the Vulkan
SDK installer, and extern\Cemu checked out at the commit tools/prepare-cemu.sh
pins.

.EXAMPLE
tools\build-port.ps1 -Config configs\nintendoland.toml -Game C:\dumps\NintendoLand
#>
param(
    [Parameter(Mandatory)][string]$Config,
    [Parameter(Mandatory)][string]$Game
)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

function Invoke-Tool {
    param([string]$Exe, [string[]]$Arguments)
    & $Exe @Arguments
    if ($LASTEXITCODE -ne 0) {
        throw "$Exe failed with exit code $LASTEXITCODE"
    }
}

function Import-MsvcEnvironment {
    $installer = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer'
    $vs = & (Join-Path $installer 'vswhere.exe') -latest -products * `
        -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
    if (-not $vs) { throw 'Visual Studio C++ build tools not found' }
    # vcvars64.bat calls vswhere by bare name.
    $env:PATH = "$installer;$env:PATH"
    $vcvars = Join-Path $vs 'VC\Auxiliary\Build\vcvars64.bat'
    cmd /c "`"$vcvars`" >nul && set" | ForEach-Object {
        if ($_ -match '^([^=]+)=(.*)$') { Set-Item "env:$($Matches[1])" $Matches[2] }
    }
}

function Find-Llvm {
    $onPath = Get-Command clang++ -ErrorAction SilentlyContinue
    if ($onPath) { return Split-Path -Parent $onPath.Source }
    $default = Join-Path $env:ProgramFiles 'LLVM\bin'
    if (Test-Path (Join-Path $default 'clang++.exe')) { return $default }
    throw 'clang++ not found; install LLVM or add its bin folder to PATH'
}

# Git for Windows has the bash the helper scripts run in. Its git.exe is in
# cmd, or in mingw64\bin when this script is started from Git Bash.
function Find-GitBash {
    $folder = Split-Path -Parent (Get-Command git).Source
    while ($folder) {
        $bash = Join-Path $folder 'bin\bash.exe'
        if (Test-Path $bash) { return $bash }
        $folder = Split-Path -Parent $folder
    }
    throw 'bash.exe not found beside git; install Git for Windows'
}

# CMake reads a backslash in a -D value as the start of an escape.
function ConvertTo-CMakePath {
    param([string]$Path)
    return $Path -replace '\\', '/'
}

# The profile parser lives in the C++ tools; this only needs a few scalars.
function Get-ProfileValue {
    param([string]$Text, [string]$Key)
    if ($Text -match "(?m)^\s*$Key\s*=\s*`"?([^`"#\r\n]+?)`"?\s*(#.*)?$") { return $Matches[1] }
    return $null
}

$root = Split-Path -Parent $PSScriptRoot
$Config = (Resolve-Path $Config).Path
$Game = (Resolve-Path $Game).Path
$rpx = @(Get-ChildItem (Join-Path $Game 'code') -Filter *.rpx)
if ($rpx.Count -ne 1) { throw "expected exactly one .rpx under $Game\code" }
foreach ($name in 'VCPKG_ROOT', 'VULKAN_SDK') {
    if (-not (Test-Path "env:$name")) { throw "$name is not set" }
}
# Kept in a variable because the Visual Studio environment replaces VCPKG_ROOT
# with the copy bundled in the build tools.
$vcpkgRoot = $env:VCPKG_ROOT

$profileText = Get-Content $Config -Raw
$titleId = Get-ProfileValue $profileText 'title_id'
if (-not $titleId) { throw 'the profile must pin [target] title_id for a port build' }
$titleVersion = Get-ProfileValue $profileText 'title_version'
if (-not $titleVersion) { $titleVersion = '0' }
$projectName = Get-ProfileValue $profileText 'project_name'
$fullscreen = if ((Get-ProfileValue $profileText 'fullscreen') -eq 'false') { 'OFF' } else { 'ON' }
$gamepadWindow = if ((Get-ProfileValue $profileText 'gamepad_window') -eq 'true') { 'ON' } else { 'OFF' }
$gamepadAndRemotes =
    if ((Get-ProfileValue $profileText 'controllers') -eq 'gamepad-and-remotes') { 'ON' } else { 'OFF' }
$rustCore = (Get-ProfileValue $profileText 'rust_core') -eq 'true'

$build = Join-Path $root 'build-port'
$generated = Join-Path $build 'generated'
$package = Join-Path $build 'package'
$vcpkg = Join-Path $vcpkgRoot 'vcpkg.exe'
$installed = Join-Path $vcpkgRoot 'installed\x64-windows'

Import-MsvcEnvironment
$env:VCPKG_ROOT = $vcpkgRoot
$env:VCPKG_DISABLE_METRICS = '1'
Invoke-Tool $vcpkg @('install', 'openssl', 'zlib', 'pkgconf', 'sdl3', '--triplet', 'x64-windows')

# The Vulkan SDK ships shaderc without a pkg-config file. The variable is not
# called prefix because pkgconf rewrites that one from the file's location.
$pkgconfig = Join-Path $build 'pkgconfig'
New-Item -ItemType Directory -Force $pkgconfig | Out-Null
$sdk = ConvertTo-CMakePath $env:VULKAN_SDK
Set-Content (Join-Path $pkgconfig 'shaderc.pc') -Encoding ascii -Value @"
sdk=$sdk
Name: shaderc
Description: shaderc from the Vulkan SDK
Version: 0
Libs: -L`${sdk}/Lib -lshaderc_shared
Cflags: -I`${sdk}/Include
"@
$env:PKG_CONFIG_PATH = $pkgconfig

$llvm = ConvertTo-CMakePath (Find-Llvm)
$clang = @(
    '-G', 'Ninja', '-DCMAKE_BUILD_TYPE=Release',
    "-DCMAKE_C_COMPILER=$llvm/clang.exe", "-DCMAKE_CXX_COMPILER=$llvm/clang++.exe",
    "-DCMAKE_TOOLCHAIN_FILE=$(ConvertTo-CMakePath $vcpkgRoot)/scripts/buildsystems/vcpkg.cmake",
    '-DVCPKG_TARGET_TRIPLET=x64-windows',
    "-DPKG_CONFIG_EXECUTABLE=$(ConvertTo-CMakePath $installed)/tools/pkgconf/pkgconf.exe"
)
if ($rustCore) { $clang += '-DNWIIU_NL_CORE=ON' }
Invoke-Tool cmake (@('-S', $root, '-B', "$build\tools") + $clang)
Invoke-Tool cmake @('--build', "$build\tools", '--target', 'nwiiu-recompile')

$summary = & "$build\tools\nWiiURecomp\nwiiu-recompile.exe" --config $Config $rpx[0].FullName $generated
if ($LASTEXITCODE -ne 0) { throw 'nwiiu-recompile failed' }
$summary
$prefix = ($summary | Select-String '^Targets: (.+)-native,').Matches[0].Groups[1].Value

Invoke-Tool cmake (@('-S', $root, '-B', "$build\recomp",
        "-DNWIIU_GENERATED_PROGRAM=$(ConvertTo-CMakePath $generated)",
        "-DNWIIU_GENERATED_PREFIX=$prefix") + $clang)
Invoke-Tool cmake @('--build', "$build\recomp", '--target', "$prefix-module")

$bash = Find-GitBash
Invoke-Tool $bash @("$root\tools\prepare-cemu.sh")
Invoke-Tool cmake @(
    '-G', 'Ninja', '-S', "$root\extern\Cemu", '-B', "$build\cemu",
    '-DCMAKE_BUILD_TYPE=Release', '-DCMAKE_C_COMPILER=cl', '-DCMAKE_CXX_COMPILER=cl',
    '-DNWIIU_WWHD_PORT=ON',
    "-DNWIIU_RECOMP_INCLUDE=$(ConvertTo-CMakePath $root)/nWiiURecomp/include",
    "-DNWIIU_PORT_PREFIX=$prefix", "-DNWIIU_PORT_TITLE_ID=$titleId",
    "-DNWIIU_PORT_TITLE_VERSION=$titleVersion", "-DNWIIU_PORT_RPX=$($rpx[0].Name)",
    "-DNWIIU_PORT_NAME=$projectName Recompiled",
    "-DNWIIU_PORT_WINDOW_TITLE=$projectName - Recompiled",
    "-DNWIIU_PORT_FULLSCREEN=$fullscreen", "-DNWIIU_PORT_GAMEPAD_WINDOW=$gamepadWindow",
    "-DNWIIU_PORT_GAMEPAD_AND_REMOTES=$gamepadAndRemotes",
    # Keeps vcpkg's build paths short; some of its ports fail near MAX_PATH.
    "-DVCPKG_INSTALL_OPTIONS=--x-buildtrees-root=$(ConvertTo-CMakePath $build)/vbt",
    '-DENABLE_OPENGL=OFF', '-DENABLE_VULKAN=ON', '-DENABLE_DISCORD_RPC=OFF',
    '-DENABLE_HIDAPI=OFF', '-DENABLE_LIBUSB=OFF', '-DENABLE_SDL=ON', '-DENABLE_CUBEB=ON'
)
Invoke-Tool cmake @('--build', "$build\cemu", '--target', 'CemuBin', 'wwhd_port_test')

if (Test-Path $package) {
    # Unlink the junction first: a recursive delete would follow it into the dump.
    $link = Join-Path $package 'game'
    if (Test-Path $link) { [System.IO.Directory]::Delete($link) }
    # Settings, saves and caches live in portable and outlast a rebuild.
    Get-ChildItem $package -Force | Where-Object Name -ne 'portable' |
        Remove-Item -Recurse -Force
}
New-Item -ItemType Directory -Force "$package\THIRD_PARTY_LICENSES" | Out-Null
# Without this folder the host keeps its data in the user's Cemu profile.
New-Item -ItemType Directory -Force "$package\portable" | Out-Null
Copy-Item "$build\cemu\bin\$prefix-recompiled.exe" $package
Copy-Item "$build\recomp\$prefix-module.dll" $package
# Whatever the module imports that Windows does not ship has to sit next to it.
$imports = & dumpbin /nologo /dependents "$package\$prefix-module.dll" |
    ForEach-Object { $_.Trim() } | Where-Object { $_ -match '^[\w.+-]+\.dll$' }
foreach ($name in $imports) {
    $source = "$installed\bin\$name", "$env:VULKAN_SDK\Bin\$name" |
        Where-Object { Test-Path $_ } | Select-Object -First 1
    if ($source) { Copy-Item $source $package }
}
Copy-Item "$root\extern\Cemu\LICENSE.txt" "$package\THIRD_PARTY_LICENSES\Cemu-LICENSE.txt"
# A junction, because a symlink needs elevation or Developer Mode.
New-Item -ItemType Junction -Path "$package\game" -Target $Game | Out-Null
"Built $package"
