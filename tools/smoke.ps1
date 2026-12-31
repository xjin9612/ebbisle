# 執行小島一段時間，檢查它沒有結束、繪圖沒有失敗，閒置時的記憶體與 CPU 沒有超過上限。
# CI 上最大的數字是 private 8.6 MB、working set 27.3 MB、CPU 0.117%，上限留了餘裕。
param(
    [Parameter(Mandatory)][string]$Exe,
    [string]$Out = '.',
    [int]$Seconds = 30,
    [double]$MaxPrivateMB = 12,
    [double]$MaxWorkingSetMB = 35,
    [double]$MaxCpuPercent = 0.5
)
$ErrorActionPreference = 'Stop'
if (Get-CimInstance Win32_Process -Filter "Name LIKE 'ebbisle%'") { throw '小島正在執行，先結束它再測' }
# 登記的檔案不見時，小島會把開機啟動改成自己
$autostart = (Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -ErrorAction SilentlyContinue).ebbisle
if ($autostart -and -not (Test-Path -LiteralPath $autostart.Trim('"'))) { throw '開機啟動登記的小島已經不在，先在「設定」頁關掉它再測' }
# 用另外的資料夾和不存在的發行版，不動使用者的設定與紀錄，也不呼叫 WSL
$real = $env:LOCALAPPDATA
$env:LOCALAPPDATA = Join-Path ([IO.Path]::GetTempPath()) "ebbisle-smoke-$PID"
$folder = New-Item -ItemType Directory (Join-Path $env:LOCALAPPDATA 'ebbisle')
'{ "distro": "ebbisle-smoke", "updates": "off" }' | Set-Content (Join-Path $folder 'settings.json') -Encoding ascii
$log = Join-Path $folder 'ebbisle.log'
$process = $null
try {
    $process = Start-Process -FilePath (Resolve-Path $Exe) -PassThru
    Start-Sleep -Seconds $Seconds
    $process.Refresh()
    if ($process.HasExited) { throw "ebbisle 提早結束，代碼 $($process.ExitCode)" }
    $before = $process.TotalProcessorTime
    Start-Sleep -Seconds 10
    $process.Refresh()
    $cpu = ($process.TotalProcessorTime - $before).TotalSeconds / 10 / [Environment]::ProcessorCount * 100
    $private, $working = ($process.PrivateMemorySize64 / 1MB), ($process.WorkingSet64 / 1MB)
    'private {0:N1} MB, working set {1:N1} MB, CPU {2:N3}%' -f $private, $working, $cpu

    Add-Type -AssemblyName System.Windows.Forms, System.Drawing
    $screen = [Windows.Forms.Screen]::PrimaryScreen.Bounds
    $image = New-Object Drawing.Bitmap $screen.Width, $screen.Height
    [Drawing.Graphics]::FromImage($image).CopyFromScreen($screen.Location, [Drawing.Point]::Empty, $screen.Size)
    $image.Save((Join-Path (Resolve-Path $Out) 'desktop.png'))

    $over = @()
    if ($private -gt $MaxPrivateMB) { $over += 'private {0:N1} MB，上限 {1} MB' -f $private, $MaxPrivateMB }
    if ($working -gt $MaxWorkingSetMB) { $over += 'working set {0:N1} MB，上限 {1} MB' -f $working, $MaxWorkingSetMB }
    if ($cpu -gt $MaxCpuPercent) { $over += 'CPU {0:N3}%，上限 {1}%' -f $cpu, $MaxCpuPercent }
    if ($over) { throw "超過上限：$($over -join '；')" }
}
finally {
    if ($process -and -not $process.HasExited) { Stop-Process -Id $process.Id }
    $said = if (Test-Path $log) { Get-Content $log -Encoding utf8 }
    $said
    Remove-Item $env:LOCALAPPDATA -Recurse -Force -ErrorAction SilentlyContinue
    $env:LOCALAPPDATA = $real
}
if ($said -match '繪圖|寵物|無法啟動') { throw '繪圖失敗，原因見上面的紀錄' }
