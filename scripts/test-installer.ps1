# Installs Mukhbir, blocks a copy of curl.exe, updates and uninstalls. Needs admin rights and a
# throwaway computer.
$ErrorActionPreference = 'Stop'
if ($env:MUKHBIR_CHANGE_FIREWALL -ne '1') { throw 'This changes the firewall. Run it only on a throwaway computer.' }

$setup = (Get-ChildItem target/release/bundle/nsis/*-setup.exe | Sort-Object LastWriteTime)[-1].FullName
$folder = Join-Path $env:ProgramFiles 'Mukhbir'
$helper = Join-Path $folder 'mukhbir-helper.exe'
$uninstall = Join-Path $folder 'uninstall.exe'
$key = 'HKLM:/Software/Microsoft/Windows/CurrentVersion/Uninstall/Mukhbir'
$copy = Join-Path (New-Item -ItemType Directory "C:/mukhbir-test").FullName 'copy of curl.exe'
Copy-Item C:/Windows/System32/curl.exe $copy

function Start-Program($file, $arguments) {
    $process = Start-Process $file -ArgumentList $arguments -PassThru -Wait
    if ($process.ExitCode) { throw "$(Split-Path -Leaf $file) $arguments answered $($process.ExitCode)" }
}
function Get-Rules { @(Get-NetFirewallRule -Group Mukhbir -ErrorAction SilentlyContinue).Count }
function Test-Copy {
    & $copy --silent --head --max-time 10 --output NUL https://github.com
    $LASTEXITCODE -eq 0
}
function Assert($name, $isTrue) {
    if (-not $isTrue) { throw "FAILED: $name" }
    "passed: $name"
}
# An uninstaller first copies itself elsewhere and returns at once, so wait for the result.
function Wait-Until($name, $condition) {
    for ($i = 0; $i -lt 60 -and -not (& $condition); $i++) { Start-Sleep -Milliseconds 500 }
    Assert $name (& $condition)
}
function Add-Block { Start-Program $helper "block $([guid]::NewGuid().ToString('N')) `"$copy`"" }

# Someone has an older version, uses it, and opens the installer of this one.
$older = (Get-ChildItem old/*-setup.exe).FullName
$history = "$env:LOCALAPPDATA/io.github.ishitbarman.mukhbir/history.db"
$version = [Diagnostics.FileVersionInfo]::GetVersionInfo($setup).ProductVersion
function Get-Installed { (Get-Item "$folder/mukhbir.exe").VersionInfo.ProductVersion }
Start-Program $older '/S'
Assert 'an older version is installed' ((Get-Installed) -eq '0.0.1')
$app = Start-Process "$folder/mukhbir.exe" -PassThru
Wait-Until 'it runs and starts a history' { (Test-Path $history) -and -not $app.HasExited }
$created = (Get-Item $history).CreationTimeUtc
Add-Block
Start-Program $setup '/P'
Assert "it becomes version $version" ($version -ne '0.0.1' -and (Get-Installed) -eq $version)
Assert 'it was closed for that' $app.HasExited
Assert 'the block is still there' ((Get-Rules) -eq 1 -and -not (Test-Copy))
Assert 'the history is still there' ((Get-Item $history).CreationTimeUtc -eq $created)
$app = Start-Process "$folder/mukhbir.exe" -PassThru
Start-Sleep 5
Assert 'the new version runs with it' (-not $app.HasExited)
Stop-Process $app
$app.WaitForExit()
Assert 'the licences are installed' ((Get-Item "$folder/licences.txt").Length -gt 100KB)
Start-Program $uninstall '/S'
Wait-Until 'and it can be uninstalled' { -not (Test-Path $uninstall) -and (Get-Rules) -eq 0 }

Start-Program $setup '/S'
Assert 'the app, helper and location files are installed' ((Test-Path "$folder/mukhbir.exe") -and (Test-Path $helper) -and (Test-Path "$folder/data/dbip-country.mmdb"))
$users = (Get-Acl $helper).Access | Where-Object { $_.IdentityReference -match 'Users|Everyone' -and $_.AccessControlType -eq 'Allow' }
Assert 'normal users cannot replace the helper' (-not ($users | Where-Object { $_.FileSystemRights -match 'Write|Modify|FullControl' }))
# Everything else it needs is part of Windows. This one can be missing, and then be planted.
$bytes = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($helper))
Assert 'the helper needs no library that Windows may lack' ($bytes -notmatch '(?i)(vcruntime|msvcp)\d+[\w-]*\.dll')
Assert 'the copy can connect' (Test-Copy)
Add-Block
Assert 'the installed helper blocks the copy' ((Get-Rules) -eq 1 -and -not (Test-Copy))

Start-Program $setup '/S /UPDATE'
Assert 'an update keeps the block' ((Get-Rules) -eq 1 -and -not (Test-Copy))

# A virus scanner keeps new programs open for a while. That must not stop an update or an uninstall,
# and the installer must never try to close the scanner.
function Start-Scanner {
    $open = "'$folder/mukhbir.exe', '$helper', '$uninstall' | ForEach-Object { [IO.File]::Open(`$_, 'Open', 'Read', 'Read, Delete') }"
    $ready = 'C:/mukhbir-test/scanner-ready.txt'
    Remove-Item $ready -ErrorAction SilentlyContinue
    $code = "`$files = $open; Set-Content '$ready' `$files.Count; Start-Sleep 600"
    $scanner = Start-Process powershell.exe -ArgumentList '-NoProfile', '-EncodedCommand', ([Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($code))) -PassThru
    for ($i = 0; $i -lt 60 -and -not (Test-Path $ready); $i++) { Start-Sleep -Milliseconds 500 }
    if ((Get-Content $ready) -ne 3) { throw 'The pretend scanner did not open the files.' }
    $scanner
}
$scanner = Start-Scanner
Start-Program $setup '/S /UPDATE'
# Only a new file can be opened for writing, because the scanner still has the old ones.
foreach ($file in "$folder/mukhbir.exe", $helper, $uninstall) { [IO.File]::Open($file, 'Open', 'ReadWrite', 'None').Close() }
Assert 'an update works while a scanner has the files open' ((Get-Rules) -eq 1)
Assert 'the update left the scanner alone' (-not $scanner.HasExited)
Stop-Process $scanner
$scanner = Start-Scanner
Start-Program $uninstall '/S'
Wait-Until 'uninstalling works while a scanner has the files open' { -not (Test-Path $key) -and (Get-Rules) -eq 0 }
Assert 'uninstalling left the scanner alone' (-not $scanner.HasExited)
Stop-Process $scanner
Wait-Until 'its files are gone' { -not (Test-Path "$folder/mukhbir.exe") -and -not (Test-Path $helper) -and -not (Test-Path $uninstall) }

# Mukhbir itself is still closed, so that its file can be replaced.
Start-Program $setup '/S'
Add-Block
$app = Start-Process "$folder/mukhbir.exe" -PassThru
Start-Sleep 3
Assert 'Mukhbir is running' (-not $app.HasExited)
Start-Program $setup '/S /UPDATE'
Assert 'an update closes Mukhbir itself' $app.HasExited

# The uninstaller can be pointed at another folder. It must not run a program from there as admin.
$decoy = (New-Item -ItemType Directory 'C:/mukhbir-test/decoy').FullName
$proof = 'C:\mukhbir-test\decoy-ran.txt'
Set-Content C:\mukhbir-test\decoy.cs "class Decoy { static void Main() { System.IO.File.WriteAllText(@`"$proof`", `"`"); } }"
& "$env:windir/Microsoft.NET/Framework64/v4.0.30319/csc.exe" /nologo /out:"$decoy\mukhbir-helper.exe" C:\mukhbir-test\decoy.cs
if ($LASTEXITCODE) { throw 'The decoy did not build.' }
Start-Program "$decoy/mukhbir-helper.exe" 'remove-all'
Assert 'the decoy leaves proof when it runs' (Test-Path $proof)
Remove-Item $proof
Start-Program $uninstall "/S _?=$decoy"
Assert 'the uninstaller does not run a helper from another folder' (-not (Test-Path $proof))
Start-Program $setup '/S'
Assert 'the block is still there' ((Get-Rules) -eq 1)

# A newer installer that you run by hand can start the old uninstaller first.
$env:MUKHBIR_INSTALLER = '1'
Start-Program $uninstall '/S'
Wait-Until 'the old version is gone' { -not (Test-Path $uninstall) }
$env:MUKHBIR_INSTALLER = $null
Assert 'replacing the old version keeps the block' ((Get-Rules) -eq 1)

Start-Program $setup '/S'
# This one shows its window, asks nothing, and does run the old uninstaller first.
# Uninstalling deletes this registry key, and installing only adds to it. So the mark shows whether
# the old uninstaller ran.
Set-ItemProperty $key TestMark 'old'
Start-Program $setup '/P'
Assert 'the installer itself replaces the old version and keeps the block' ((Get-Rules) -eq 1 -and (Test-Path $helper) -and (Test-Path $key) -and -not (Get-ItemProperty $key).TestMark)

Start-Program $uninstall '/S'
Wait-Until 'uninstalling removes the app' { -not (Test-Path $uninstall) }
Assert 'uninstalling removes every rule' ((Get-Rules) -eq 0)
Assert 'the copy can connect again' (Test-Copy)
