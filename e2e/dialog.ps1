# Answers the real Windows file dialog of one app, found by its process id. Give a path, or nothing to cancel.
param([int]$App, [string]$Path)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$A = [System.Windows.Automation.AutomationElement]
function Find($in, $scope, $property, $value) {
  $in.FindFirst($scope, [System.Windows.Automation.PropertyCondition]::new($property, $value))
}
$dialog = $null
for ($i = 0; $i -lt 60 -and -not $dialog; $i++) {
  Start-Sleep -Milliseconds 150
  $window = Find $A::RootElement 'Children' $A::ProcessIdProperty $App
  if ($window) { $dialog = if ($window.Current.ClassName -eq '#32770') { $window } else { Find $window 'Descendants' $A::ClassNameProperty '#32770' } }
}
if (-not $dialog) { throw 'no file dialog appeared' }
# Only the file name box and the buttons are looked at, never the person's folders.
Add-Type -Namespace Win -Name Api -MemberDefinition @'
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessageW(IntPtr h, uint m, IntPtr w, string l);
[DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
'@
$name = $null
for ($i = 0; $i -lt 40 -and -not $name; $i++) {
  Start-Sleep -Milliseconds 100
  $name = Find $dialog 'Descendants' $A::ClassNameProperty 'Edit'
}
if (-not $name) { throw 'no file name box' }
$name.Current.Name
if ($Path) { [void][Win.Api]::SendMessageW($name.Current.NativeWindowHandle, 0x000C, [IntPtr]::Zero, $Path) }
$button = Find $dialog 'Children' $A::AutomationIdProperty $(if ($Path) { '1' } else { '2' })
[void][Win.Api]::PostMessageW($button.Current.NativeWindowHandle, 0x00F5, [IntPtr]::Zero, [IntPtr]::Zero)
