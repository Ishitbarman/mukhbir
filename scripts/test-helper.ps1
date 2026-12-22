# Starts the real helper the way the app does. Needs admin rights and a throwaway computer.
$ErrorActionPreference = 'Stop'
if ($env:MUKHBIR_CHANGE_FIREWALL -ne '1') { throw 'This changes the firewall. Run it only on a throwaway computer.' }
cargo build --locked -p mukhbir-helper
if ($LASTEXITCODE) { throw 'The helper did not build.' }
$built = cargo test --locked -p mukhbir-platform --lib --no-run --message-format=json | ConvertFrom-Json |
    Where-Object { $_.executable -and $_.target.name -eq 'mukhbir_platform' }
$folder = Join-Path $env:ProgramFiles 'Mukhbir test'
New-Item -ItemType Directory $folder | Out-Null
try {
    Copy-Item $built.executable "$folder/test.exe"
    Copy-Item target/debug/mukhbir-helper.exe $folder
    $output = & "$folder/test.exe" --ignored --exact windows::firewall::tests::starts_the_helper_and_reads_its_answer
    $code = $LASTEXITCODE
    $output
    # A test that was renamed would otherwise pass by not running.
    if ($code -or -not ($output -match '1 passed')) { throw 'The helper test failed.' }
} finally {
    Remove-Item -Recurse -Force $folder
}
