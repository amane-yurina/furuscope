param([string]$ReleaseDirectory = 'src-tauri/target/release')
$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')
$release = (Resolve-Path -LiteralPath $ReleaseDirectory).Path
$output = Join-Path $release 'furuscope.msix'
$name = 'amane-yurina.furuscope'
$publisher = $env:MSIX_PUBLISHER
$display = $env:MSIX_PUBLISHER_DISPLAY_NAME
if (!$display) { $display = 'amane-yurina' }
if (!$publisher) { $publisher = 'CN=8A82F693-DF8B-4160-8A2D-B28769E75642' }
$name = [Security.SecurityElement]::Escape($name)
$publisher = [Security.SecurityElement]::Escape($publisher)
$display = [Security.SecurityElement]::Escape($display)
$version = & node scripts/verify-windows-release.mjs $release
if ($LASTEXITCODE -ne 0) { throw 'Windows release verification failed.' }
$sdk = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\makeappx.exe" |
    Sort-Object { [version]$_.Directory.Parent.Name } -Descending | Select-Object -First 1
if (!$sdk) { throw 'Install Windows SDK with MakeAppx.exe to build MSIX.' }

$stage = Join-Path $release ('msix-' + [guid]::NewGuid().ToString('N'))
$assets = Join-Path $stage 'Assets'
New-Item -ItemType Directory -Path $assets -Force | Out-Null
try {
    Copy-Item -LiteralPath (Join-Path $release 'furuscope.exe') -Destination $stage
    Add-Type -AssemblyName System.Drawing
    $icon = [Drawing.Image]::FromFile((Resolve-Path 'assets/furuscope.png').Path)
    try {
        foreach ($size in 44,50,150) {
            $bitmap = [Drawing.Bitmap]::new($icon, $size, $size)
            try { $bitmap.Save((Join-Path $assets "Logo$size.png"), [Drawing.Imaging.ImageFormat]::Png) }
            finally { $bitmap.Dispose() }
        }
    } finally { $icon.Dispose() }
    @"
<?xml version="1.0" encoding="utf-8"?>
<Package xmlns="http://schemas.microsoft.com/appx/manifest/foundation/windows10"
 xmlns:uap="http://schemas.microsoft.com/appx/manifest/uap/windows10"
 xmlns:rescap="http://schemas.microsoft.com/appx/manifest/foundation/windows10/restrictedcapabilities"
 IgnorableNamespaces="uap rescap">
  <Identity Name="$name" Publisher="$publisher" Version="$version.0" ProcessorArchitecture="x64"/>
  <Properties>
    <DisplayName>Furuscope</DisplayName>
    <PublisherDisplayName>$display</PublisherDisplayName>
    <Logo>Assets\Logo50.png</Logo>
  </Properties>
  <Dependencies>
    <TargetDeviceFamily Name="Windows.Desktop" MinVersion="10.0.19041.0" MaxVersionTested="10.0.26100.0"/>
  </Dependencies>
  <Resources><Resource Language="en-us"/><Resource Language="ko-kr"/><Resource Language="ja-jp"/></Resources>
  <Applications>
    <Application Id="Furuscope" Executable="furuscope.exe" EntryPoint="Windows.FullTrustApplication">
      <uap:VisualElements DisplayName="Furuscope" Description="Furuyoni Digital replay analysis"
        Square150x150Logo="Assets\Logo150.png" Square44x44Logo="Assets\Logo44.png" BackgroundColor="transparent"/>
    </Application>
  </Applications>
  <Capabilities><rescap:Capability Name="runFullTrust"/></Capabilities>
</Package>
"@ | Set-Content -LiteralPath (Join-Path $stage 'AppxManifest.xml') -Encoding UTF8
    & $sdk.FullName pack /d $stage /p $output /o
    if ($LASTEXITCODE -ne 0) { throw 'MakeAppx packaging failed' }
} finally {
    if ((Resolve-Path -LiteralPath $stage).Path -eq $stage -and
        (Split-Path $stage -Parent) -eq $release -and (Split-Path $stage -Leaf) -match '^msix-[a-f0-9]{32}$') {
        Remove-Item -LiteralPath $stage -Recurse -Force
    }
}
