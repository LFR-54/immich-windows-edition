using System.IO;
using System.Text.Json;

namespace WindowsEdition.Panel;

/// <summary>Live link with the host: its status, read regularly, and the commands it is given.</summary>
public sealed class Session(IHost host)
{
  bool reading;

  /// <summary>Last known status; absent if the host is not running.</summary>
  public Status? Status { get; private set; }

  public Settings Settings { get; private set; } = new();

  /// <summary>Tells after each reading of the status.</summary>
  public event Action? Refreshed;

  public async Task Refresh()
  {
    if (reading) return;
    reading = true;
    try
    {
      var status = await Ask<Status>(new { cmd = "status" });
      // A restore or another command may have changed them. The count starts from zero with the host, hence the phase.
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

  /// <summary>Gives a command, then shows at once what it changed.</summary>
  public async Task Order(object request)
  {
    await host.Ask(request);
    await Refresh();
  }

  public Task Order(string command) => Order(new { cmd = command });

  /// <summary>Saves only the settings given; the others keep their value.</summary>
  public async Task Save(object settings)
  {
    await host.Ask(new { cmd = "save", settings });
    await ReadSettings();
    await Refresh();
  }
}
