# Allow universal-clock serve through Windows Firewall, but only from Tailscale (100.64.0.0/10).
# Needs an elevated (Administrator) PowerShell.
$exe = "D:\dev\universal-clock\target\release\universal-clock.exe"
Get-NetFirewallRule -DisplayName "universal-clock (Tailscale only)*" -ErrorAction SilentlyContinue | Remove-NetFirewallRule
New-NetFirewallRule -DisplayName "universal-clock (Tailscale only) UDP" -Direction Inbound -Program $exe -Protocol UDP -LocalPort 12300 -RemoteAddress 100.64.0.0/10 -Action Allow | Out-Null
New-NetFirewallRule -DisplayName "universal-clock (Tailscale only) TCP" -Direction Inbound -Program $exe -Protocol TCP -LocalPort 8787 -RemoteAddress 100.64.0.0/10 -Action Allow | Out-Null
Get-NetFirewallRule -DisplayName "universal-clock (Tailscale only)*" | Select-Object DisplayName, Enabled, Action
Write-Host "Done. Press Enter to close."
Read-Host
