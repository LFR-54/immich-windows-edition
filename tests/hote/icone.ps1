# L'icône de l'hôte et son menu, vus et utilisés comme le fait Windows. Compte rendu en JSON.
# Usage : icone.ps1 -Id <processus> [-Menu] [-Image <fichier.png>] [-Choix <entrée>[/<sous-entrée>]]
param([Parameter(Mandatory)][int]$Id, [switch]$Menu, [string]$Image, [string]$Choix)

$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = New-Object Text.UTF8Encoding $false
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class Shell {
  [StructLayout(LayoutKind.Sequential)] public struct Rect { public int Left, Top, Right, Bottom; }
  [StructLayout(LayoutKind.Sequential)] public struct Icon { public int Size; public IntPtr Window; public uint Id; public Guid Guid; }
  [DllImport("shell32")] static extern int Shell_NotifyIconGetRect(ref Icon icon, out Rect rect);
  [DllImport("user32", CharSet = CharSet.Unicode)] static extern IntPtr FindWindowExW(IntPtr parent, IntPtr after, string name, string title);
  [DllImport("user32")] static extern uint GetWindowThreadProcessId(IntPtr window, out int process);
  [DllImport("user32")] public static extern bool PostMessageW(IntPtr window, uint message, IntPtr first, IntPtr second);
  [DllImport("user32")] public static extern IntPtr SendMessageW(IntPtr window, uint message, IntPtr first, IntPtr second);
  [DllImport("user32")] public static extern bool IsWindowVisible(IntPtr window);
  [DllImport("user32")] public static extern bool GetWindowRect(IntPtr window, out Rect rect);
  [DllImport("user32")] public static extern int GetMenuItemCount(IntPtr menu);
  [DllImport("user32")] public static extern uint GetMenuState(IntPtr menu, uint item, uint flags);
  [DllImport("user32")] public static extern uint GetMenuDefaultItem(IntPtr menu, uint position, uint flags);
  [DllImport("user32", CharSet = CharSet.Unicode)] static extern int GetMenuStringW(IntPtr menu, uint item, StringBuilder text, int size, uint flags);
  [DllImport("user32")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);
  /// Fenêtre visible ou non de cette classe, dans ce processus, autre que `except`.
  public static IntPtr Find(string name, int process, IntPtr except) {
    for (IntPtr window = IntPtr.Zero; (window = FindWindowExW(IntPtr.Zero, window, name, null)) != IntPtr.Zero;) {
      int owner; GetWindowThreadProcessId(window, out owner);
      if (owner == process && window != except) return window;
    }
    return IntPtr.Zero;
  }
  public static int[] IconRect(IntPtr window) {
    Icon icon = new Icon { Size = Marshal.SizeOf(typeof(Icon)), Window = window, Id = 1 };
    Rect rect;
    return Shell_NotifyIconGetRect(ref icon, out rect) == 0 ? new[] { rect.Left, rect.Top, rect.Right, rect.Bottom } : null;
  }
  public static string Text(IntPtr menu, uint item) {
    StringBuilder text = new StringBuilder(256);
    GetMenuStringW(menu, item, text, text.Capacity, 0x400);
    return text.ToString();
  }
}
'@
[void][Shell]::SetThreadDpiAwarenessContext([IntPtr]-4)

function Wait-Popup([IntPtr]$Except) {
  for ($try = 0; $try -lt 60; $try++) {
    $popup = [Shell]::Find('#32768', $Id, $Except)
    if ($popup -ne [IntPtr]::Zero -and [Shell]::IsWindowVisible($popup)) { return $popup }
    Start-Sleep -Milliseconds 50
  }
  throw "le menu ne s'est pas ouvert"
}

function Get-Items([IntPtr]$Popup) {
  $handle = [Shell]::SendMessageW($Popup, 0x1E1, [IntPtr]::Zero, [IntPtr]::Zero)
  $default = [Shell]::GetMenuDefaultItem($handle, 1, 1)
  for ($index = 0; $index -lt [Shell]::GetMenuItemCount($handle); $index++) {
    $state = [Shell]::GetMenuState($handle, $index, 0x400)
    # Les huit bits du haut comptent les entrées d'un sous-menu, qui n'a donc pas d'état lisible ici.
    $submenu = [bool]($state -band 0x10)
    if (-not $submenu -and $state -band 0x800) { continue }
    [ordered]@{
      text = [Shell]::Text($handle, $index); enabled = $submenu -or -not ($state -band 3)
      checked = -not $submenu -and [bool]($state -band 8); default = $index -eq $default; submenu = $submenu
    }
  }
}

# Amène la sélection sur une entrée, puis presse une touche : Entrée (13) pour la choisir, Droite (39) pour son sous-menu.
function Push-Entry([IntPtr]$Popup, [string]$Name, [int]$Key) {
  $handle = [Shell]::SendMessageW($Popup, 0x1E1, [IntPtr]::Zero, [IntPtr]::Zero)
  $index = 0..([Shell]::GetMenuItemCount($handle) - 1) | Where-Object { [Shell]::Text($handle, $_) -eq $Name }
  if ($null -eq $index) { throw "entrée « $Name » absente" }
  [void][Shell]::SendMessageW($Popup, 0x1E5, [IntPtr]$index, [IntPtr]::Zero)
  if (-not ([Shell]::GetMenuState($handle, $index, 0x400) -band 0x80)) { throw "entrée « $Name » non sélectionnée" }
  [void][Shell]::PostMessageW($window, 0x100, [IntPtr]$Key, [IntPtr]1)
}
$window = [Shell]::Find('VitrineTray', $Id, [IntPtr]::Zero)
$rect = if ($window -ne [IntPtr]::Zero) { [Shell]::IconRect($window) }
$report = [ordered]@{ window = $window -ne [IntPtr]::Zero; icon = $rect }
if ($Menu -or $Image -or $Choix) {
  if (-not $rect) { throw "l'icône n'est pas affichée" }
  # Ce que l'Explorateur envoie après un clic droit : position de l'icône, puis WM_CONTEXTMENU.
  $place = [IntPtr](($rect[1] -shl 16) -bor ($rect[0] -band 0xffff))
  [void][Shell]::PostMessageW($window, 0x8001, $place, [IntPtr]0x1007B)
  $popup = Wait-Popup ([IntPtr]::Zero)
  $report.items = @(Get-Items $popup)
  if ($Image) {
    Start-Sleep -Milliseconds 350
    $area = New-Object Shell+Rect
    [void][Shell]::GetWindowRect($popup, [ref]$area)
    $bitmap = New-Object Drawing.Bitmap ($area.Right - $area.Left), ($area.Bottom - $area.Top)
    $canvas = [Drawing.Graphics]::FromImage($bitmap)
    $canvas.CopyFromScreen($area.Left, $area.Top, 0, 0, $bitmap.Size)
    $bitmap.Save($Image)
    $canvas.Dispose(); $bitmap.Dispose()
  }
  if ($Choix) {
    $path = $Choix.Split('/')
    if ($path.Count -gt 1) {
      Push-Entry $popup $path[0] 39
      $popup = Wait-Popup $popup
      $report.submenu = @(Get-Items $popup)
    }
    Push-Entry $popup $path[-1] 13
  } else {
    [void][Shell]::PostMessageW($window, 0x1F, [IntPtr]::Zero, [IntPtr]::Zero)
  }
}
$report | ConvertTo-Json -Depth 4 -Compress
