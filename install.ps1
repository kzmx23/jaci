<#
.SYNOPSIS
Installs jaci on Windows from this clone: builds the binary, writes config.toml, builds the index, adds the hooks of Claude Code.

.DESCRIPTION
Safe to run again: the binary is replaced, an existing config.toml stays as it is, the hooks are added once.
settings.json is copied to settings.json.bak-jaci-<time> before a change.
Usage: pwsh -File install.ps1 -Projects C:\work\projects -Hooks
Look only: pwsh -File install.ps1 -Check

.PARAMETER Projects
Folder whose direct children are projects. Needed once, when there is no config.toml yet.

.PARAMETER Hooks
Also add the hooks and the /jaci command to Claude Code (~/.claude).

.PARAMETER Check
Change nothing, say what is in place. Exit code 1 when something needed is missing.
#>
#requires -Version 7
param([string]$Projects, [switch]$Hooks, [switch]$Check)
$ErrorActionPreference = 'Stop'

$root = $env:CARGO_INSTALL_ROOT ?? $env:CARGO_HOME ?? (Join-Path $env:USERPROFILE '.cargo')
$exe = Join-Path $root 'bin\jaci.exe'
$config = Join-Path ($env:JACI_CONFIG_DIR ?? (Join-Path $env:APPDATA 'jaci')) 'config.toml'
$claude = Join-Path $env:USERPROFILE '.claude'
$settings = Join-Path $claude 'settings.json'
$command = Join-Path $claude 'commands\jaci.md'
$source = Join-Path $PSScriptRoot 'claude\commands\jaci.md'
$rust = [version][regex]::Match((Get-Content (Join-Path $PSScriptRoot 'Cargo.toml') -Raw), 'rust-version = "([\d.]+)"').Groups[1].Value
$script:missing = 0

function Show([bool]$Ok, [string]$What, [string]$Cure) {
    if ($Ok) { "ok       $What" } else { $script:missing++; "MISSING  $What. $Cure" }
}

function Test-Rust {
    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) { return $false }
    $found = [regex]::Match((cargo --version | Out-String), '\d+\.\d+\.\d+').Value
    $found -and [version]$found -ge $rust
}

# The build needs the C compiler and the linker of Visual Studio: SQLite is compiled from source.
function Test-Compiler {
    $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
    (Test-Path $vswhere) -and [bool](& $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath)
}

function Test-Hooks {
    $text = if (Test-Path $settings) { Get-Content $settings -Raw } else { '' }
    -not ('pre-write', 'post-write', 'post-shell' | Where-Object { $text -notmatch "jaci[\s\S]{0,120}$_" })
}

function Show-Tools {
    Show (Test-Rust) "Rust $rust or newer" 'winget install Rustlang.Rustup, then open a new terminal'
    Show (Test-Compiler) 'C++ build tools' 'See step 1 of INSTALL.md'
}

if ($Check) {
    Show-Tools
    Show (Test-Path $exe) "binary $exe" 'Run install.ps1'
    Show (Test-Path $config) "settings $config" 'Run install.ps1 -Projects <folder with your projects>'
    if (Test-Hooks) { 'ok       hooks of Claude Code' } else { 'off      hooks of Claude Code (optional): install.ps1 -Hooks' }
    $same = (Test-Path $command) -and (Get-FileHash $command).Hash -eq (Get-FileHash $source).Hash
    if ($same) { 'ok       command /jaci' } else { 'off      command /jaci is absent or differs (optional): install.ps1 -Hooks' }
    if ($script:missing) { "NOT READY: $script:missing missing"; exit 1 }
    'READY'
    exit 0
}

# 1. Everything that can stop the installation is checked before the first change
$tools = @(Show-Tools)
$tools
if ($script:missing) { 'NOT INSTALLED: nothing was changed'; exit 1 }
if (-not (Test-Path $config)) {
    if (-not $Projects) { "NOT INSTALLED: there is no $config yet, name the folder with your projects: install.ps1 -Projects C:\work\projects"; exit 1 }
    if (-not (Test-Path $Projects -PathType Container)) { "NOT INSTALLED: no folder $Projects"; exit 1 }
}

# 2. Binary; versions of the libraries are fixed in Cargo.lock
cargo install --path $PSScriptRoot --locked --force
if ($LASTEXITCODE) { 'NOT INSTALLED: the build failed, the reason is above'; exit 1 }

# 3. Settings
if (Test-Path $config) {
    "kept     $config"
} else {
    $null = New-Item -ItemType Directory -Force (Split-Path $config)
    $folder = (Resolve-Path $Projects).Path.Replace('\', '/')
    [IO.File]::WriteAllText($config, "# Every direct child of a root is a project. All keys: docs/admin/configuration.md`n[[roots]]`npath = `"$folder`"`n")
    "written  $config"
}

# 4. Index
& $exe update
if ($LASTEXITCODE) { 'NOT INSTALLED: the index was not built, the reason is above'; exit 1 }

# 5. Claude Code
if ($Hooks) {
    $null = New-Item -ItemType Directory -Force (Split-Path $command)
    Copy-Item $source $command -Force
    "written  $command"
    if (Test-Hooks) {
        "kept     hooks in $settings"
    } else {
        # JsonNode keeps the order of keys and does not touch strings that look like dates
        $text = if (Test-Path $settings) { Get-Content $settings -Raw } else { '{}' }
        $json = [Text.Json.Nodes.JsonNode]::Parse($text)
        if (-not $json.ContainsKey('hooks')) { $json.Add('hooks', [Text.Json.Nodes.JsonObject]::new()) }
        $wanted = @(
            @{ event = 'PreToolUse'; matcher = 'Write'; name = 'pre-write'; limit = '"timeout": 5' }
            @{ event = 'PostToolUse'; matcher = 'Write|Edit'; name = 'post-write'; limit = '"async": true' }
            @{ event = 'PostToolUse'; matcher = 'Bash|PowerShell'; name = 'post-shell'; limit = '"timeout": 5' }
        )
        foreach ($w in $wanted) {
            if ($text -match "jaci[\s\S]{0,120}$($w.name)") { continue }
            $entry = '{"matcher": "' + $w.matcher + '", "hooks": [{"type": "command", "command": "' + $exe.Replace('\', '/') + '", "args": ["hook", "' + $w.name + '"], ' + $w.limit + '}]}'
            $events = $json.Item('hooks')
            if (-not $events.ContainsKey($w.event)) { $events.Add($w.event, [Text.Json.Nodes.JsonArray]::new()) }
            $events.Item($w.event).Add([Text.Json.Nodes.JsonNode]::Parse($entry))
        }
        if (Test-Path $settings) { Copy-Item $settings "$settings.bak-jaci-$(Get-Date -Format yyyyMMdd-HHmmss)" }
        $style = [Text.Json.JsonSerializerOptions]::new()
        $style.WriteIndented = $true
        $style.Encoder = [Text.Encodings.Web.JavaScriptEncoder]::UnsafeRelaxedJsonEscaping
        [IO.File]::WriteAllText($settings, $json.ToJsonString($style).Replace("`r`n", "`n") + "`n")
        "written  hooks in $settings; sessions that are open now see them after a restart"
    }
}

& $exe doctor
"INSTALLED: $exe"
if (-not (Get-Command jaci -ErrorAction SilentlyContinue)) { "Add $(Split-Path $exe) to PATH and open a new terminal: the shell does not know jaci yet" }
