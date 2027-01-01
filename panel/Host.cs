using System.IO;
using System.IO.Pipes;
using System.Security.Principal;
using System.Text.Json;
using System.Text.Json.Serialization;

namespace WindowsEdition.Panel;

/// <summary>A request is refused or has failed; the message is meant to be read.</summary>
public sealed class RefusedException(string message) : Exception(message);

/// <summary>What answers the requests of the panel.</summary>
public interface IHost
{
  /// <exception cref="RefusedException">The request is refused.</exception>
  /// <exception cref="IOException">Nobody answers.</exception>
  Task<JsonElement> Ask(object request);
}

/// <summary>Command pipe of the host: one connection per request, one JSON line each way.</summary>
public sealed class PipeHost(string instance) : IHost
{
  const int Patience = 500;

  public static readonly JsonSerializerOptions Json = new(JsonSerializerDefaults.Web) { Converters = { new JsonStringEnumConverter() } };

  public async Task<JsonElement> Ask(object request)
  {
    // The server of the pipe cannot pass itself off as the user.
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

  /// <summary>Another account may have taken this name before the host: nothing is entrusted to it.</summary>
  static void CheckOwner(PipeStream pipe)
  {
    using var user = WindowsIdentity.GetCurrent();
    var owner = pipe.GetAccessControl().GetOwner(typeof(SecurityIdentifier));
    if (!Equals(owner, user.User)) throw new IOException(Say("Ce canal appartient à un autre compte Windows.", "This channel belongs to another Windows account."));
  }
}
