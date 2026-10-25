# One-time setup: hourly Windows time sync against NIST, Cloudflare and pool.ntp.org.
# Needs an elevated (Administrator) PowerShell.
w32tm /config /manualpeerlist:"time.nist.gov,0x9 time.cloudflare.com,0x9 pool.ntp.org,0x9" /syncfromflags:manual /reliable:no /update
reg add "HKLM\SYSTEM\CurrentControlSet\Services\W32Time\TimeProviders\NtpClient" /v SpecialPollInterval /t REG_DWORD /d 3600 /f
Restart-Service w32time
Start-Sleep -Seconds 2
w32tm /resync /force
w32tm /query /source
Write-Host "Done. Press Enter to close."
Read-Host
