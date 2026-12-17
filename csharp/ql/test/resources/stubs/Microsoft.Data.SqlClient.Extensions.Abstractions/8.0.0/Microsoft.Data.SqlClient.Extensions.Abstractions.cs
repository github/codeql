// This file contains auto-generated code.
// Generated from `Microsoft.Data.SqlClient.Extensions.Abstractions, Version=8.0.0.0, Culture=neutral, PublicKeyToken=23ec7fc2d6eaa4a5`.
namespace Microsoft
{
    namespace Data
    {
        namespace SqlClient
        {
            public abstract class SqlAuthenticationInitializer
            {
                protected SqlAuthenticationInitializer() => throw null;
                public abstract void Initialize();
            }
            public enum SqlAuthenticationMethod
            {
                NotSpecified = 0,
                SqlPassword = 1,
                ActiveDirectoryPassword = 2,
                ActiveDirectoryIntegrated = 3,
                ActiveDirectoryInteractive = 4,
                ActiveDirectoryServicePrincipal = 5,
                ActiveDirectoryDeviceCodeFlow = 6,
                ActiveDirectoryManagedIdentity = 7,
                ActiveDirectoryMSI = 8,
                ActiveDirectoryDefault = 9,
                ActiveDirectoryWorkloadIdentity = 10,
            }
            public sealed class SqlAuthenticationParameters
            {
                public Microsoft.Data.SqlClient.SqlAuthenticationMethod AuthenticationMethod { get => throw null; }
                public string Authority { get => throw null; }
                public System.Guid ConnectionId { get => throw null; }
                public int ConnectionTimeout { get => throw null; }
                public SqlAuthenticationParameters(Microsoft.Data.SqlClient.SqlAuthenticationMethod authenticationMethod, string serverName, string databaseName, string resource, string authority, string userId, string password, System.Guid connectionId, int connectionTimeout) => throw null;
                public string DatabaseName { get => throw null; }
                public string Password { get => throw null; }
                public string Resource { get => throw null; }
                public string ServerName { get => throw null; }
                public string UserId { get => throw null; }
            }
            public abstract class SqlAuthenticationProvider
            {
                public abstract System.Threading.Tasks.Task<Microsoft.Data.SqlClient.SqlAuthenticationToken> AcquireTokenAsync(Microsoft.Data.SqlClient.SqlAuthenticationParameters parameters);
                public virtual void BeforeLoad(Microsoft.Data.SqlClient.SqlAuthenticationMethod authenticationMethod) => throw null;
                public virtual void BeforeUnload(Microsoft.Data.SqlClient.SqlAuthenticationMethod authenticationMethod) => throw null;
                protected SqlAuthenticationProvider() => throw null;
                public static Microsoft.Data.SqlClient.SqlAuthenticationProvider GetProvider(Microsoft.Data.SqlClient.SqlAuthenticationMethod authenticationMethod) => throw null;
                public abstract bool IsSupported(Microsoft.Data.SqlClient.SqlAuthenticationMethod authenticationMethod);
                public static bool SetProvider(Microsoft.Data.SqlClient.SqlAuthenticationMethod authenticationMethod, Microsoft.Data.SqlClient.SqlAuthenticationProvider provider) => throw null;
            }
            public sealed class SqlAuthenticationProviderConfigurationSection : System.Configuration.ConfigurationSection
            {
                public string ApplicationClientId { get => throw null; }
                public SqlAuthenticationProviderConfigurationSection() => throw null;
                public string InitializerType { get => throw null; }
                public const string Name = default;
                public System.Configuration.ProviderSettingsCollection Providers { get => throw null; }
                public string UseWamBroker { get => throw null; }
            }
            public abstract class SqlAuthenticationProviderException : System.Exception
            {
                protected SqlAuthenticationProviderException(string message, System.Exception causedBy = default(System.Exception)) => throw null;
                protected SqlAuthenticationProviderException(Microsoft.Data.SqlClient.SqlAuthenticationMethod method, string failureCode, bool shouldRetry, int retryPeriod, string message, System.Exception causedBy = default(System.Exception)) => throw null;
                public string FailureCode { get => throw null; }
                public Microsoft.Data.SqlClient.SqlAuthenticationMethod Method { get => throw null; }
                public int RetryPeriod { get => throw null; }
                public bool ShouldRetry { get => throw null; }
                public override string ToString() => throw null;
            }
            public sealed class SqlAuthenticationToken
            {
                public string AccessToken { get => throw null; }
                public SqlAuthenticationToken(string accessToken, System.DateTimeOffset expiresOn) => throw null;
                public System.DateTimeOffset ExpiresOn { get => throw null; }
            }
            public sealed class SqlClientAuthenticationProviderConfigurationSection : System.Configuration.ConfigurationSection
            {
                public string ApplicationClientId { get => throw null; }
                public SqlClientAuthenticationProviderConfigurationSection() => throw null;
                public string InitializerType { get => throw null; }
                public const string Name = default;
                public System.Configuration.ProviderSettingsCollection Providers { get => throw null; }
                public string UseWamBroker { get => throw null; }
            }
        }
    }
}
