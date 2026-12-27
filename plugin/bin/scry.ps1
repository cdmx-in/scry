# Runs Scry from PowerShell on Windows, as the script "scry" beside this does from Bash. The release
# binary is downloaded once, and runs only if its SHA-256 matches release.sha256. SCRY_BINARY names a
# binary of your own to run instead.
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'   # Windows PowerShell 5.1 downloads very slowly with it on.
function Die($why) { [Console]::Error.WriteLine("scry: $why"); exit 1 }

$version = '0.2.0'
$name = 'scry-x86_64-windows.exe'
$url = "https://github.com/cdmx-in/scry/releases/download/v$version/$name"

$exe = $env:SCRY_BINARY
if (-not $exe) {
    $want = @(Get-Content -LiteralPath "$PSScriptRoot/../release.sha256" | Where-Object { $_ -cmatch "^[0-9a-f]{64}  $([regex]::Escape($name))$" })
    if ($want.Count -ne 1) { Die "release.sha256 holds no hash for $name, so there is no release to run (set SCRY_BINARY to your own build)" }
    $want = $want[0].Substring(0, 64)
    $dir = Join-Path $env:LOCALAPPDATA "scry/$version"
    $exe = Join-Path $dir 'scry.exe'
    function Matches($file) { (Test-Path -LiteralPath $file) -and (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash -eq $want }
    if (-not (Matches $exe)) {
        $null = New-Item -ItemType Directory -Force -Path $dir
        # A file of its own for each run, then a rename, so that first runs side by side cannot clash.
        $new = Join-Path $dir "download.$PID"
        try {
            [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor 3072   # TLS 1.2
            try { Invoke-WebRequest -UseBasicParsing -TimeoutSec 300 -Uri $url -OutFile $new }
            catch { Die "download failed: $url ($($_.Exception.Message))" }
            if (-not (Matches $new)) { Die "the download does not match release.sha256, so it was not run: $url" }
            # Windows does not replace a program that runs, which is then one that another first run put there.
            try { Move-Item -Force -LiteralPath $new -Destination $exe }
            catch { if (-not (Matches $exe)) { Die "cannot write $exe ($($_.Exception.Message))" } }
        } finally { if (Test-Path -LiteralPath $new) { Remove-Item -Force -LiteralPath $new } }
    }
}

# Before 7.3, PowerShell hands on a quote inside an argument as it is, so that one argument of a page's
# text could become several, --allow-private among them. So each is quoted here, by Windows' rules, and
# newer versions are told not to do it again.
$PSNativeCommandArgumentPassing = 'Legacy'
$quoted = @($args | ForEach-Object { '"' + ("$_" -replace '(\\*)"', '$1$1\"' -replace '(\\+)$', '$1$1') + '"' })

# Scry prints UTF-8, and PowerShell would otherwise read it in the console's old code page. Without a
# console there is nothing to set.
try { [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false) } catch { }
# Windows PowerShell 5.1 would stop at the first line on stderr, if the caller redirects that.
$ErrorActionPreference = 'Continue'
& $exe @quoted
exit $LASTEXITCODE
