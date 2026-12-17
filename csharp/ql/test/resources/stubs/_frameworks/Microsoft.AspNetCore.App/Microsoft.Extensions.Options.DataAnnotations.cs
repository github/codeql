// This file contains auto-generated code.
// Generated from `Microsoft.Extensions.Options.DataAnnotations, Version=11.0.0.0, Culture=neutral, PublicKeyToken=adb9793829ddae60`.
namespace Microsoft
{
    namespace Extensions
    {
        namespace DependencyInjection
        {
            public static partial class OptionsBuilderDataAnnotationsExtensions
            {
                public static Microsoft.Extensions.Options.OptionsBuilder<TOptions> ValidateDataAnnotations<TOptions>(this Microsoft.Extensions.Options.OptionsBuilder<TOptions> optionsBuilder) where TOptions : class => throw null;
            }
        }
        namespace Options
        {
            public class DataAnnotationValidateOptions<TOptions> : Microsoft.Extensions.Options.IAsyncValidateOptions<TOptions>, Microsoft.Extensions.Options.IValidateOptions<TOptions> where TOptions : class
            {
                public DataAnnotationValidateOptions(string name) => throw null;
                public string Name { get => throw null; }
                public Microsoft.Extensions.Options.ValidateOptionsResult Validate(string name, TOptions options) => throw null;
                public System.Threading.Tasks.Task<Microsoft.Extensions.Options.ValidateOptionsResult> ValidateAsync(string name, TOptions options, System.Threading.CancellationToken cancellationToken = default(System.Threading.CancellationToken)) => throw null;
            }
        }
    }
}
