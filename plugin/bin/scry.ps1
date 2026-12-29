# Runs Scry from PowerShell on Windows, as the script "scry" beside this does from Bash. The release
# binary is downloaded once, and runs only if its SHA-256 matches release.sha256. SCRY_BINARY names a
# binary of your own to run instead.
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'   # Windows PowerShell 5.1 downloads very slowly with it on.
function Die($why) { [Console]::Error.WriteLine("scry: $why"); exit 1 }

$version = '0.3.2'
$name = 'scry-x86_64-windows.exe'
$url = "https://github.com/cdmx-in/scry/releases/download/v$version/$name"

$exe = $env:SCRY_BINARY
# A relative path is meant from the folder that PowerShell is in, which Windows would not take it from.
if ($exe -match '[\\/]') { $exe = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($exe) }
elseif ($exe) {
    # A bare name is looked for on PATH only, as in Git Bash. Windows would first look in the folder where
    # PowerShell was started. Not a batch file: cmd would read the words of a page as commands.
    $found = Get-Command -Name $exe -CommandType Application -ErrorAction Ignore | Where-Object Extension -notin '.bat', '.cmd' | Select-Object -First 1
    if (-not $found) { Die "SCRY_BINARY is $exe, which is not on PATH" }
    $exe = $found.Source
}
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
            try { if (-not (Matches $exe)) { Move-Item -Force -LiteralPath $new -Destination $exe } }
            catch { if (-not (Matches $exe)) { Die "cannot write $exe ($($_.Exception.Message))" } }
        } finally { if (Test-Path -LiteralPath $new) { Remove-Item -Force -LiteralPath $new } }
    }
}

# PowerShell must not start the program itself. Before 7.3 it lets one argument with a quote in it become
# several, so that words from a page could add --allow-private. And if Windows is not ready to start a
# file, it tries again with the file's path as one more argument. So the arguments are quoted here, by
# Windows' rules.
$line = @($args | ForEach-Object { '"' + ("$_" -replace '(\\*)"', '$1$1\"' -replace '(\\+)\z', '$1$1') + '"' }) -join ' '
$utf8 = [Text.UTF8Encoding]::new($false)
$start = [Diagnostics.ProcessStartInfo]::new($exe, $line)
$start.UseShellExecute = $false
# PowerShell does not take the process along when it changes folder, and a certificate file may be named from there.
$start.WorkingDirectory = (Get-Location -PSProvider FileSystem).ProviderPath
$start.RedirectStandardOutput = $start.RedirectStandardError = $true
$start.StandardOutputEncoding = $start.StandardErrorEncoding = $utf8
# A new file may be in use for a moment, by a virus scanner or by another first run.
foreach ($try in 1..10) {
    try { $scry = [Diagnostics.Process]::Start($start); break }
    catch { if ($try -eq 10) { Die "cannot start $exe ($($_.Exception.Message))" }; Start-Sleep -Milliseconds 200 }
}
$errors = $scry.StandardError.ReadToEndAsync()
$text = $scry.StandardOutput.ReadToEnd()
$scry.WaitForExit()

# Without this, letters such as accented ones would be lost. Where there is no console it cannot be set.
try { [Console]::OutputEncoding = $utf8 } catch { }
# PowerShell makes its writer for redirected text at the first thing it prints, and keeps it, with the
# encoding of then. So one made before this is dropped, and it makes a new one. These are PowerShell's own
# internals: where they are not as expected, nothing is changed. Not for XML, which would begin again.
try {
    $private = [Reflection.BindingFlags]'Instance,NonPublic'
    $console = $Host.GetType().GetProperty('ExternalHost', $private).GetValue($Host)
    if ("$($console.GetType().GetProperty('OutputFormat', $private).GetValue($console))" -eq 'Text') {
        $console.GetType().GetFields($private) | Where-Object Name -match 'utputSerializer$' | ForEach-Object { $_.SetValue($console, $null) }
    }
} catch { }
if ($text) { $text.TrimEnd("`n") -split "`n" }
[Console]::Error.Write($errors.Result)
exit $scry.ExitCode
