# Records real installs with the real helper. Needs admin rights and a throwaway computer.
$ErrorActionPreference = 'Stop'
if ($env:MUKHBIR_RECORD -ne '1') { throw 'This installs packages as admin. Run it only on a throwaway computer.' }
cargo build --locked -p mukhbir-helper
if ($LASTEXITCODE) { throw 'The helper did not build.' }
$built = cargo test --locked -p mukhbir-platform --test record --no-run --message-format=json | ConvertFrom-Json |
    Where-Object { $_.executable -and $_.target.name -eq 'record' }
$app = Join-Path $env:ProgramFiles 'Mukhbir test'
$work = Join-Path ([IO.Path]::GetTempPath()) "mukhbir-record-$PID"
New-Item -ItemType Directory $app, "$work/project" | Out-Null
try {
    # The helper only answers a program with this name, in its own folder.
    Copy-Item $built.executable "$app/mukhbir.exe"
    Copy-Item target/debug/mukhbir-helper.exe $app
    $env:MUKHBIR_RECORD_FOLDER = $work
    $env:npm_config_cache = "$work/cache"
    Push-Location tests/fixtures/install-watch
    npm.cmd pack --silent --pack-destination $work
    if ($LASTEXITCODE) { throw 'npm pack failed.' }
    Pop-Location
    Push-Location "$work/project"
    # npm runs an install script only after you approve it.
    '{"name":"record","private":true}' | Set-Content package.json
    npm.cmd install --no-audit --no-fund "$work/mukhbir-test-package-1.0.0.tgz" is-number
    if ($LASTEXITCODE) { throw 'npm install failed.' }
    npm.cmd approve-scripts mukhbir-test-package
    if ($LASTEXITCODE) { throw 'npm approve-scripts failed.' }
    Pop-Location
    Remove-Item -Recurse -Force "$work/cache"
    & "$app/mukhbir.exe"
    if ($LASTEXITCODE) { throw 'The recording test failed.' }
} finally {
    Remove-Item -Recurse -Force $app, $work -ErrorAction SilentlyContinue
}
