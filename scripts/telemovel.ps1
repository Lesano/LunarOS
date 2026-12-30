# Envia comandos ao terminal USB do LunarOS e mostra as respostas.
# Uso: telemovel.ps1 COM6 "info;entrada;registo touch"
param([string]$Port, [string]$Commands)
$p = New-Object System.IO.Ports.SerialPort $Port, 115200
$p.Encoding = [Text.Encoding]::UTF8
$p.DtrEnable = $true; $p.NewLine = "`n"; $p.ReadTimeout = 300
[Console]::OutputEncoding = [Text.Encoding]::UTF8
$p.Open()
try {
  # Limpa o que estiver pendente
  $p.Write("`n"); Start-Sleep -Milliseconds 500; [void]$p.ReadExisting()
  foreach ($c in $Commands.Split(";")) {
    $p.Write($c + "`n"); $buf = ""; $end = (Get-Date).AddSeconds(12)
    while ((Get-Date) -lt $end) {
      $buf += $p.ReadExisting()
      if ($buf.EndsWith("lunar> ")) { break }
      Start-Sleep -Milliseconds 40
    }
    Write-Output "### $buf"
  }
} finally { $p.Close() }
