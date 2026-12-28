# Puts the relay online, or changes it later. Needs Node.js and a free Cloudflare account.
#   setup.ps1              first time, or after changing worker.js
#   setup.ps1 -NewKey      type in another Riot key
#   setup.ps1 -NewInvite   make a new link; the old one stops working
#   setup.ps1 -Database https://name.supabase.co   share match histories; asks for the secret key of that project
param([switch]$NewKey, [switch]$NewInvite, [string]$Database)
$ErrorActionPreference = 'Stop'
$OutputEncoding = New-Object Text.ASCIIEncoding
Set-Location $PSScriptRoot
$file = Join-Path $PSScriptRoot 'link.json'
# npx.cmd, not npx: npm's npx.ps1 garbles its arguments when a script calls it.
if (-not (Get-Command npx.cmd -ErrorAction SilentlyContinue)) { throw 'Node.js is missing: install it from https://nodejs.org, then open a new window' }
function Wrangler { & npx.cmd --yes wrangler@4 @args; if ($LASTEXITCODE) { throw "wrangler $($args[0]) did not work" } }
function New-Code { $b = New-Object byte[] 24; $r = [Security.Cryptography.RandomNumberGenerator]::Create(); $r.GetBytes($b); ($b | ForEach-Object { $_.ToString('x2') }) -join '' }
$links = if (Test-Path $file) { Get-Content $file -Raw | ConvertFrom-Json } else { $null }

Write-Host "`n1/4  Cloudflare sign-in (a browser window may open)" -ForegroundColor Green
& npx.cmd --yes wrangler@4 whoami | Out-Null
$who = (& npx.cmd --yes wrangler@4 whoami | Out-String)
if ($who -match 'not authenticated') { Wrangler login }

Write-Host "`n2/4  Putting the relay online" -ForegroundColor Green
Write-Host "If it asks for a workers.dev name, choose one that says nothing about you: friends will see it."
$out = Join-Path $env:TEMP "am-bush-relay-$PID.ndjson"
$env:WRANGLER_OUTPUT_FILE_PATH = $out
Wrangler deploy
$url = Get-Content $out | ForEach-Object { $_ | ConvertFrom-Json } | Where-Object { $_.type -eq 'deploy' } | ForEach-Object { $_.targets } | Where-Object { $_ -match 'workers\.dev' } | Select-Object -First 1
Remove-Item $out; Remove-Item Env:WRANGLER_OUTPUT_FILE_PATH
if (-not $url) { $url = Read-Host 'Paste the https://...workers.dev address shown above' }
$url = 'https://' + ($url -replace '^https?://', '').TrimEnd('/')

Write-Host "`n3/4  Secrets" -ForegroundColor Green
if (-not $links -or $NewInvite) {
  $links = [pscustomobject]@{ code = "f-$(New-Code)"; link = ''; key = [bool]($links -and $links.key) }
  $links.code | npx.cmd --yes wrangler@4 secret put INVITE; if ($LASTEXITCODE) { throw 'INVITE was not saved' }
  $links.link = "$url/#$($links.code)"
  $links | ConvertTo-Json | Set-Content $file -Encoding ASCII
}
if (-not $links.key -or $NewKey) {
  Write-Host 'Now paste your Riot key (RGAPI-...). It goes straight to Cloudflare and is not saved here.'
  Wrangler secret put RIOT_KEY
  $links.key = $true
  $links | ConvertTo-Json | Set-Content $file -Encoding ASCII
}

if ($Database) {
  if ($Database -notmatch '^https://[a-z0-9]+\.supabase\.co/?$') { throw 'The address looks like https://name.supabase.co' }
  $Database | npx.cmd --yes wrangler@4 secret put SUPABASE_URL; if ($LASTEXITCODE) { throw 'SUPABASE_URL was not saved' }
  Write-Host 'Now paste the secret key of your Supabase project (sb_secret_...). It goes straight to Cloudflare and is not saved here.'
  Wrangler secret put SUPABASE_KEY
}

Write-Host "`n4/4  Trying it" -ForegroundColor Green
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
$riot = $null
foreach ($i in 1..12) {
  try { $riot = (Invoke-RestMethod "$url/hello" -Headers @{ 'x-am-bush' = $links.code }).riot; if ($riot -eq 200) { break } } catch { }
  Start-Sleep 5
}
if ($riot -eq 200) { Write-Host 'The relay works and Riot accepts the key.' -ForegroundColor Green }
elseif ($riot) { Write-Host "The relay works, but Riot answered $riot. For 401 or 403 run: setup.ps1 -NewKey" -ForegroundColor Yellow }
else { Write-Host 'The relay does not answer yet. A new address can take a few minutes; run this again then.' -ForegroundColor Yellow }
Write-Host "`nThe invite link, for you and your friends (Ambush.GG > Settings > Group invite > Paste link):"
Write-Host "  $url/#$($links.code)`n" -ForegroundColor Cyan
Write-Host 'It counts matches by itself from now on. The first tier list needs about an hour.'
