using System.IO;
using System.IO.Pipes;
using System.Security.Principal;
using System.Text.Json;
using System.Text.Json.Serialization;

namespace WindowsEdition.Panel;

/// <summary>Une demande est refusée ou a échoué ; le message est fait pour être lu.</summary>
public sealed class RefusedException(string message) : Exception(message);

/// <summary>Ce qui répond aux demandes du panneau.</summary>
public interface IHost
{
  /// <exception cref="RefusedException">La demande est refusée.</exception>
  /// <exception cref="IOException">Personne ne répond.</exception>
  Task<JsonElement> Ask(object request);
}

/// <summary>Canal de commande de l'hôte : une connexion par demande, une ligne JSON dans chaque sens.</summary>
public sealed class PipeHost(string instance) : IHost
{
  const int Patience = 500;

  public static readonly JsonSerializerOptions Json = new(JsonSerializerDefaults.Web) { Converters = { new JsonStringEnumConverter() } };

  public async Task<JsonElement> Ask(object request)
  {
    // Le serveur du canal ne peut pas se faire passer pour l'utilisateur.
    await using var pipe = new NamedPipeClientStream(".", instance, PipeDirection.InOut, PipeOptions.Asynchronous, TokenImpersonationLevel.Identification);
    try
    {
      await pipe.ConnectAsync(Patience);
    }
    catch (Exception error) when (error is TimeoutException or UnauthorizedAccessException)
    {
      throw new IOException(Say($"{Product.Name} ne répond pas.", $"{Product.Name} does not answer."), error);
    }
    CheckOwner(pipe);
    await pipe.WriteAsync((byte[])[.. JsonSerializer.SerializeToUtf8Bytes(request, Json), (byte)'\n']);
    using var reader = new StreamReader(pipe);
    var line = await reader.ReadLineAsync() ?? throw new IOException(Say($"{Product.Name} s'est arrêté pendant l'échange.", $"{Product.Name} stopped before answering."));
    var answer = JsonSerializer.Deserialize<JsonElement>(line);
    if (answer.GetProperty("ok").GetBoolean()) return answer.TryGetProperty("data", out var data) ? data : default;
    throw new RefusedException(answer.GetProperty("error").GetString() ?? Say("Demande refusée.", "Request refused."));
  }

  /// <summary>Un autre compte a pu prendre ce nom avant l'hôte : rien ne lui est confié.</summary>
  static void CheckOwner(PipeStream pipe)
  {
    using var user = WindowsIdentity.GetCurrent();
    var owner = pipe.GetAccessControl().GetOwner(typeof(SecurityIdentifier));
    if (!Equals(owner, user.User)) throw new IOException(Say("Ce canal appartient à un autre compte Windows.", "This channel belongs to another Windows account."));
  }
}
