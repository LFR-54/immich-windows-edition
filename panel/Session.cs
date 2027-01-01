using System.IO;
using System.Text.Json;

namespace WindowsEdition.Panel;

/// <summary>Lien vivant avec l'hôte : son état, relu régulièrement, et les ordres qu'on lui donne.</summary>
public sealed class Session(IHost host)
{
  bool reading;

  /// <summary>Dernier état connu ; absent si l'hôte ne tourne pas.</summary>
  public Status? Status { get; private set; }

  public Settings Settings { get; private set; } = new();

  /// <summary>Prévient après chaque lecture de l'état.</summary>
  public event Action? Refreshed;

  public async Task Refresh()
  {
    if (reading) return;
    reading = true;
    try
    {
      var status = await Ask<Status>(new { cmd = "status" });
      // Une restauration ou une autre commande a pu les changer. Le compte repart de zéro avec lui, d'où la phase.
      if (status.SettingsChanges != Status?.SettingsChanges || status.Phase != Status.Phase) await ReadSettings();
      Status = status;
    }
    catch (IOException)
    {
      Status = null;
    }
    finally
    {
      reading = false;
    }
    Refreshed?.Invoke();
  }

  async Task ReadSettings() => Settings = await Ask<Settings>(new { cmd = "settings" });

  public async Task<T> Ask<T>(object request)
  {
    var answer = await host.Ask(request);
    return answer.Deserialize<T>(PipeHost.Json) ?? throw new IOException(Say("Réponse illisible.", "Unreadable answer."));
  }

  /// <summary>Donne un ordre, puis montre aussitôt ce qu'il a changé.</summary>
  public async Task Order(object request)
  {
    await host.Ask(request);
    await Refresh();
  }

  public Task Order(string command) => Order(new { cmd = command });

  /// <summary>Enregistre les seuls réglages donnés ; les autres gardent leur valeur.</summary>
  public async Task Save(object settings)
  {
    await host.Ask(new { cmd = "save", settings });
    await ReadSettings();
    await Refresh();
  }
}
