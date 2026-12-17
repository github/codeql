// This file contains auto-generated code.
// Generated from `Microsoft.Data.SqlClient.Internal.Logging, Version=8.0.0.0, Culture=neutral, PublicKeyToken=23ec7fc2d6eaa4a5`.
namespace Microsoft
{
    namespace Data
    {
        namespace SqlClient
        {
            namespace Internal
            {
                public static class EventType
                {
                    public const string ERR = default;
                    public const string INFO = default;
                }
                public struct SqlClientEventScope
                {
                    public static Microsoft.Data.SqlClient.Internal.SqlClientEventScope Create<T0>(string message, T0 args0) => throw null;
                    public static Microsoft.Data.SqlClient.Internal.SqlClientEventScope Create<T0, T1>(string message, T0 args0, T1 args1) => throw null;
                    public static Microsoft.Data.SqlClient.Internal.SqlClientEventScope Create(string className, string memberName = default(string)) => throw null;
                    public static Microsoft.Data.SqlClient.Internal.SqlClientEventScope Create(long scopeId) => throw null;
                    public SqlClientEventScope(long scopeID) => throw null;
                    public void Dispose() => throw null;
                }
                public class SqlClientEventSource : System.Diagnostics.Tracing.EventSource
                {
                    public long AdvancedScopeEnter(string message) => throw null;
                    public void AdvancedScopeLeave(string message) => throw null;
                    public void AdvancedTrace(string message) => throw null;
                    public void AdvancedTraceBin(string message) => throw null;
                    public void AdvancedTraceError(string message) => throw null;
                    public void AdvancedTraceEvent<T0>(string message, T0 args0) => throw null;
                    public void AdvancedTraceEvent<T0, T1>(string message, T0 args0, T1 args1) => throw null;
                    public void AdvancedTraceEvent<T0, T1, T2>(string message, T0 args0, T1 args1, T2 args2) => throw null;
                    public void AdvancedTraceEvent<T0, T1, T2, T3>(string message, T0 args0, T1 args1, T2 args2, T3 args3) => throw null;
                    public void AuthenticationAlways(string message, string source, string connectionId) => throw null;
                    public void AuthenticationCritical(string message, string source, string connectionId) => throw null;
                    public void AuthenticationError(string message, string source, string connectionId) => throw null;
                    public void AuthenticationInformational(string message, string source, string connectionId) => throw null;
                    public void AuthenticationVerbose(string message, string source, string connectionId) => throw null;
                    public void AuthenticationWarning(string message, string source, string connectionId) => throw null;
                    public void BeginExecute(int objectId, string dataSource, string database, string commandText, string message) => throw null;
                    public void CorrelationTrace(string message) => throw null;
                    public void EndExecute(int objectId, int compositestate, int sqlExceptionNumber, string message) => throw null;
                    public bool IsAdvancedTraceBinOn() => throw null;
                    public bool IsAdvancedTraceOn() => throw null;
                    public bool IsCorrelationEnabled() => throw null;
                    public bool IsExecutionTraceEnabled() => throw null;
                    public bool IsNotificationScopeEnabled() => throw null;
                    public bool IsNotificationTraceEnabled() => throw null;
                    public bool IsPoolerScopeEnabled() => throw null;
                    public bool IsPoolerTraceEnabled() => throw null;
                    public bool IsScopeEnabled() => throw null;
                    public bool IsSNIScopeEnabled() => throw null;
                    public bool IsSNITraceEnabled() => throw null;
                    public bool IsStateDumpEnabled() => throw null;
                    public bool IsTraceEnabled() => throw null;
                    public class Keywords
                    {
                        public const System.Diagnostics.Tracing.EventKeywords AdvancedTrace = default;
                        public const System.Diagnostics.Tracing.EventKeywords AdvancedTraceBin = default;
                        public const System.Diagnostics.Tracing.EventKeywords AuthenticationTrace = default;
                        public const System.Diagnostics.Tracing.EventKeywords CorrelationTrace = default;
                        public Keywords() => throw null;
                        public const System.Diagnostics.Tracing.EventKeywords ExecutionTrace = default;
                        public const System.Diagnostics.Tracing.EventKeywords NotificationScope = default;
                        public const System.Diagnostics.Tracing.EventKeywords NotificationTrace = default;
                        public const System.Diagnostics.Tracing.EventKeywords PoolerScope = default;
                        public const System.Diagnostics.Tracing.EventKeywords PoolerTrace = default;
                        public const System.Diagnostics.Tracing.EventKeywords Scope = default;
                        public const System.Diagnostics.Tracing.EventKeywords SNIScope = default;
                        public const System.Diagnostics.Tracing.EventKeywords SNITrace = default;
                        public const System.Diagnostics.Tracing.EventKeywords StateDump = default;
                        public const System.Diagnostics.Tracing.EventKeywords Trace = default;
                    }
                    public static readonly Microsoft.Data.SqlClient.Internal.SqlClientEventSource Log;
                    public long NotificationScopeEnter(string message) => throw null;
                    public void NotificationScopeLeave(string message) => throw null;
                    public void NotificationTrace(string message) => throw null;
                    public void NotificationTraceEvent<T0, T1>(string message, T0 args0, T1 args1) => throw null;
                    protected override void OnEventCommand(System.Diagnostics.Tracing.EventCommandEventArgs command) => throw null;
                    public static System.Action OnEventSourceEnabled { get => throw null; set { } }
                    public long PoolerScopeEnter(string message) => throw null;
                    public void PoolerScopeLeave(string message) => throw null;
                    public void PoolerTrace(string message) => throw null;
                    public long ScopeEnter(string message) => throw null;
                    public void ScopeLeave(string message) => throw null;
                    public long SNIScopeEnter(string message) => throw null;
                    public void SNIScopeLeave(string message) => throw null;
                    public void SNITrace(string message) => throw null;
                    public void StateDump(string message) => throw null;
                    public void StateDumpEvent<T0, T1>(string message, T0 args0, T1 args1) => throw null;
                    public void StateDumpEvent<T0, T1, T2>(string message, T0 args0, T1 args1, T2 args2) => throw null;
                    public static class Tasks
                    {
                        public const System.Diagnostics.Tracing.EventTask ExecuteCommand = default;
                        public const System.Diagnostics.Tracing.EventTask NotificationScope = default;
                        public const System.Diagnostics.Tracing.EventTask PoolerScope = default;
                        public const System.Diagnostics.Tracing.EventTask Scope = default;
                        public const System.Diagnostics.Tracing.EventTask SNIScope = default;
                    }
                    public void Trace(string message) => throw null;
                    public void TraceEvent<T0, T1>(string message, T0 args0, T1 args1) => throw null;
                    public void TraceEvent<T0, T1, T2>(string message, T0 args0, T1 args1, T2 args2) => throw null;
                    public void TraceEvent<T0, T1, T2, T3>(string message, T0 args0, T1 args1, T2 args2, T3 args3) => throw null;
                    public long TryAdvancedScopeEnterEvent<T0>(string message, T0 args0) => throw null;
                    public void TryAdvancedTraceBinEvent<T0, T1, T2>(string message, T0 args0, T1 args1, T2 args2) => throw null;
                    public void TryAdvancedTraceErrorEvent<T0, T1, T2, T3, T4>(string message, T0 args0, T1 args1, T2 args2, T3 args3, T4 args4) => throw null;
                    public void TryAdvancedTraceEvent(string message) => throw null;
                    public void TryAdvancedTraceEvent<T0>(string message, T0 args0) => throw null;
                    public void TryAdvancedTraceEvent<T0, T1>(string message, T0 args0, T1 args1) => throw null;
                    public void TryAdvancedTraceEvent<T0, T1, T2>(string message, T0 args0, T1 args1, T2 args2) => throw null;
                    public void TryAdvancedTraceEvent<T0, T1, T2, T3>(string message, T0 args0, T1 args1, T2 args2, T3 args3) => throw null;
                    public void TryAdvancedTraceEvent<T0, T1, T2, T3, T4>(string message, T0 args0, T1 args1, T2 args2, T3 args3, T4 args4) => throw null;
                    public void TryAdvancedTraceEvent<T0, T1, T2, T3, T4, T5>(string message, T0 args0, T1 args1, T2 args2, T3 args3, T4 args4, T5 args5) => throw null;
                    public void TryAdvancedTraceEvent<T0, T1, T2, T3, T4, T5, T6, T7>(string message, T0 args0, T1 args1, T2 args2, T3 args3, T4 args4, T5 args5, T6 args6, T7 args7) => throw null;
                    public void TryAdvancedTraceEvent<T0, T1, T2, T3, T4, T5, T6>(string message, T0 args0, T1 args1, T2 args2, T3 args3, T4 args4, T5 args5, T6 args6) => throw null;
                    public void TryAdvanceScopeLeave(long scopeId) => throw null;
                    public void TryAuthTraceEvent(System.Diagnostics.Tracing.EventLevel level, string message, string source, System.Guid connectionId) => throw null;
                    public void TryBeginExecuteEvent(int objectId, string dataSource, string database, string commandText, System.Guid? connectionId, string memberName = default(string)) => throw null;
                    public void TryCorrelationTraceEvent(string message) => throw null;
                    public void TryCorrelationTraceEvent<T0>(string message, T0 args0) => throw null;
                    public void TryCorrelationTraceEvent<T0, T1>(string message, T0 args0, T1 args1) => throw null;
                    public void TryCorrelationTraceEvent<T0, T1, T2>(string message, T0 args0, T1 args1, T2 args2) => throw null;
                    public void TryCorrelationTraceEvent<T0, T1, T2, T3>(string message, T0 args0, T1 args1, T2 args2, T3 args3) => throw null;
                    public void TryCorrelationTraceEvent<T0, T1, T2, T3, T4>(string message, T0 args0, T1 args1, T2 args2, T3 args3, T4 args4) => throw null;
                    public void TryCorrelationTraceEvent<T0, T1, T2, T3, T4, T5>(string message, T0 args0, T1 args1, T2 args2, T3 args3, T4 args4, T5 args5) => throw null;
                    public void TryEndExecuteEvent(int objectId, int compositeState, int sqlExceptionNumber, System.Guid? connectionId, string memberName = default(string)) => throw null;
                    public long TryNotificationScopeEnterEvent<T0>(string message, T0 args0) => throw null;
                    public long TryNotificationScopeEnterEvent<T0, T1>(string message, T0 args0, T1 args1) => throw null;
                    public long TryNotificationScopeEnterEvent<T0, T1, T2>(string message, T0 args0, T1 args1, T2 args2) => throw null;
                    public long TryNotificationScopeEnterEvent<T0, T1, T2, T3>(string message, T0 args0, T1 args1, T2 args2, T3 args3) => throw null;
                    public void TryNotificationScopeLeaveEvent(long scopeId) => throw null;
                    public void TryNotificationTraceEvent(string message) => throw null;
                    public void TryNotificationTraceEvent<T0>(string message, T0 args0) => throw null;
                    public void TryNotificationTraceEvent<T0, T1>(string message, T0 args0, T1 args1) => throw null;
                    public void TryNotificationTraceEvent<T0, T1, T2>(string message, T0 args0, T1 args1, T2 args2) => throw null;
                    public void TryNotificationTraceEvent<T0, T1, T2, T3>(string message, T0 args0, T1 args1, T2 args2, T3 args3) => throw null;
                    public long TryPoolerScopeEnterEvent<T0>(string message, T0 args0) => throw null;
                    public void TryPoolerScopeLeaveEvent(long scopeId) => throw null;
                    public void TryPoolerTraceEvent(string message) => throw null;
                    public void TryPoolerTraceEvent<T0>(string message, T0 args0) => throw null;
                    public void TryPoolerTraceEvent<T0, T1>(string message, T0 args0, T1 args1) => throw null;
                    public void TryPoolerTraceEvent<T0, T1, T2>(string message, T0 args0, T1 args1, T2 args2) => throw null;
                    public void TryPoolerTraceEvent<T0, T1, T2, T3>(string message, T0 args0, T1 args1, T2 args2, T3 args3) => throw null;
                    public long TryScopeEnterEvent(string className, string memberName = default(string)) => throw null;
                    public long TryScopeEnterEvent<T0>(string message, T0 args0) => throw null;
                    public long TryScopeEnterEvent<T0, T1>(string message, T0 args0, T1 args1) => throw null;
                    public long TryScopeEnterEvent<T0, T1, T2>(string message, T0 args0, T1 args1, T2 args2) => throw null;
                    public long TryScopeEnterEvent<T0, T1, T2, T3>(string message, T0 args0, T1 args1, T2 args2, T3 args3) => throw null;
                    public void TryScopeLeaveEvent(long scopeId) => throw null;
                    public long TrySNIScopeEnterEvent(string className, string memberName = default(string)) => throw null;
                    public void TrySNIScopeLeaveEvent(long scopeId) => throw null;
                    public void TrySNITraceEvent(string className, string eventType, string message, string memberName = default(string)) => throw null;
                    public void TrySNITraceEvent<T0>(string className, string eventType, string message, T0 args0, string memberName = default(string)) => throw null;
                    public void TrySNITraceEvent<T0, T1>(string className, string eventType, string message, T0 args0, T1 args1, string memberName = default(string)) => throw null;
                    public void TrySNITraceEvent<T0, T1, T2>(string className, string eventType, string message, T0 args0, T1 args1, T2 args2, string memberName = default(string)) => throw null;
                    public void TrySNITraceEvent<T0, T1, T2, T3>(string className, string eventType, string message, T0 args0, T1 args1, T2 args2, T3 args3, string memberName = default(string)) => throw null;
                    public void TrySNITraceEvent<T0, T1, T2, T3, T4>(string className, string eventType, string message, T0 args0, T1 args1, T2 args2, T3 args3, T4 args4, string memberName = default(string)) => throw null;
                    public void TrySNITraceEvent<T0, T1, T2, T3, T4, T5>(string className, string eventType, string message, T0 args0, T1 args1, T2 args2, T3 args3, T4 args4, T5 args5, string memberName = default(string)) => throw null;
                    public void TryTraceEvent(string message) => throw null;
                    public void TryTraceEvent<T0>(string message, T0 args0) => throw null;
                    public void TryTraceEvent<T0, T1>(string message, T0 args0, T1 args1) => throw null;
                    public void TryTraceEvent<T0, T1, T2>(string message, T0 args0, T1 args1, T2 args2) => throw null;
                    public void TryTraceEvent<T0, T1, T2, T3>(string message, T0 args0, T1 args1, T2 args2, T3 args3) => throw null;
                    public void TryTraceEvent<T0, T1, T2, T3, T4>(string message, T0 args0, T1 args1, T2 args2, T3 args3, T4 args4) => throw null;
                    public void TryTraceEvent<T0, T1, T2, T3, T4, T5>(string message, T0 args0, T1 args1, T2 args2, T3 args3, T4 args4, T5 args5) => throw null;
                    public void TryTraceEvent<T0, T1, T2, T3, T4, T5, T6>(string message, T0 args0, T1 args1, T2 args2, T3 args3, T4 args4, T5 args5, T6 arg6) => throw null;
                    public static bool WasEnabled { get => throw null; }
                }
                public struct SqlClientSNIEventScope : System.IDisposable
                {
                    public static Microsoft.Data.SqlClient.Internal.SqlClientSNIEventScope Create(string className, string memberName = default(string)) => throw null;
                    public SqlClientSNIEventScope(long scopeID) => throw null;
                    public void Dispose() => throw null;
                }
            }
        }
    }
}
