# usage: build.ps1 -Out <dir> [-LlamaServer <unpacked llama.cpp release>] [-LlamaLicense <file>] [-Iscc <ISCC.exe>] [-Version x.y.z] [-NoBuild]
# Builds the Rust preview of Cadent with an identity of its own, assembles the directory of files an installer wraps, and, when Inno Setup is given,
# compiles packaging\windows\cadent-rust.iss to an unsigned installer. It installs nothing, signs nothing and publishes nothing.
# Run from a shell that can build rust\ with the `vulkan` feature (cargo, the Vulkan SDK, a C++ toolchain).
param([Parameter(Mandatory)][string]$Out, [string]$LlamaServer = '', [string]$LlamaLicense = '', [string]$Iscc = '', [string]$Version = '0.0.0', [switch]$NoBuild,
  [string]$DataName = 'Cadent Rust')
$ErrorActionPreference = 'Stop'
$rust = (Resolve-Path "$PSScriptRoot\..\..").Path; $repo = (Resolve-Path "$rust\..").Path
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { "$rust\target" }
if (-not $NoBuild) {
  # The data folder's name is compiled in, so this build can never open an installed Cadent's settings, history or models.
  $env:CADENT_DATA_NAME = $DataName
  # The same id as the Start menu shortcut in cadent-rust.iss carries.
  $env:CADENT_APP_USER_MODEL_ID = 'MikeAllison.Cadent.RustPreview'
  try { Push-Location $rust; cargo build --release --locked; if ($LASTEXITCODE) { throw 'the resident process did not build' }
    cargo build --release --locked -p cadent-settings; if ($LASTEXITCODE) { throw 'the windows did not build' } } finally { Pop-Location; Remove-Item env:CADENT_DATA_NAME, env:CADENT_APP_USER_MODEL_ID }
}
$app = "$Out\app"; if (Test-Path $app) { Remove-Item -Recurse -Force $app }; New-Item -ItemType Directory -Force $app, "$app\licenses" | Out-Null
# The resident process takes a name of its own: today's installer stops Cadent.exe by image name, and image names ignore case.
Copy-Item "$target\release\cadent.exe" "$app\CadentRust.exe"
Copy-Item "$target\release\cadent-speech.exe", "$target\release\cadent-settings.exe" $app
# The C++ runtime the executables were built against, beside them, as Microsoft's redistribution terms allow.
$crt = Get-ChildItem "${env:ProgramFiles(x86)}\Microsoft Visual Studio\*\*\VC\Redist\MSVC\*\x64\Microsoft.VC14*.CRT" -ErrorAction SilentlyContinue | Sort-Object FullName | Select-Object -Last 1
if (-not $crt) { throw 'no Visual C++ redistributable folder was found' }
$runtime = 'vcruntime140.dll', 'vcruntime140_1.dll', 'msvcp140.dll' | ForEach-Object { "$($crt.FullName)\$_" }
Copy-Item $runtime $app
if ($LlamaServer) {
  # Of a llama.cpp release, only what llama-server loads: the server, the libraries it names, every CPU variant and the Vulkan backend.
  New-Item -ItemType Directory -Force "$app\llama-server" | Out-Null
  $keep = 'llama-server.exe', 'llama-server-impl.dll', 'llama.dll', 'llama-common.dll', 'mtmd.dll', 'ggml.dll', 'ggml-base.dll', 'ggml-vulkan.dll', 'libomp.dll'
  Get-ChildItem $LlamaServer -File | Where-Object { $keep -contains $_.Name -or $_.Name -like 'ggml-cpu-*.dll' } | Copy-Item -Destination "$app\llama-server"
  Copy-Item $runtime "$app\llama-server"
  New-Item -ItemType Directory -Force "$app\licenses\llama.cpp" | Out-Null
  Get-ChildItem $LlamaServer -File -Filter 'LICENSE*' | Copy-Item -Destination "$app\licenses\llama.cpp"
  if ($LlamaLicense) { Copy-Item $LlamaLicense "$app\licenses\llama.cpp\LICENSE.txt" }
}
Copy-Item "$repo\LICENSE" "$app\licenses\Cadent-LICENSE.txt"
Copy-Item "$rust\LICENSES\jellyfish-MIT.txt" "$app\licenses"
python "$PSScriptRoot\crate_licenses.py" $rust "$app\licenses\crates"; if ($LASTEXITCODE) { throw 'the crate licences could not be collected' }
@"
Cadent (Rust preview)

This folder holds the licence of every part of this program.

  Cadent-LICENSE.txt   Cadent itself (MIT).
  crates\              Every Rust crate linked into it; CRATES.txt lists them.
                       Slint, which draws the windows, is among them, with the
                       three licences it is offered under.
  llama.cpp\           llama-server, which runs the cleanup model, and the
                       OpenMP runtime it ships with.
  jellyfish-MIT.txt    The metaphone code, taken from jellyfish.

The Microsoft Visual C++ runtime files beside the executables are
redistributed under the Visual Studio licence terms.
"@ | Set-Content "$app\licenses\README.txt" -Encoding UTF8
'-- the directory of files'
$parts = [ordered]@{ 'resident process (CadentRust.exe)' = @("$app\CadentRust.exe"); 'speech worker (cadent-speech.exe)' = @("$app\cadent-speech.exe"); 'windows (cadent-settings.exe)' = @("$app\cadent-settings.exe")
  'Visual C++ runtime' = @(Get-ChildItem $app -File -Filter '*140*.dll' | ForEach-Object FullName); 'llama-server' = @(Get-ChildItem "$app\llama-server" -File -Recurse -ErrorAction SilentlyContinue | ForEach-Object FullName)
  'licences' = @(Get-ChildItem "$app\licenses" -File -Recurse | ForEach-Object FullName) }
foreach ($part in $parts.Keys) { $size = ($parts[$part] | ForEach-Object { (Get-Item $_).Length } | Measure-Object -Sum).Sum; '{0,-38} {1,4} files {2,7:N1} MiB' -f $part, $parts[$part].Count, ($size / 1MB) }
$all = Get-ChildItem $app -File -Recurse; '{0,-38} {1,4} files {2,7:N1} MiB' -f 'all of it', $all.Count, (($all | Measure-Object Length -Sum).Sum / 1MB)
if ($Iscc) {
  & $Iscc "/DAppVersion=$Version" "/DPayload=$app" "/DOutput=$Out\installer" /Q "$PSScriptRoot\cadent-rust.iss"; if ($LASTEXITCODE) { throw 'Inno Setup did not compile the installer' }
  $setup = Get-Item "$Out\installer\Cadent-Rust-Preview-Setup-$Version.exe"
  '-- the installer (unsigned)'; '{0}  {1:N1} MiB  signature: {2}' -f $setup.FullName, ($setup.Length / 1MB), (Get-AuthenticodeSignature $setup.FullName).Status
} else {
  Compress-Archive -Path "$app\*" -DestinationPath "$Out\Cadent-Rust-Preview-$Version.zip" -Force
  '-- no Inno Setup was given, so a zip'; '{0:N1} MiB' -f ((Get-Item "$Out\Cadent-Rust-Preview-$Version.zip").Length / 1MB)
}
