// This file contains auto-generated code.
// Generated from `System.Net.NameResolution, Version=11.0.0.0, Culture=neutral, PublicKeyToken=b03f5f7f11d50a3a`.
namespace System
{
    namespace Net
    {
        public struct AddressRecord
        {
            public System.Net.IPAddress Address { get => throw null; }
            public System.TimeSpan Ttl { get => throw null; }
        }
        public struct CNameRecord
        {
            public string CanonicalName { get => throw null; }
            public System.TimeSpan Ttl { get => throw null; }
        }
        public static class Dns
        {
            public static System.IAsyncResult BeginGetHostAddresses(string hostNameOrAddress, System.AsyncCallback requestCallback, object state) => throw null;
            public static System.IAsyncResult BeginGetHostByName(string hostName, System.AsyncCallback requestCallback, object stateObject) => throw null;
            public static System.IAsyncResult BeginGetHostEntry(System.Net.IPAddress address, System.AsyncCallback requestCallback, object stateObject) => throw null;
            public static System.IAsyncResult BeginGetHostEntry(string hostNameOrAddress, System.AsyncCallback requestCallback, object stateObject) => throw null;
            public static System.IAsyncResult BeginResolve(string hostName, System.AsyncCallback requestCallback, object stateObject) => throw null;
            public static System.Net.IPAddress[] EndGetHostAddresses(System.IAsyncResult asyncResult) => throw null;
            public static System.Net.IPHostEntry EndGetHostByName(System.IAsyncResult asyncResult) => throw null;
            public static System.Net.IPHostEntry EndGetHostEntry(System.IAsyncResult asyncResult) => throw null;
            public static System.Net.IPHostEntry EndResolve(System.IAsyncResult asyncResult) => throw null;
            public static System.Net.IPAddress[] GetHostAddresses(string hostNameOrAddress) => throw null;
            public static System.Net.IPAddress[] GetHostAddresses(string hostNameOrAddress, System.Net.Sockets.AddressFamily family) => throw null;
            public static System.Threading.Tasks.Task<System.Net.IPAddress[]> GetHostAddressesAsync(string hostNameOrAddress) => throw null;
            public static System.Threading.Tasks.Task<System.Net.IPAddress[]> GetHostAddressesAsync(string hostNameOrAddress, System.Net.Sockets.AddressFamily family, System.Threading.CancellationToken cancellationToken = default(System.Threading.CancellationToken)) => throw null;
            public static System.Threading.Tasks.Task<System.Net.IPAddress[]> GetHostAddressesAsync(string hostNameOrAddress, System.Threading.CancellationToken cancellationToken) => throw null;
            public static System.Net.IPHostEntry GetHostByAddress(System.Net.IPAddress address) => throw null;
            public static System.Net.IPHostEntry GetHostByAddress(string address) => throw null;
            public static System.Net.IPHostEntry GetHostByName(string hostName) => throw null;
            public static System.Net.IPHostEntry GetHostEntry(System.Net.IPAddress address) => throw null;
            public static System.Net.IPHostEntry GetHostEntry(string hostNameOrAddress) => throw null;
            public static System.Net.IPHostEntry GetHostEntry(string hostNameOrAddress, System.Net.Sockets.AddressFamily family) => throw null;
            public static System.Threading.Tasks.Task<System.Net.IPHostEntry> GetHostEntryAsync(System.Net.IPAddress address) => throw null;
            public static System.Threading.Tasks.Task<System.Net.IPHostEntry> GetHostEntryAsync(string hostNameOrAddress) => throw null;
            public static System.Threading.Tasks.Task<System.Net.IPHostEntry> GetHostEntryAsync(string hostNameOrAddress, System.Net.Sockets.AddressFamily family, System.Threading.CancellationToken cancellationToken = default(System.Threading.CancellationToken)) => throw null;
            public static System.Threading.Tasks.Task<System.Net.IPHostEntry> GetHostEntryAsync(string hostNameOrAddress, System.Threading.CancellationToken cancellationToken) => throw null;
            public static string GetHostName() => throw null;
            public static System.Net.IPHostEntry Resolve(string hostName) => throw null;
            public static System.Net.DnsResult<System.Net.AddressRecord> ResolveAddresses(string name) => throw null;
            public static System.Net.DnsResult<System.Net.AddressRecord> ResolveAddresses(string name, System.Net.Sockets.AddressFamily addressFamily) => throw null;
            public static System.Threading.Tasks.Task<System.Net.DnsResult<System.Net.AddressRecord>> ResolveAddressesAsync(string name, System.Net.Sockets.AddressFamily addressFamily, System.Threading.CancellationToken cancellationToken = default(System.Threading.CancellationToken)) => throw null;
            public static System.Threading.Tasks.Task<System.Net.DnsResult<System.Net.AddressRecord>> ResolveAddressesAsync(string name, System.Threading.CancellationToken cancellationToken = default(System.Threading.CancellationToken)) => throw null;
            public static System.Net.DnsResult<System.Net.CNameRecord> ResolveCName(string name) => throw null;
            public static System.Threading.Tasks.Task<System.Net.DnsResult<System.Net.CNameRecord>> ResolveCNameAsync(string name, System.Threading.CancellationToken cancellationToken = default(System.Threading.CancellationToken)) => throw null;
            public static System.Net.DnsResult<System.Net.MxRecord> ResolveMx(string name) => throw null;
            public static System.Threading.Tasks.Task<System.Net.DnsResult<System.Net.MxRecord>> ResolveMxAsync(string name, System.Threading.CancellationToken cancellationToken = default(System.Threading.CancellationToken)) => throw null;
            public static System.Net.DnsResult<System.Net.NsRecord> ResolveNs(string name) => throw null;
            public static System.Threading.Tasks.Task<System.Net.DnsResult<System.Net.NsRecord>> ResolveNsAsync(string name, System.Threading.CancellationToken cancellationToken = default(System.Threading.CancellationToken)) => throw null;
            public static System.Net.DnsResult<System.Net.PtrRecord> ResolvePtr(System.Net.IPAddress address) => throw null;
            public static System.Net.DnsResult<System.Net.PtrRecord> ResolvePtr(string name) => throw null;
            public static System.Threading.Tasks.Task<System.Net.DnsResult<System.Net.PtrRecord>> ResolvePtrAsync(System.Net.IPAddress address, System.Threading.CancellationToken cancellationToken = default(System.Threading.CancellationToken)) => throw null;
            public static System.Threading.Tasks.Task<System.Net.DnsResult<System.Net.PtrRecord>> ResolvePtrAsync(string name, System.Threading.CancellationToken cancellationToken = default(System.Threading.CancellationToken)) => throw null;
            public static System.Net.DnsResult<System.Net.SrvRecord> ResolveSrv(string name) => throw null;
            public static System.Threading.Tasks.Task<System.Net.DnsResult<System.Net.SrvRecord>> ResolveSrvAsync(string name, System.Threading.CancellationToken cancellationToken = default(System.Threading.CancellationToken)) => throw null;
            public static System.Net.DnsResult<System.Net.TxtRecord> ResolveTxt(string name) => throw null;
            public static System.Threading.Tasks.Task<System.Net.DnsResult<System.Net.TxtRecord>> ResolveTxtAsync(string name, System.Threading.CancellationToken cancellationToken = default(System.Threading.CancellationToken)) => throw null;
        }
        public sealed class DnsResolver : System.IAsyncDisposable, System.IDisposable
        {
            public DnsResolver() => throw null;
            public DnsResolver(System.Net.DnsResolverOptions options) => throw null;
            public void Dispose() => throw null;
            public System.Threading.Tasks.ValueTask DisposeAsync() => throw null;
            public System.Net.DnsResult<System.Net.AddressRecord> ResolveAddresses(string name) => throw null;
            public System.Net.DnsResult<System.Net.AddressRecord> ResolveAddresses(string name, System.Net.Sockets.AddressFamily addressFamily) => throw null;
            public System.Threading.Tasks.Task<System.Net.DnsResult<System.Net.AddressRecord>> ResolveAddressesAsync(string name, System.Net.Sockets.AddressFamily addressFamily, System.Threading.CancellationToken cancellationToken = default(System.Threading.CancellationToken)) => throw null;
            public System.Threading.Tasks.Task<System.Net.DnsResult<System.Net.AddressRecord>> ResolveAddressesAsync(string name, System.Threading.CancellationToken cancellationToken = default(System.Threading.CancellationToken)) => throw null;
            public System.Net.DnsResult<System.Net.CNameRecord> ResolveCName(string name) => throw null;
            public System.Threading.Tasks.Task<System.Net.DnsResult<System.Net.CNameRecord>> ResolveCNameAsync(string name, System.Threading.CancellationToken cancellationToken = default(System.Threading.CancellationToken)) => throw null;
            public System.Net.DnsResult<System.Net.MxRecord> ResolveMx(string name) => throw null;
            public System.Threading.Tasks.Task<System.Net.DnsResult<System.Net.MxRecord>> ResolveMxAsync(string name, System.Threading.CancellationToken cancellationToken = default(System.Threading.CancellationToken)) => throw null;
            public System.Net.DnsResult<System.Net.NsRecord> ResolveNs(string name) => throw null;
            public System.Threading.Tasks.Task<System.Net.DnsResult<System.Net.NsRecord>> ResolveNsAsync(string name, System.Threading.CancellationToken cancellationToken = default(System.Threading.CancellationToken)) => throw null;
            public System.Net.DnsResult<System.Net.PtrRecord> ResolvePtr(System.Net.IPAddress address) => throw null;
            public System.Net.DnsResult<System.Net.PtrRecord> ResolvePtr(string name) => throw null;
            public System.Threading.Tasks.Task<System.Net.DnsResult<System.Net.PtrRecord>> ResolvePtrAsync(System.Net.IPAddress address, System.Threading.CancellationToken cancellationToken = default(System.Threading.CancellationToken)) => throw null;
            public System.Threading.Tasks.Task<System.Net.DnsResult<System.Net.PtrRecord>> ResolvePtrAsync(string name, System.Threading.CancellationToken cancellationToken = default(System.Threading.CancellationToken)) => throw null;
            public System.Net.DnsResult<System.Net.SrvRecord> ResolveSrv(string name) => throw null;
            public System.Threading.Tasks.Task<System.Net.DnsResult<System.Net.SrvRecord>> ResolveSrvAsync(string name, System.Threading.CancellationToken cancellationToken = default(System.Threading.CancellationToken)) => throw null;
            public System.Net.DnsResult<System.Net.TxtRecord> ResolveTxt(string name) => throw null;
            public System.Threading.Tasks.Task<System.Net.DnsResult<System.Net.TxtRecord>> ResolveTxtAsync(string name, System.Threading.CancellationToken cancellationToken = default(System.Threading.CancellationToken)) => throw null;
        }
        public sealed class DnsResolverOptions
        {
            public DnsResolverOptions() => throw null;
            public System.Collections.Generic.IList<System.Net.IPEndPoint> Servers { get => throw null; set { } }
        }
        public enum DnsResponseCode : ushort
        {
            NoError = 0,
            FormatError = 1,
            ServerFailure = 2,
            NxDomain = 3,
            NotImplemented = 4,
            Refused = 5,
        }
        public struct DnsResult<T>
        {
            public System.TimeSpan NegativeCacheTtl { get => throw null; }
            public System.Collections.Generic.IReadOnlyList<T> Records { get => throw null; }
            public System.Net.DnsResponseCode ResponseCode { get => throw null; }
        }
        public class IPHostEntry
        {
            public System.Net.IPAddress[] AddressList { get => throw null; set { } }
            public string[] Aliases { get => throw null; set { } }
            public IPHostEntry() => throw null;
            public string HostName { get => throw null; set { } }
        }
        public struct MxRecord
        {
            public string Exchange { get => throw null; }
            public ushort Preference { get => throw null; }
            public System.TimeSpan Ttl { get => throw null; }
        }
        public struct NsRecord
        {
            public string Name { get => throw null; }
            public System.TimeSpan Ttl { get => throw null; }
        }
        public struct PtrRecord
        {
            public string Name { get => throw null; }
            public System.TimeSpan Ttl { get => throw null; }
        }
        public struct SrvRecord
        {
            public System.Collections.Generic.IReadOnlyList<System.Net.AddressRecord> Addresses { get => throw null; }
            public ushort Port { get => throw null; }
            public ushort Priority { get => throw null; }
            public string Target { get => throw null; }
            public System.TimeSpan Ttl { get => throw null; }
            public ushort Weight { get => throw null; }
        }
        public struct TxtRecord
        {
            public System.TimeSpan Ttl { get => throw null; }
            public System.Collections.Generic.IReadOnlyList<string> Values { get => throw null; }
        }
    }
}
