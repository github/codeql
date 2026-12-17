// This file contains auto-generated code.
// Generated from `Amazon.Lambda.Core, Version=1.0.0.0, Culture=neutral, PublicKeyToken=885c28607f98e604`.
namespace Amazon
{
    namespace Lambda
    {
        namespace Core
        {
            public interface IClientApplication
            {
                string AppPackageName { get; }
                string AppTitle { get; }
                string AppVersionCode { get; }
                string AppVersionName { get; }
                string InstallationId { get; }
            }
            public interface IClientContext
            {
                Amazon.Lambda.Core.IClientApplication Client { get; }
                System.Collections.Generic.IDictionary<string, string> Custom { get; }
                System.Collections.Generic.IDictionary<string, string> Environment { get; }
            }
            public interface ICognitoIdentity
            {
                string IdentityId { get; }
                string IdentityPoolId { get; }
            }
            public interface ILambdaContext
            {
                string AwsRequestId { get; }
                Amazon.Lambda.Core.IClientContext ClientContext { get; }
                string FunctionName { get; }
                string FunctionVersion { get; }
                Amazon.Lambda.Core.ICognitoIdentity Identity { get; }
                string InvokedFunctionArn { get; }
                Amazon.Lambda.Core.ILambdaLogger Logger { get; }
                string LogGroupName { get; }
                string LogStreamName { get; }
                int MemoryLimitInMB { get; }
                System.TimeSpan RemainingTime { get; }
                virtual Amazon.Lambda.Core.ILambdaSerializer Serializer { get => throw null; }
                virtual string TenantId { get => throw null; }
                virtual string TraceId { get => throw null; }
                virtual System.Collections.Generic.IReadOnlyDictionary<string, string> W3C { get => throw null; }
            }
            public interface ILambdaLogger
            {
                void Log(string message);
                virtual void Log(string level, string message) => throw null;
                virtual void Log(Amazon.Lambda.Core.LogLevel level, string message) => throw null;
                virtual void Log(string level, string message, params object[] args) => throw null;
                virtual void Log(string level, System.Exception exception, string message, params object[] args) => throw null;
                virtual void Log(Amazon.Lambda.Core.LogLevel level, string message, params object[] args) => throw null;
                virtual void Log(Amazon.Lambda.Core.LogLevel level, System.Exception exception, string message, params object[] args) => throw null;
                virtual void LogCritical(string message) => throw null;
                virtual void LogCritical(string message, params object[] args) => throw null;
                virtual void LogCritical(System.Exception exception, string message, params object[] args) => throw null;
                virtual void LogDebug(string message) => throw null;
                virtual void LogDebug(string message, params object[] args) => throw null;
                virtual void LogDebug(System.Exception exception, string message, params object[] args) => throw null;
                virtual void LogError(string message) => throw null;
                virtual void LogError(string message, params object[] args) => throw null;
                virtual void LogError(System.Exception exception, string message, params object[] args) => throw null;
                virtual void LogInformation(string message) => throw null;
                virtual void LogInformation(string message, params object[] args) => throw null;
                virtual void LogInformation(System.Exception exception, string message, params object[] args) => throw null;
                void LogLine(string message);
                virtual void LogTrace(string message) => throw null;
                virtual void LogTrace(string message, params object[] args) => throw null;
                virtual void LogTrace(System.Exception exception, string message, params object[] args) => throw null;
                virtual void LogWarning(string message) => throw null;
                virtual void LogWarning(string message, params object[] args) => throw null;
                virtual void LogWarning(System.Exception exception, string message, params object[] args) => throw null;
            }
            public interface ILambdaSerializer
            {
                T Deserialize<T>(System.IO.Stream requestStream);
                void Serialize<T>(T response, System.IO.Stream responseStream);
            }
            public static class LambdaLogger
            {
                public static void ConfigureStructuredLogging(Amazon.Lambda.Core.StructuredLoggingOptions options) => throw null;
                public static void Log(string message) => throw null;
                public static void Log(string level, string message, params object[] args) => throw null;
                public static void Log(Amazon.Lambda.Core.LogLevel level, string message, params object[] args) => throw null;
                public static void Log(string level, System.Exception exception, string message, params object[] args) => throw null;
                public static void Log(Amazon.Lambda.Core.LogLevel level, System.Exception exception, string message, params object[] args) => throw null;
            }
            [System.AttributeUsage((System.AttributeTargets)65, AllowMultiple = false)]
            public sealed class LambdaSerializerAttribute : System.Attribute
            {
                public LambdaSerializerAttribute(System.Type serializerType) => throw null;
                public System.Type SerializerType { get => throw null; set { } }
            }
            public class LambdaTraceProvider
            {
                public LambdaTraceProvider() => throw null;
                public static string CurrentTraceId { get => throw null; }
            }
            public enum LogLevel
            {
                Trace = 0,
                Debug = 1,
                Information = 2,
                Warning = 3,
                Error = 4,
                Critical = 5,
            }
            namespace ResponseStreaming
            {
                public class HttpResponseStreamPrelude
                {
                    public System.Collections.Generic.IList<string> Cookies { get => throw null; set { } }
                    public HttpResponseStreamPrelude() => throw null;
                    public System.Collections.Generic.IDictionary<string, string> Headers { get => throw null; set { } }
                    public System.Collections.Generic.IDictionary<string, System.Collections.Generic.IList<string>> MultiValueHeaders { get => throw null; set { } }
                    public System.Net.HttpStatusCode? StatusCode { get => throw null; set { } }
                }
                public class LambdaResponseStream : System.IO.Stream
                {
                    public long BytesWritten { get => throw null; }
                    public override bool CanRead { get => throw null; }
                    public override bool CanSeek { get => throw null; }
                    public override bool CanWrite { get => throw null; }
                    public override void Flush() => throw null;
                    public override long Length { get => throw null; }
                    public override long Position { get => throw null; set { } }
                    public override int Read(byte[] buffer, int offset, int count) => throw null;
                    public override System.Threading.Tasks.Task<int> ReadAsync(byte[] buffer, int offset, int count, System.Threading.CancellationToken cancellationToken) => throw null;
                    public override long Seek(long offset, System.IO.SeekOrigin origin) => throw null;
                    public override void SetLength(long value) => throw null;
                    public override void Write(byte[] buffer, int offset, int count) => throw null;
                    public System.Threading.Tasks.Task WriteAsync(byte[] buffer, System.Threading.CancellationToken cancellationToken = default(System.Threading.CancellationToken)) => throw null;
                    public override System.Threading.Tasks.Task WriteAsync(byte[] buffer, int offset, int count, System.Threading.CancellationToken cancellationToken = default(System.Threading.CancellationToken)) => throw null;
                }
                public class LambdaResponseStreamFactory
                {
                    public static Amazon.Lambda.Core.ResponseStreaming.LambdaResponseStream CreateHttpStream(Amazon.Lambda.Core.ResponseStreaming.HttpResponseStreamPrelude prelude) => throw null;
                    public static Amazon.Lambda.Core.ResponseStreaming.LambdaResponseStream CreateStream() => throw null;
                    public LambdaResponseStreamFactory() => throw null;
                }
            }
            public static class SnapshotRestore
            {
                public static void RegisterAfterRestore(System.Func<System.Threading.Tasks.ValueTask> afterRestoreAction) => throw null;
                public static void RegisterBeforeSnapshot(System.Func<System.Threading.Tasks.ValueTask> beforeSnapshotAction) => throw null;
            }
            public class StructuredLoggingOptions
            {
                public StructuredLoggingOptions() => throw null;
                public System.Text.Json.JsonSerializerOptions OverrideSerializerOptions { get => throw null; set { } }
            }
        }
    }
}
