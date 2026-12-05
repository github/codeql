// This file contains auto-generated code.
// Generated from `Microsoft.Extensions.Diagnostics.Abstractions, Version=11.0.0.0, Culture=neutral, PublicKeyToken=adb9793829ddae60`.
namespace Microsoft
{
    namespace Extensions
    {
        namespace Diagnostics
        {
            namespace Metrics
            {
                public interface IMetricsBuilder
                {
                    Microsoft.Extensions.DependencyInjection.IServiceCollection Services { get; }
                }
                public interface IMetricsListener
                {
                    Microsoft.Extensions.Diagnostics.Metrics.MeasurementHandlers GetMeasurementHandlers();
                    void Initialize(Microsoft.Extensions.Diagnostics.Metrics.IObservableInstrumentsSource source);
                    bool InstrumentPublished(System.Diagnostics.Metrics.Instrument instrument, out object userState);
                    void MeasurementsCompleted(System.Diagnostics.Metrics.Instrument instrument, object userState);
                    string Name { get; }
                }
                public class InstrumentRule
                {
                    public InstrumentRule(string meterName, string instrumentName, string listenerName, Microsoft.Extensions.Diagnostics.Metrics.MeterScope scopes, bool enable) => throw null;
                    public bool Enable { get => throw null; }
                    public string InstrumentName { get => throw null; }
                    public string ListenerName { get => throw null; }
                    public string MeterName { get => throw null; }
                    public Microsoft.Extensions.Diagnostics.Metrics.MeterScope Scopes { get => throw null; }
                }
                public interface IObservableInstrumentsSource
                {
                    void RecordObservableInstruments();
                }
                public class MeasurementHandlers
                {
                    public System.Diagnostics.Metrics.MeasurementCallback<byte> ByteHandler { get => throw null; set { } }
                    public MeasurementHandlers() => throw null;
                    public System.Diagnostics.Metrics.MeasurementCallback<decimal> DecimalHandler { get => throw null; set { } }
                    public System.Diagnostics.Metrics.MeasurementCallback<double> DoubleHandler { get => throw null; set { } }
                    public System.Diagnostics.Metrics.MeasurementCallback<float> FloatHandler { get => throw null; set { } }
                    public System.Diagnostics.Metrics.MeasurementCallback<int> IntHandler { get => throw null; set { } }
                    public System.Diagnostics.Metrics.MeasurementCallback<long> LongHandler { get => throw null; set { } }
                    public System.Diagnostics.Metrics.MeasurementCallback<short> ShortHandler { get => throw null; set { } }
                }
                [System.Flags]
                public enum MeterScope
                {
                    None = 0,
                    Global = 1,
                    Local = 2,
                }
                public static partial class MetricsBuilderExtensions
                {
                    public static Microsoft.Extensions.Diagnostics.Metrics.IMetricsBuilder AddListener<T>(this Microsoft.Extensions.Diagnostics.Metrics.IMetricsBuilder builder) where T : class, Microsoft.Extensions.Diagnostics.Metrics.IMetricsListener => throw null;
                    public static Microsoft.Extensions.Diagnostics.Metrics.IMetricsBuilder AddListener(this Microsoft.Extensions.Diagnostics.Metrics.IMetricsBuilder builder, Microsoft.Extensions.Diagnostics.Metrics.IMetricsListener listener) => throw null;
                    public static Microsoft.Extensions.Diagnostics.Metrics.IMetricsBuilder ClearListeners(this Microsoft.Extensions.Diagnostics.Metrics.IMetricsBuilder builder) => throw null;
                    public static Microsoft.Extensions.Diagnostics.Metrics.IMetricsBuilder DisableMetrics(this Microsoft.Extensions.Diagnostics.Metrics.IMetricsBuilder builder, string meterName) => throw null;
                    public static Microsoft.Extensions.Diagnostics.Metrics.IMetricsBuilder DisableMetrics(this Microsoft.Extensions.Diagnostics.Metrics.IMetricsBuilder builder, string meterName, string instrumentName = default(string), string listenerName = default(string), Microsoft.Extensions.Diagnostics.Metrics.MeterScope scopes = default(Microsoft.Extensions.Diagnostics.Metrics.MeterScope)) => throw null;
                    public static Microsoft.Extensions.Diagnostics.Metrics.MetricsOptions DisableMetrics(this Microsoft.Extensions.Diagnostics.Metrics.MetricsOptions options, string meterName) => throw null;
                    public static Microsoft.Extensions.Diagnostics.Metrics.MetricsOptions DisableMetrics(this Microsoft.Extensions.Diagnostics.Metrics.MetricsOptions options, string meterName, string instrumentName = default(string), string listenerName = default(string), Microsoft.Extensions.Diagnostics.Metrics.MeterScope scopes = default(Microsoft.Extensions.Diagnostics.Metrics.MeterScope)) => throw null;
                    public static Microsoft.Extensions.Diagnostics.Metrics.IMetricsBuilder EnableMetrics(this Microsoft.Extensions.Diagnostics.Metrics.IMetricsBuilder builder, string meterName) => throw null;
                    public static Microsoft.Extensions.Diagnostics.Metrics.IMetricsBuilder EnableMetrics(this Microsoft.Extensions.Diagnostics.Metrics.IMetricsBuilder builder, string meterName, string instrumentName = default(string), string listenerName = default(string), Microsoft.Extensions.Diagnostics.Metrics.MeterScope scopes = default(Microsoft.Extensions.Diagnostics.Metrics.MeterScope)) => throw null;
                    public static Microsoft.Extensions.Diagnostics.Metrics.MetricsOptions EnableMetrics(this Microsoft.Extensions.Diagnostics.Metrics.MetricsOptions options, string meterName) => throw null;
                    public static Microsoft.Extensions.Diagnostics.Metrics.MetricsOptions EnableMetrics(this Microsoft.Extensions.Diagnostics.Metrics.MetricsOptions options, string meterName, string instrumentName = default(string), string listenerName = default(string), Microsoft.Extensions.Diagnostics.Metrics.MeterScope scopes = default(Microsoft.Extensions.Diagnostics.Metrics.MeterScope)) => throw null;
                }
                public class MetricsOptions
                {
                    public MetricsOptions() => throw null;
                    public System.Collections.Generic.IList<Microsoft.Extensions.Diagnostics.Metrics.InstrumentRule> Rules { get => throw null; }
                }
            }
            namespace Tracing
            {
                public sealed class ActivityListenerBuilder
                {
                    public System.Action<System.Diagnostics.Activity> ActivityStarted { get => throw null; set { } }
                    public System.Action<System.Diagnostics.Activity> ActivityStopped { get => throw null; set { } }
                    public System.Diagnostics.ExceptionRecorder ExceptionRecorder { get => throw null; set { } }
                    public string Name { get => throw null; }
                    public System.Diagnostics.SampleActivity<System.Diagnostics.ActivityContext> Sample { get => throw null; set { } }
                    public System.Diagnostics.SampleActivity<string> SampleUsingParentId { get => throw null; set { } }
                }
                [System.Flags]
                public enum ActivitySourceScopes
                {
                    None = 0,
                    Global = 1,
                    Local = 2,
                }
                public interface ITracingBuilder
                {
                    Microsoft.Extensions.DependencyInjection.IServiceCollection Services { get; }
                }
                public static partial class TracingBuilderExtensions
                {
                    public static Microsoft.Extensions.Diagnostics.Tracing.ITracingBuilder AddListener(this Microsoft.Extensions.Diagnostics.Tracing.ITracingBuilder builder, string name, System.Action<Microsoft.Extensions.Diagnostics.Tracing.ActivityListenerBuilder> configure) => throw null;
                    public static Microsoft.Extensions.Diagnostics.Tracing.ITracingBuilder AddListener(this Microsoft.Extensions.Diagnostics.Tracing.ITracingBuilder builder, string name, System.Action<System.IServiceProvider, Microsoft.Extensions.Diagnostics.Tracing.ActivityListenerBuilder> configure) => throw null;
                    public static Microsoft.Extensions.Diagnostics.Tracing.ITracingBuilder ClearListeners(this Microsoft.Extensions.Diagnostics.Tracing.ITracingBuilder builder) => throw null;
                    public static Microsoft.Extensions.Diagnostics.Tracing.ITracingBuilder DisableTracing(this Microsoft.Extensions.Diagnostics.Tracing.ITracingBuilder builder, string sourceName = default(string), string operationName = default(string), string listenerName = default(string), Microsoft.Extensions.Diagnostics.Tracing.ActivitySourceScopes scopes = default(Microsoft.Extensions.Diagnostics.Tracing.ActivitySourceScopes)) => throw null;
                    public static Microsoft.Extensions.Diagnostics.Tracing.TracingOptions DisableTracing(this Microsoft.Extensions.Diagnostics.Tracing.TracingOptions options, string sourceName = default(string), string operationName = default(string), string listenerName = default(string), Microsoft.Extensions.Diagnostics.Tracing.ActivitySourceScopes scopes = default(Microsoft.Extensions.Diagnostics.Tracing.ActivitySourceScopes)) => throw null;
                    public static Microsoft.Extensions.Diagnostics.Tracing.ITracingBuilder EnableTracing(this Microsoft.Extensions.Diagnostics.Tracing.ITracingBuilder builder, string sourceName = default(string), string operationName = default(string), string listenerName = default(string), Microsoft.Extensions.Diagnostics.Tracing.ActivitySourceScopes scopes = default(Microsoft.Extensions.Diagnostics.Tracing.ActivitySourceScopes)) => throw null;
                    public static Microsoft.Extensions.Diagnostics.Tracing.TracingOptions EnableTracing(this Microsoft.Extensions.Diagnostics.Tracing.TracingOptions options, string sourceName = default(string), string operationName = default(string), string listenerName = default(string), Microsoft.Extensions.Diagnostics.Tracing.ActivitySourceScopes scopes = default(Microsoft.Extensions.Diagnostics.Tracing.ActivitySourceScopes)) => throw null;
                }
                public class TracingOptions
                {
                    public TracingOptions() => throw null;
                    public System.Collections.Generic.List<Microsoft.Extensions.Diagnostics.Tracing.TracingRule> Rules { get => throw null; }
                }
                public class TracingRule
                {
                    public TracingRule(string sourceName, string operationName, string listenerName, Microsoft.Extensions.Diagnostics.Tracing.ActivitySourceScopes scopes, bool enable) => throw null;
                    public bool Enable { get => throw null; }
                    public string ListenerName { get => throw null; }
                    public string OperationName { get => throw null; }
                    public Microsoft.Extensions.Diagnostics.Tracing.ActivitySourceScopes Scopes { get => throw null; }
                    public string SourceName { get => throw null; }
                }
            }
        }
    }
}
