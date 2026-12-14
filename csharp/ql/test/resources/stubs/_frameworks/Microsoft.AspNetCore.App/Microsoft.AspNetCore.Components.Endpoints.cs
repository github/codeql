// This file contains auto-generated code.
// Generated from `Microsoft.AspNetCore.Components.Endpoints, Version=11.0.0.0, Culture=neutral, PublicKeyToken=adb9793829ddae60`.
namespace Microsoft
{
    namespace AspNetCore
    {
        namespace Builder
        {
            public sealed class RazorComponentsEndpointConventionBuilder : Microsoft.AspNetCore.Builder.IEndpointConventionBuilder
            {
                public void Add(System.Action<Microsoft.AspNetCore.Builder.EndpointBuilder> convention) => throw null;
                public void Finally(System.Action<Microsoft.AspNetCore.Builder.EndpointBuilder> finallyConvention) => throw null;
            }
            public static partial class RazorComponentsEndpointConventionBuilderExtensions
            {
                public static Microsoft.AspNetCore.Builder.RazorComponentsEndpointConventionBuilder AddAdditionalAssemblies(this Microsoft.AspNetCore.Builder.RazorComponentsEndpointConventionBuilder builder, params System.Reflection.Assembly[] assemblies) => throw null;
                public static Microsoft.AspNetCore.Builder.RazorComponentsEndpointConventionBuilder WithBrowserOptions(this Microsoft.AspNetCore.Builder.RazorComponentsEndpointConventionBuilder builder, System.Action<Microsoft.AspNetCore.Components.BrowserOptions> configureOptions) => throw null;
                public static Microsoft.AspNetCore.Builder.RazorComponentsEndpointConventionBuilder WithStaticAssets(this Microsoft.AspNetCore.Builder.RazorComponentsEndpointConventionBuilder builder, string manifestPath = default(string)) => throw null;
            }
            public static partial class RazorComponentsEndpointRouteBuilderExtensions
            {
                public static Microsoft.AspNetCore.Builder.RazorComponentsEndpointConventionBuilder MapRazorComponents<TRootComponent>(this Microsoft.AspNetCore.Routing.IEndpointRouteBuilder endpoints) => throw null;
            }
        }
        namespace Components
        {
            public sealed class BasePath : Microsoft.AspNetCore.Components.IComponent
            {
                void Microsoft.AspNetCore.Components.IComponent.Attach(Microsoft.AspNetCore.Components.RenderHandle renderHandle) => throw null;
                public BasePath() => throw null;
                System.Threading.Tasks.Task Microsoft.AspNetCore.Components.IComponent.SetParametersAsync(Microsoft.AspNetCore.Components.ParameterView parameters) => throw null;
            }
            public sealed class BrowserOptions
            {
                public BrowserOptions() => throw null;
                public static Microsoft.AspNetCore.Components.BrowserOptions GetBrowserOptions(Microsoft.AspNetCore.Http.HttpContext context) => throw null;
                public Microsoft.AspNetCore.Components.InteractiveServerBrowserOptions InteractiveServer { get => throw null; }
                public Microsoft.AspNetCore.Components.InteractiveWebAssemblyBrowserOptions InteractiveWebAssembly { get => throw null; }
                public Microsoft.Extensions.Logging.LogLevel? LogLevel { get => throw null; set { } }
                public Microsoft.AspNetCore.Components.StaticServerBrowserOptions StaticServer { get => throw null; }
            }
            public sealed class CacheView : Microsoft.AspNetCore.Components.IComponent, System.IDisposable
            {
                void Microsoft.AspNetCore.Components.IComponent.Attach(Microsoft.AspNetCore.Components.RenderHandle renderHandle) => throw null;
                public string CacheKey { get => throw null; set { } }
                public Microsoft.AspNetCore.Components.RenderFragment ChildContent { get => throw null; set { } }
                public CacheView() => throw null;
                public void Dispose() => throw null;
                public bool Enabled { get => throw null; set { } }
                public System.TimeSpan? ExpiresAfter { get => throw null; set { } }
                public System.DateTimeOffset? ExpiresOn { get => throw null; set { } }
                public System.TimeSpan? ExpiresSliding { get => throw null; set { } }
                System.Threading.Tasks.Task Microsoft.AspNetCore.Components.IComponent.SetParametersAsync(Microsoft.AspNetCore.Components.ParameterView parameters) => throw null;
                public string VaryBy { get => throw null; set { } }
                public string VaryByCookie { get => throw null; set { } }
                public bool VaryByCulture { get => throw null; set { } }
                public string VaryByHeader { get => throw null; set { } }
                public string VaryByQuery { get => throw null; set { } }
                public string VaryByRoute { get => throw null; set { } }
                public bool VaryByUser { get => throw null; set { } }
            }
            public sealed class ConfigureBrowser : Microsoft.AspNetCore.Components.IComponent
            {
                void Microsoft.AspNetCore.Components.IComponent.Attach(Microsoft.AspNetCore.Components.RenderHandle renderHandle) => throw null;
                public ConfigureBrowser() => throw null;
                public Microsoft.AspNetCore.Components.BrowserOptions Options { get => throw null; set { } }
                System.Threading.Tasks.Task Microsoft.AspNetCore.Components.IComponent.SetParametersAsync(Microsoft.AspNetCore.Components.ParameterView parameters) => throw null;
            }
            namespace Endpoints
            {
                public sealed class ComponentTypeMetadata
                {
                    public ComponentTypeMetadata(System.Type componentType) => throw null;
                    public System.Type Type { get => throw null; }
                }
                public interface IComponentPrerenderer
                {
                    Microsoft.AspNetCore.Components.Dispatcher Dispatcher { get; }
                    System.Threading.Tasks.ValueTask<Microsoft.AspNetCore.Html.IHtmlAsyncContent> PrerenderComponentAsync(Microsoft.AspNetCore.Http.HttpContext httpContext, System.Type componentType, Microsoft.AspNetCore.Components.IComponentRenderMode renderMode, Microsoft.AspNetCore.Components.ParameterView parameters);
                    System.Threading.Tasks.ValueTask<Microsoft.AspNetCore.Html.IHtmlContent> PrerenderPersistedStateAsync(Microsoft.AspNetCore.Http.HttpContext httpContext, Microsoft.AspNetCore.Components.PersistedStateSerializationMode serializationMode);
                }
                namespace Infrastructure
                {
                    public static class ComponentEndpointConventionBuilderHelper
                    {
                        public static void AddRenderMode(Microsoft.AspNetCore.Builder.RazorComponentsEndpointConventionBuilder builder, Microsoft.AspNetCore.Components.IComponentRenderMode renderMode) => throw null;
                        public static Microsoft.AspNetCore.Routing.IEndpointRouteBuilder GetEndpointRouteBuilder(Microsoft.AspNetCore.Builder.RazorComponentsEndpointConventionBuilder builder) => throw null;
                    }
                    public abstract class RenderModeEndpointProvider
                    {
                        protected RenderModeEndpointProvider() => throw null;
                        public abstract System.Collections.Generic.IEnumerable<Microsoft.AspNetCore.Routing.RouteEndpointBuilder> GetEndpointBuilders(Microsoft.AspNetCore.Components.IComponentRenderMode renderMode, Microsoft.AspNetCore.Builder.IApplicationBuilder applicationBuilder);
                        public abstract bool Supports(Microsoft.AspNetCore.Components.IComponentRenderMode renderMode);
                    }
                }
                public interface IRazorComponentEndpointInvoker
                {
                    System.Threading.Tasks.Task Render(Microsoft.AspNetCore.Http.HttpContext context);
                }
                public sealed class RazorComponentsServiceOptions
                {
                    public Microsoft.Extensions.Caching.Hybrid.HybridCache CacheViewHybridCache { get => throw null; set { } }
                    public long CacheViewSizeLimit { get => throw null; set { } }
                    public RazorComponentsServiceOptions() => throw null;
                    public bool DetailedErrors { get => throw null; set { } }
                    public bool DisableClientValidation { get => throw null; set { } }
                    public int MaxFormMappingCollectionSize { get => throw null; set { } }
                    public int MaxFormMappingErrorCount { get => throw null; set { } }
                    public int MaxFormMappingKeySize { get => throw null; set { } }
                    public int MaxFormMappingRecursionDepth { get => throw null; set { } }
                    public Microsoft.AspNetCore.Http.CookieBuilder TempDataCookie { get => throw null; set { } }
                    public Microsoft.AspNetCore.Components.Endpoints.TempDataProviderType TempDataProviderType { get => throw null; set { } }
                    public System.TimeSpan TemporaryRedirectionUrlValidityDuration { get => throw null; set { } }
                }
                public sealed class RootComponentMetadata
                {
                    public RootComponentMetadata(System.Type rootComponentType) => throw null;
                    public System.Type Type { get => throw null; }
                }
                public enum TempDataProviderType
                {
                    Cookie = 0,
                    SessionStorage = 1,
                }
            }
            namespace Forms
            {
                public sealed class ClientValidationRule
                {
                    public ClientValidationRule(string name, System.Collections.Generic.IReadOnlyDictionary<string, string> parameters = default(System.Collections.Generic.IReadOnlyDictionary<string, string>)) => throw null;
                    public string Name { get => throw null; }
                    public System.Collections.Generic.IReadOnlyDictionary<string, string> Parameters { get => throw null; }
                }
                public interface IClientValidationRuleProvider
                {
                    System.Collections.Generic.IEnumerable<Microsoft.AspNetCore.Components.Forms.ClientValidationRule> GetClientValidationRules();
                }
            }
            public sealed class ImportMap : Microsoft.AspNetCore.Components.IComponent
            {
                public System.Collections.Generic.IReadOnlyDictionary<string, object> AdditionalAttributes { get => throw null; set { } }
                void Microsoft.AspNetCore.Components.IComponent.Attach(Microsoft.AspNetCore.Components.RenderHandle renderHandle) => throw null;
                public ImportMap() => throw null;
                public Microsoft.AspNetCore.Http.HttpContext HttpContext { get => throw null; set { } }
                public Microsoft.AspNetCore.Components.ImportMapDefinition ImportMapDefinition { get => throw null; set { } }
                System.Threading.Tasks.Task Microsoft.AspNetCore.Components.IComponent.SetParametersAsync(Microsoft.AspNetCore.Components.ParameterView parameters) => throw null;
            }
            public sealed class ImportMapDefinition
            {
                public static Microsoft.AspNetCore.Components.ImportMapDefinition Combine(params Microsoft.AspNetCore.Components.ImportMapDefinition[] sources) => throw null;
                public ImportMapDefinition(System.Collections.Generic.IReadOnlyDictionary<string, string> imports, System.Collections.Generic.IReadOnlyDictionary<string, System.Collections.Generic.IReadOnlyDictionary<string, string>> scopes, System.Collections.Generic.IReadOnlyDictionary<string, string> integrity) => throw null;
                public static Microsoft.AspNetCore.Components.ImportMapDefinition FromResourceCollection(Microsoft.AspNetCore.Components.ResourceAssetCollection assets) => throw null;
                public System.Collections.Generic.IReadOnlyDictionary<string, string> Imports { get => throw null; }
                public System.Collections.Generic.IReadOnlyDictionary<string, string> Integrity { get => throw null; }
                public System.Collections.Generic.IReadOnlyDictionary<string, System.Collections.Generic.IReadOnlyDictionary<string, string>> Scopes { get => throw null; }
                public override string ToString() => throw null;
            }
            public sealed class InteractiveServerBrowserOptions
            {
                public InteractiveServerBrowserOptions() => throw null;
                public System.Collections.Generic.IDictionary<string, System.Text.Json.JsonElement> Extensions { get => throw null; }
                public string ReconnectionDialogId { get => throw null; set { } }
                public int? ReconnectionMaxRetries { get => throw null; set { } }
                public System.TimeSpan? ReconnectionRetryInterval { get => throw null; set { } }
            }
            public sealed class InteractiveWebAssemblyBrowserOptions
            {
                public string ApplicationCulture { get => throw null; set { } }
                public InteractiveWebAssemblyBrowserOptions() => throw null;
                public string EnvironmentName { get => throw null; set { } }
                public System.Collections.Generic.IDictionary<string, string> EnvironmentVariables { get => throw null; }
            }
            public interface ITempData : System.Collections.Generic.ICollection<System.Collections.Generic.KeyValuePair<string, object>>, System.Collections.Generic.IDictionary<string, object>, System.Collections.Generic.IEnumerable<System.Collections.Generic.KeyValuePair<string, object>>, System.Collections.IEnumerable
            {
                object Get(string key);
                void Keep();
                void Keep(string key);
                object Peek(string key);
            }
            public enum PersistedStateSerializationMode
            {
                Infer = 1,
                Server = 2,
                WebAssembly = 3,
            }
            public sealed class ResourcePreloader : Microsoft.AspNetCore.Components.IComponent
            {
                void Microsoft.AspNetCore.Components.IComponent.Attach(Microsoft.AspNetCore.Components.RenderHandle renderHandle) => throw null;
                public ResourcePreloader() => throw null;
                System.Threading.Tasks.Task Microsoft.AspNetCore.Components.IComponent.SetParametersAsync(Microsoft.AspNetCore.Components.ParameterView parameters) => throw null;
            }
            namespace Routing
            {
                public static partial class RazorComponentsEndpointHttpContextExtensions
                {
                    public static bool AcceptsInteractiveRouting(this Microsoft.AspNetCore.Http.HttpContext context) => throw null;
                }
            }
            namespace Server
            {
                public class ServerAuthenticationStateProvider : Microsoft.AspNetCore.Components.Authorization.AuthenticationStateProvider, Microsoft.AspNetCore.Components.Authorization.IHostEnvironmentAuthenticationStateProvider
                {
                    public ServerAuthenticationStateProvider() => throw null;
                    public override System.Threading.Tasks.Task<Microsoft.AspNetCore.Components.Authorization.AuthenticationState> GetAuthenticationStateAsync() => throw null;
                    public void SetAuthenticationState(System.Threading.Tasks.Task<Microsoft.AspNetCore.Components.Authorization.AuthenticationState> authenticationStateTask) => throw null;
                }
            }
            public sealed class StaticServerBrowserOptions
            {
                public System.TimeSpan? CircuitInactivityTimeout { get => throw null; set { } }
                public StaticServerBrowserOptions() => throw null;
                public bool? PreserveDom { get => throw null; set { } }
            }
        }
        namespace Http
        {
            namespace HttpResults
            {
                public class RazorComponentResult : Microsoft.AspNetCore.Http.IContentTypeHttpResult, Microsoft.AspNetCore.Http.IResult, Microsoft.AspNetCore.Http.IStatusCodeHttpResult
                {
                    public System.Type ComponentType { get => throw null; }
                    public string ContentType { get => throw null; set { } }
                    public RazorComponentResult(System.Type componentType) => throw null;
                    public RazorComponentResult(System.Type componentType, object parameters) => throw null;
                    public RazorComponentResult(System.Type componentType, System.Collections.Generic.IReadOnlyDictionary<string, object> parameters) => throw null;
                    public System.Threading.Tasks.Task ExecuteAsync(Microsoft.AspNetCore.Http.HttpContext httpContext) => throw null;
                    public System.Collections.Generic.IReadOnlyDictionary<string, object> Parameters { get => throw null; }
                    public bool PreventStreamingRendering { get => throw null; set { } }
                    public int? StatusCode { get => throw null; set { } }
                }
                public class RazorComponentResult<TComponent> : Microsoft.AspNetCore.Http.HttpResults.RazorComponentResult where TComponent : Microsoft.AspNetCore.Components.IComponent
                {
                    public RazorComponentResult() : base(default(System.Type)) => throw null;
                    public RazorComponentResult(object parameters) : base(default(System.Type)) => throw null;
                    public RazorComponentResult(System.Collections.Generic.IReadOnlyDictionary<string, object> parameters) : base(default(System.Type)) => throw null;
                }
            }
        }
    }
    namespace Extensions
    {
        namespace DependencyInjection
        {
            public interface IRazorComponentsBuilder
            {
                Microsoft.Extensions.DependencyInjection.IServiceCollection Services { get; }
            }
            public static partial class RazorComponentsRazorComponentBuilderExtensions
            {
                public static Microsoft.Extensions.DependencyInjection.IRazorComponentsBuilder RegisterPersistentService<TPersistentService>(this Microsoft.Extensions.DependencyInjection.IRazorComponentsBuilder builder, Microsoft.AspNetCore.Components.IComponentRenderMode renderMode) => throw null;
            }
            public static partial class RazorComponentsServiceCollectionExtensions
            {
                public static Microsoft.Extensions.DependencyInjection.IRazorComponentsBuilder AddRazorComponents(this Microsoft.Extensions.DependencyInjection.IServiceCollection services, System.Action<Microsoft.AspNetCore.Components.Endpoints.RazorComponentsServiceOptions> configure = default(System.Action<Microsoft.AspNetCore.Components.Endpoints.RazorComponentsServiceOptions>)) => throw null;
            }
        }
    }
}
