using System.Windows;
using System.Windows.Controls;
using WindowsEdition.Panel.Controls;

namespace WindowsEdition.Panel.Pages;

/// <summary>Par où l'on arrive à Immich : cette machine, le réseau local, Internet.</summary>
public sealed partial class SharingPage : PageBase
{
  public SharingPage()
  {
    InitializeComponent();
    foreach (var (button, row) in ((CopyButton, Setting)[])[(CopyTailscale, Tailscale), (CopyCloudflare, Cloudflare), (CopyCaddy, Caddy)])
    {
      button.Text = () => row.Note!;
    }
  }

  public override void Open()
  {
    PublicUrl.Reset();
    base.Open();
  }

  public override void Show(Status status)
  {
    Addresses.Show(Address.Of(status).Where(address => address.Url is not null));
    Blocked.Shown = status.LanBlocked;
    Early.Shown = status.SetupNeeded && Session.Settings.Web.Lan;
  }

  public override void Fill(Settings settings)
  {
    var web = settings.Web;
    Lan.On = web.Lan;
    PublicUrl.Keep(web.PublicUrl);
    Compare();
    // Ce qu'il faut donner à chacun de ces outils, prêt à copier.
    Tailscale.Note = $"tailscale serve --bg {web.Port}";
    Cloudflare.Note = $"http://127.0.0.1:{web.Port}";
    Caddy.Note = $"reverse_proxy 127.0.0.1:{web.Port}";
  }

  void ChangeLan(object? sender, EventArgs e)
  {
    if (Lan.On) Do(OpenLan);
    else Save(new { web = new { lan = false } });
  }

  async Task OpenLan()
  {
    try
    {
      // La règle d'abord : si Windows n'a pas votre accord, rien ne change.
      if (Session.Settings.Web.CheckFirewall) await Shell.Place.Run("firewall");
      await Session.Save(new { web = new { lan = true } });
    }
    finally
    {
      Fill(Session.Settings);
    }
  }

  void Allow(object sender, RoutedEventArgs e) => Do(() => Shell.Place.Run("firewall"), sender);

  void Typed(object sender, TextChangedEventArgs e) => Compare();

  void Compare() => Keep.IsEnabled = PublicUrl.Edited;

  void KeepUrl(object sender, RoutedEventArgs e) => Save(new { web = new { publicUrl = PublicUrl.Take() } });

  void OpenSite(object sender, RoutedEventArgs e) => Place.Open((string)((FrameworkElement)sender).Tag);
}