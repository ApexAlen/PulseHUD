$ErrorActionPreference='Stop'
[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
$ProgressPreference='SilentlyContinue'
$r=Invoke-RestMethod -Uri 'https://api.github.com/repos/ApexAlen/PulseHUD/releases/latest' -TimeoutSec 15 -MaximumRedirection 0 -Headers @{'User-Agent'='PulseHUD-release-check'}
if($r.prerelease -or $r.draft -or $r.tag_name -notmatch '^v[0-9]+\.[0-9]+\.[0-9]+$'){exit 2}
$v=$r.tag_name.Substring(1)
$name="PulseHUD-$v-"+$env:PULSE_KIND
$url="https://github.com/ApexAlen/PulseHUD/releases/download/v$v/$name"
$a=$r.assets|Where-Object {$_.name -ceq $name -and $_.browser_download_url -ceq $url}|Select-Object -First 1
Write-Output $r.tag_name
if($a -and $a.digest -match '^sha256:[0-9a-f]{64}$' -and $a.size -gt 0 -and $a.size -lt 104857600){
 Write-Output "$($a.size) $($a.digest)"
}else{Write-Output 'missing'}
Write-Output $r.body
