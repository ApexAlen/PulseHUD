$ErrorActionPreference='Stop'
$exe=$env:PULSE_APP
$mode=$env:PULSE_MODE
$sid=[Security.Principal.WindowsIdentity]::GetCurrent().User.Value
$name='PulseHUD Alpha Logon '+$sid
$service=New-Object -ComObject Schedule.Service
$service.Connect()
$root=$service.GetFolder('\')
$task=$null
try{$task=$root.GetTask($name)}catch{if($_.Exception.HResult -ne -2147024894){throw}}
if($task -and $task.Definition.RegistrationInfo.Source -ne 'PulseHUD.Alpha'){throw 'Unrecognized task'}
if($mode -eq 'disable' -and $task -and $task.Definition.Actions.Item(1).Path -eq $exe){
 $root.DeleteTask($name,0)
 $task=$null
}
if($mode -in 'enable','validate'){
 $d=$service.NewTask(0)
 $d.RegistrationInfo.Source='PulseHUD.Alpha'
 $d.RegistrationInfo.Description='Start Pulse HUD in the notification area at sign-in'
 $d.Principal.UserId=$sid
 $d.Principal.LogonType=3
 $d.Principal.RunLevel=1
 $d.Settings.DisallowStartIfOnBatteries=$false
 $d.Settings.StopIfGoingOnBatteries=$false
 $d.Settings.ExecutionTimeLimit='PT0S'
 $d.Settings.MultipleInstances=2
 $t=$d.Triggers.Create(9)
 $t.UserId=$sid
 $a=$d.Actions.Create(0)
 $a.Path=$exe
 $a.Arguments='--tray'
 $a.WorkingDirectory=[IO.Path]::GetDirectoryName($exe)
 if($mode -eq 'validate'){if($d.XmlText -match 'LogonTrigger' -and $a.Arguments -eq '--tray'){exit 0};exit 2}
 $null=$root.RegisterTaskDefinition($name,$d,6,$sid,$null,3)
 $task=$root.GetTask($name)
}
if($task -and $task.Enabled -and $task.Definition.Triggers.Item(1).Enabled -and $task.Definition.Actions.Item(1).Path -eq $exe -and $task.Definition.Actions.Item(1).Arguments -eq '--tray'){exit 10}
exit 0

